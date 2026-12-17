// SPDX-License-Identifier: GPL-3.0-or-later

//! The full rate error concealment unit: frame substitution and muting of 3GPP TS 46.011
//! (GSM 06.11), with the SID rules of 3GPP TS 46.031 (GSM 06.31) 6.1.2.

use super::gsm610::{FrField, GSM_FR_BYTES, GSM611_SILENCE_FRAME, fr_sid_classify, fr_sid_reset};
use super::sid::SidClass;
use crate::base::prbs::{PRBS15, PrbsState};

type Frame = [u8; GSM_FR_BYTES];

/// How much each muted frame lowers the block amplitudes (TS 46.011 clause 6).
const XMAXC_STEP: u8 = 4;
/// The frame after a SID frame in which the second lost SID frame was due: a SID frame is
/// expected every 24 frames.
const SECOND_LOST_SID: u8 = 48;

/// What to substitute for a missing frame. `lost` counts the frames substituted since the
/// last accepted one.
#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    /// No frame yet, or muting is complete.
    Silence,
    Speech {
        last: Frame,
        lost: u8,
    },
    ComfortNoise {
        sid: Frame,
        lost: u8,
    },
}

/// An error concealment unit (ECU) for full rate speech. It stands between the channel
/// decoder and the speech decoder: pass it each good frame with
/// [`frame_in`](Self::frame_in), and for each missing or bad one take a substitute from
/// [`frame_out`](Self::frame_out).
///
/// - A lost speech frame is replaced by the last good one. Further ones are muted: each
///   lowers the four block amplitudes by 4 and picks random grid positions, and silence
///   frames follow once all four have reached 0, after at most 320 ms (TS 46.011 clause 6).
/// - During a DTX pause, the last valid SID frame is repeated. From the 48th frame, when
///   the second SID frame since the last accepted one is overdue, its amplitude is muted
///   the same way.
/// - An invalid SID frame starts comfort noise or keeps it going, with the last valid SID
///   frame, or if there was none the last good speech frame (TS 46.031 6.1.2). Its own
///   parameters aren't used.
///
/// The random grid positions come from PRBS-15, so equal input gives equal output.
///
/// ```
/// use osmocore_rs::codec::{FrEcu, FrField, GSM611_SILENCE_FRAME};
/// let mut ecu = FrEcu::new();
/// assert_eq!(ecu.frame_out(), GSM611_SILENCE_FRAME);
///
/// let mut speech = [0x55; 33];
/// FrField::Signature.set(&mut speech, 0xd);
/// FrField::Xmaxc(0).set(&mut speech, 40);
/// assert!(ecu.frame_in(&speech));
/// assert_eq!(ecu.frame_out(), speech);
/// assert_eq!(FrField::Xmaxc(0).get(&ecu.frame_out()), 36);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrEcu {
    state: State,
    last_speech: Option<Frame>,
    last_valid_sid: Option<Frame>,
    grid: PrbsState,
    dtx_pause: bool,
}

impl FrEcu {
    /// An ECU that has seen no frame, and substitutes silence until it does.
    pub const fn new() -> Self {
        Self {
            state: State::Silence,
            last_speech: None,
            last_valid_sid: None,
            grid: PrbsState::new(PRBS15),
            dtx_pause: false,
        }
    }

    /// Takes a good frame in RTP format, one received without a bad frame indication.
    /// Returns `false`, changing nothing, for a frame without the `0xd` signature.
    pub fn frame_in(&mut self, frame: &[u8; GSM_FR_BYTES]) -> bool {
        if FrField::Signature.get(frame) != 0xd {
            return false;
        }
        let class = fr_sid_classify(frame);
        self.dtx_pause = class.is_sid();
        match class {
            SidClass::Speech => {
                self.last_speech = Some(*frame);
                self.state = State::Speech {
                    last: *frame,
                    lost: 0,
                };
            }
            SidClass::Valid => {
                let sid = comfort_noise(frame);
                self.last_valid_sid = Some(sid);
                self.state = State::ComfortNoise { sid, lost: 0 };
            }
            SidClass::Invalid => {
                let substitute = self
                    .last_valid_sid
                    .or_else(|| self.last_speech.as_ref().map(comfort_noise));
                if let Some(sid) = substitute {
                    self.state = State::ComfortNoise { sid, lost: 0 };
                }
            }
        }
        true
    }

    /// The substitute for a missing or bad frame, in RTP format.
    pub fn frame_out(&mut self) -> [u8; GSM_FR_BYTES] {
        match &mut self.state {
            State::Silence => GSM611_SILENCE_FRAME,
            State::Speech { last, lost: 0 } => {
                let frame = *last;
                self.state = State::Speech {
                    last: frame,
                    lost: 1,
                };
                frame
            }
            State::Speech { last, lost } => {
                let mut frame = *last;
                let muted = mute(&mut frame, *lost);
                *lost += 1;
                for index in 0..4 {
                    FrField::Mc(index).set(&mut frame, self.grid.next_bits(2) as u8);
                }
                if muted {
                    self.state = State::Silence;
                }
                frame
            }
            State::ComfortNoise { sid, lost } => {
                *lost += 1;
                let mut frame = *sid;
                let steps = (*lost + 1).saturating_sub(SECOND_LOST_SID);
                // The first muted frame still goes out when its amplitude is 0.
                if steps > 0 && mute(&mut frame, steps) && steps > 1 {
                    self.state = State::Silence;
                    return GSM611_SILENCE_FRAME;
                }
                frame
            }
        }
    }

    /// Whether the last frame taken was a SID frame, so the sender is in a DTX pause.
    /// Frames missing during a pause are expected, and the caller may prefer to send
    /// nothing. A new ECU isn't in a pause.
    pub const fn is_dtx_pause(&self) -> bool {
        self.dtx_pause
    }
}

impl Default for FrEcu {
    fn default() -> Self {
        Self::new()
    }
}

/// A fresh SID frame with the LARc of `frame` and, for all four subframes, the block
/// amplitude of its last.
fn comfort_noise(frame: &Frame) -> Frame {
    let mut sid = *frame;
    fr_sid_reset(&mut sid);
    let xmaxc = FrField::Xmaxc(3).get(frame);
    for index in 0..4 {
        FrField::Xmaxc(index).set(&mut sid, xmaxc);
    }
    sid
}

/// Lowers the block amplitudes by `steps` muting steps. Returns whether all are now 0.
fn mute(frame: &mut Frame, steps: u8) -> bool {
    let mut muted = true;
    for index in 0..4 {
        let field = FrField::Xmaxc(index);
        let xmaxc = field.get(frame).saturating_sub(steps * XMAXC_STEP);
        field.set(frame, xmaxc);
        muted &= xmaxc == 0;
    }
    muted
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speech(xmaxc: [u8; 4]) -> Frame {
        let mut frame = [0xff; GSM_FR_BYTES];
        FrField::Signature.set(&mut frame, 0xd);
        for (index, value) in xmaxc.into_iter().enumerate() {
            FrField::Xmaxc(index).set(&mut frame, value);
        }
        frame
    }

    fn xmaxc(frame: &Frame) -> [u8; 4] {
        [0, 1, 2, 3].map(|index| FrField::Xmaxc(index).get(frame))
    }

    fn invalid_sid() -> Frame {
        let mut frame = comfort_noise(&speech([60; 4]));
        FrField::Larc(0).set(&mut frame, 0);
        for pulse in 0..8 {
            FrField::Xmc(0, pulse).set(&mut frame, 0b100);
        }
        assert_eq!(fr_sid_classify(&frame), SidClass::Invalid);
        frame
    }

    /// TS 46.011 5.2: silence after at most 320 ms, 16 frames, of muting.
    #[test]
    fn loudest_speech_is_silent_after_320_ms() {
        let mut ecu = FrEcu::new();
        assert!(ecu.frame_in(&speech([63; 4])));
        assert_eq!(ecu.frame_out(), speech([63; 4]));
        for step in 1..=16 {
            let frame = ecu.frame_out();
            assert_eq!(xmaxc(&frame), [63u8.saturating_sub(4 * step); 4]);
        }
        assert_eq!(ecu.frame_out(), GSM611_SILENCE_FRAME);
    }

    #[test]
    fn muting_visits_every_grid_position() {
        let mut ecu = FrEcu::new();
        let mut seen = [false; 4];
        // The generator starts sparsely: position 1 first comes in the 27th muted frame.
        for _ in 0..2 {
            ecu.frame_in(&speech([63; 4]));
            ecu.frame_out();
            for _ in 0..16 {
                let frame = ecu.frame_out();
                for index in 0..4 {
                    seen[usize::from(FrField::Mc(index).get(&frame))] = true;
                }
            }
        }
        assert_eq!(seen, [true; 4]);
    }

    #[test]
    fn invalid_sid_restores_the_last_valid_level() {
        let mut ecu = FrEcu::new();
        let sid = comfort_noise(&speech([28; 4]));
        ecu.frame_in(&sid);
        for _ in 0..80 {
            ecu.frame_out();
        }
        assert_eq!(ecu.frame_out(), GSM611_SILENCE_FRAME);
        ecu.frame_in(&invalid_sid());
        for _ in 0..47 {
            assert_eq!(ecu.frame_out(), sid);
        }
        assert_eq!(xmaxc(&ecu.frame_out()), [24; 4]);
    }

    #[test]
    fn invalid_sid_after_speech_uses_the_unmuted_frame() {
        let mut ecu = FrEcu::new();
        ecu.frame_in(&speech([10, 20, 30, 40]));
        for _ in 0..5 {
            ecu.frame_out();
        }
        assert!(!ecu.is_dtx_pause());
        ecu.frame_in(&invalid_sid());
        assert!(ecu.is_dtx_pause());
        assert_eq!(ecu.frame_out(), comfort_noise(&speech([40; 4])));
    }

    #[test]
    fn other_signatures_change_nothing() {
        let mut ecu = FrEcu::new();
        ecu.frame_in(&speech([50; 4]));
        let before = ecu.clone();
        let mut frame = invalid_sid();
        FrField::Signature.set(&mut frame, 0xc);
        assert!(!ecu.frame_in(&frame));
        assert_eq!(ecu, before);
    }
}

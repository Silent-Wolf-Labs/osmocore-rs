//! The full rate error concealment unit against C. Where an invalid SID frame ought to
//! start or restart comfort noise, C goes on with what it was doing (LB-054), and the
//! expected frames come from 3GPP TS 46.031 6.1.2 and TS 46.011 instead.

use crate::codec_ecu_fixture::{self, CREATED, Call, FRAME, Sequence};
use osmocore_rs::codec::*;
use osmocore_rs::compat::codec as compat;

const FIXTURE: &str = include_str!("../compatibility/vectors/codec/ecu_vectors.ndjson");

/// The sequences whose frames after an invalid SID frame C gets wrong.
const LB_054: [&str; 5] = [
    "invalid_sid_in_muting",
    "invalid_sid_after_muting",
    "invalid_sid_after_speech",
    "invalid_sid_after_lost_speech",
    "invalid_sid_after_second_burst",
];

#[test]
fn fixture_rejects_corruption() {
    codec_ecu_fixture::check_corruptions(FIXTURE);
}

/// Comfort noise for the `lost`th frame, from 1, after an accepted SID frame: a SID frame
/// with the LARc and last block amplitude of `source`, muted by 4 a frame from the 48th,
/// then silence.
fn comfort_noise(source: &[u8; FRAME], lost: usize) -> [u8; FRAME] {
    let steps = (lost + 1).saturating_sub(48);
    let level = usize::from(FrField::Xmaxc(3).get(source)).saturating_sub(4 * steps);
    if steps > 1 && level == 0 {
        return GSM611_SILENCE_FRAME;
    }
    let mut frame = [0; FRAME];
    frame[..5].copy_from_slice(&source[..5]);
    for index in 0..4 {
        FrField::Xmaxc(index).set(&mut frame, level as u8);
    }
    frame
}

/// The frames `sequence` should put out: C's, or for LB-054 the specification's.
fn expected(sequence: &Sequence) -> Vec<[u8; FRAME]> {
    let corrected = LB_054.contains(&sequence.case.as_str());
    let (mut last_sid, mut last_speech) = (None, None);
    let mut substitute = None;
    let mut lost = 0;
    let mut frames = Vec::new();
    for call in &sequence.calls {
        match call {
            Call::In { frame, .. } if corrected => {
                let frame: [u8; FRAME] = frame.as_slice().try_into().unwrap();
                match fr_sid_classify(&frame) {
                    SidClass::Speech => last_speech = Some(frame),
                    SidClass::Valid => last_sid = Some(frame),
                    SidClass::Invalid => {
                        substitute = last_sid.or(last_speech);
                        lost = 0;
                    }
                }
            }
            Call::In { .. } => {}
            Call::Out { frame, .. } => {
                lost += 1;
                frames.push(match &substitute {
                    Some(source) => comfort_noise(source, lost),
                    None => frame[..FRAME].try_into().unwrap(),
                });
            }
        }
    }
    frames
}

#[test]
fn concealment_matches_c() {
    let mut compared = 0;
    for sequence in codec_ecu_fixture::validate(FIXTURE) {
        let case = &sequence.case;
        let mut expected = expected(&sequence).into_iter();
        let mut ecu = FrEcu::new();
        let mut c_like = compat::osmo_ecu_init(compat::OSMO_ECU_CODEC_FR).unwrap();
        assert_eq!(ecu.is_dtx_pause(), sequence.dtx);
        for (index, call) in sequence.calls.iter().enumerate() {
            let dtx = match call {
                Call::In {
                    bfi,
                    frame,
                    rc,
                    dtx,
                } => {
                    if !bfi && let Ok(frame) = frame.as_slice().try_into() {
                        assert_eq!(ecu.frame_in(frame), frame[0] >> 4 == 0xd);
                    }
                    assert_eq!(compat::osmo_ecu_frame_in(&mut c_like, *bfi, frame), *rc);
                    dtx
                }
                Call::Out { rc, frame, dtx } => {
                    let expected = expected.next().unwrap();
                    assert_eq!(ecu.frame_out(), expected, "{case} call {index}");
                    let mut out = vec![codec_ecu_fixture::FILL; frame.len()];
                    assert_eq!(compat::osmo_ecu_frame_out(&mut c_like, &mut out), *rc);
                    assert_eq!(out[..FRAME], expected, "{case} call {index}");
                    assert_eq!(out[FRAME..], frame[FRAME..]);
                    compared += 1;
                    dtx
                }
            };
            assert_eq!(ecu.is_dtx_pause(), *dtx, "{case} call {index}");
            assert_eq!(compat::osmo_ecu_is_dtx_pause(&c_like), *dtx);
        }
    }
    assert_eq!(compared, 1151);
}

/// LB-054 stays in the fixture: once C is fixed, these sequences can be compared directly.
#[test]
fn c_ignores_invalid_sid_frames() {
    let mut differing = Vec::new();
    for sequence in codec_ecu_fixture::validate(FIXTURE) {
        let c = sequence.calls.iter().filter_map(|call| match call {
            Call::Out { frame, .. } => Some(&frame[..FRAME]),
            Call::In { .. } => None,
        });
        if !c.eq(expected(&sequence).iter().map(|frame| &frame[..])) {
            differing.push(sequence.case);
        }
    }
    assert_eq!(differing, LB_054);
}

#[test]
fn only_full_rate_has_an_ecu() {
    for (codec, created) in CREATED.into_iter().enumerate() {
        assert_eq!(compat::osmo_ecu_init(codec as i32).is_some(), created);
    }
    assert!(compat::osmo_ecu_init(-1).is_none());
}

#[test]
fn compat_rejects_a_short_output_buffer() {
    let mut ecu = compat::osmo_ecu_init(compat::OSMO_ECU_CODEC_FR).unwrap();
    let before = ecu.clone();
    let mut short = [0xa5; FRAME - 1];
    assert_eq!(compat::osmo_ecu_frame_out(&mut ecu, &mut short), -22);
    assert_eq!(short, [0xa5; FRAME - 1]);
    assert_eq!(ecu, before);
}

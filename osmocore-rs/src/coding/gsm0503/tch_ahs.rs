// SPDX-License-Identifier: GPL-3.0-or-later

//! TCH/AHS (AMR speech at half rate) encoding and decoding, with FACCH/H and DTX.

use super::amr::{
    AMR_SID_PARAMETER_BITS, AmrCodecId, AmrCodecSet, AmrFrame, AmrInBandPhase, AmrMode,
    AmrSidFrame, IN_BAND_16, nearest_id,
};
use super::amr_dtx::{AmrDtxFrame, detect_ahs_dtx_frame};
use super::codes::Gsm0503Code;
use super::codes::decode_counting_errors;
use super::interleaving::tch_hr_position;
use super::parity::{AMR_CRC6, AMR_CRC14};
use super::tch_hr::{
    TCH_HR_BURSTS_BITS, TCH_HR_CODED_BITS, burst_position, facch_stolen, map_speech,
    speech_flags_stolen, tch_hr_facch_encode, unmap_facch, unmap_speech,
};
use super::xcch::{XCCH_L2_BYTES, xcch_decode_coded};

/// Coded in-band bits at the start of a TCH/AHS speech block.
const IN_BAND_BITS: usize = 4;
/// CRC bits after the class 1a bits.
const CRC_BITS: usize = 6;
/// The largest class 1 plus CRC, the largest convolutional code input.
const MAX_UNCODED_BITS: usize = 123 + CRC_BITS;
/// Bits of the largest TCH/AHS speech frame, 7.95 kbit/s.
const MAX_SPEECH_BITS: usize = 159;
/// The comfort noise parameters plus their 14-bit CRC, the input of the SID_UPDATE code.
const SID_UNCODED_BITS: usize = AMR_SID_PARAMETER_BITS + 14;
/// Coded in-band bits of a SID_UPDATE's CMC or CMR, before its comfort noise.
const SID_IN_BAND_BITS: usize = 16;
/// Coded bits of a SID_UPDATE's comfort noise.
const SID_CODED_BITS: usize = TCH_HR_CODED_BITS - SID_IN_BAND_BITS;

/// The coded in-band data of TCH/AHS speech for each [`AmrCodecId`], ic(0) first: 3GPP
/// TS 45.003 clause 3.10, whose table lists ic(3) first. C's `gsm0503_ahs_ic_ubit`.
pub const TCH_AHS_IN_BAND: [[u8; IN_BAND_BITS]; 4] =
    [[0, 0, 0, 0], [1, 0, 0, 1], [1, 1, 1, 0], [0, 1, 1, 1]];

/// The convolutional code, class 1 bits and CRC-protected class 1a bits of each mode on
/// TCH/AHS (3GPP TS 45.003 clauses 3.10.7.2 to 3.10.7.4), or `None` for the two modes it
/// can't carry. The rest of a frame's bits are class 2, sent uncoded.
const fn mode_coding(mode: AmrMode) -> Option<(Gsm0503Code, usize, usize)> {
    match mode {
        AmrMode::Mr475 => Some((Gsm0503Code::TchAhs4_75, 83, 39)),
        AmrMode::Mr515 => Some((Gsm0503Code::TchAhs5_15, 91, 49)),
        AmrMode::Mr59 => Some((Gsm0503Code::TchAhs5_9, 102, 55)),
        AmrMode::Mr67 => Some((Gsm0503Code::TchAhs6_7, 110, 55)),
        AmrMode::Mr74 => Some((Gsm0503Code::TchAhs7_4, 120, 61)),
        AmrMode::Mr795 => Some((Gsm0503Code::TchAhs7_95, 123, 67)),
        AmrMode::Mr102 | AmrMode::Mr122 => None,
    }
}

/// Convolutionally coded bits of a mode: what the class 2 bits leave of the block after
/// the in-band data.
const fn conv_coded_bits(mode: AmrMode, class1: usize) -> usize {
    TCH_HR_CODED_BITS - IN_BAND_BITS - (mode.bits() - class1)
}

/// A block to send on a TCH/AHS channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TchAhsBlock {
    /// A speech frame, coded in its own mode.
    Speech(AmrFrame),
    /// A block in `mode` that the receiver will take as a bad frame: all-zero bits with
    /// all-zero parity, which no decoder accepts, as C does for a zero-length frame.
    BadFrame(AmrMode),
    /// A FACCH/H L2 frame, which steals the block and the next one from speech.
    Facch([u8; XCCH_L2_BYTES]),
}

/// A frame received on a TCH/AHS channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TchAhsFrame {
    /// A speech frame.
    Speech(AmrFrame),
    /// A comfort noise frame, from a SID_FIRST_P2 or a SID_UPDATE.
    Sid(AmrSidFrame),
    /// A FACCH/H L2 frame.
    Facch([u8; XCCH_L2_BYTES]),
}

/// The error of [`tch_ahs_encode`]: TCH/AHS has no 10.2 or 12.2 kbit/s mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TchAhsModeError(pub AmrMode);

impl std::fmt::Display for TchAhsModeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TCH/AHS can't carry AMR mode {}", self.0.index())
    }
}

impl std::error::Error for TchAhsModeError {}

/// The result of [`tch_ahs_decode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TchAhsDecoded {
    /// The frame, or `None` if a parity check failed, if the block's mode isn't in the
    /// codec set or isn't a TCH/AHS mode, or for a DTX block that carries no frame.
    pub frame: Option<TchAhsFrame>,
    /// The codec mode indication the block carried, if it decoded. It may be beyond the
    /// codec set; the frame is then `None`.
    pub cmi: Option<AmrCodecId>,
    /// The codec mode command or request the block carried, if it decoded. It may be
    /// beyond the codec set.
    pub cmr: Option<AmrCodecId>,
    /// With DTX detection, the kind of block.
    pub dtx: Option<AmrDtxFrame>,
    /// Whether the stealing flags marked the block as FACCH. It then decodes as FACCH
    /// or not at all.
    pub stolen: bool,
    /// Whether the speech block's own four stealing flags, `hu` of the first two bursts
    /// and `hl` of the last two, lean to stolen: in a block where no FACCH/H starts, it
    /// is the second half of one.
    pub flags_stolen: bool,
    /// Coded bits that disagree with the decoder's best path, plus for a DTX block those
    /// that disagree with its marker or repeated in-band data. An unknown soft bit of 0
    /// counts as an error. Counted even when a parity check fails.
    pub bit_errors: u32,
    /// Coded bits compared to produce `bit_errors`: 456 for FACCH, 188 to 212 for speech
    /// as the mode's code has, 424 for a SID_UPDATE's marker and comfort noise, 212 for
    /// the other marked DTX blocks, 114 for a SID_FIRST_P2 or ONSET, and 0 for a block
    /// whose mode isn't in the codec set.
    pub total_bits: u32,
}

impl TchAhsDecoded {
    /// Records `id` as the in-band data that `phase` gives.
    fn in_band(&mut self, phase: AmrInBandPhase, id: AmrCodecId) {
        match phase {
            AmrInBandPhase::Indication => self.cmi = Some(id),
            AmrInBandPhase::Request => self.cmr = Some(id),
        }
    }
}

/// Encodes a block into a TCH/H window of six bursts, with the in-band data `in_band`:
/// the index of the block's mode in the codec set when the block carries a codec mode
/// indication, otherwise the command or request. A FACCH block ignores `in_band`.
///
/// A speech block takes the even data bits of the first two bursts and the odd data
/// bits of the next two, with one stealing flag in each, cleared. A FACCH block takes
/// all six bursts as [`tch_hr_facch_encode`] does. Only those positions are written.
///
/// Returns an error, writing nothing, for a speech frame or bad frame in 10.2 or 12.2
/// kbit/s, which TCH/AHS can't carry.
///
/// ```
/// use osmocore_rs::coding::gsm0503::{
///     AmrCodecId, AmrCodecSet, AmrFrame, AmrInBandPhase, AmrMode, TCH_HR_BURSTS_BITS,
///     TchAhsBlock, TchAhsFrame, tch_ahs_decode, tch_ahs_encode,
/// };
/// let acs = AmrCodecSet::new(&[AmrMode::Mr475, AmrMode::Mr59, AmrMode::Mr74]).unwrap();
/// let frame = AmrFrame::new(AmrMode::Mr74, &[0x3c; 19]).unwrap();
/// let cmi = AmrCodecId::new(2).unwrap();
/// let mut bursts = [0; TCH_HR_BURSTS_BITS];
/// tch_ahs_encode(&mut bursts, &TchAhsBlock::Speech(frame), cmi).unwrap();
/// let soft = bursts.map(|bit| if bit == 0 { 127 } else { -127 });
/// let decoded = tch_ahs_decode(&soft, true, &acs, AmrInBandPhase::Indication, cmi, false);
/// assert_eq!(decoded.frame, Some(TchAhsFrame::Speech(frame)));
/// assert_eq!(decoded.cmi, Some(cmi));
/// ```
pub fn tch_ahs_encode(
    bursts: &mut [u8; TCH_HR_BURSTS_BITS],
    block: &TchAhsBlock,
    in_band: AmrCodecId,
) -> Result<(), TchAhsModeError> {
    let (mode, speech) = match block {
        TchAhsBlock::Facch(l2) => {
            tch_hr_facch_encode(bursts, l2);
            return Ok(());
        }
        TchAhsBlock::BadFrame(mode) => (*mode, None),
        TchAhsBlock::Speech(frame) => (frame.mode(), Some(frame)),
    };
    let (code, class1, class1a) = mode_coding(mode).ok_or(TchAhsModeError(mode))?;
    let mut d = [0u8; MAX_SPEECH_BITS];
    if let Some(frame) = speech {
        for (bit, value) in d.iter_mut().zip(frame.bits()) {
            *bit = value;
        }
    }
    let bits = mode.bits();
    let conv_bits = conv_coded_bits(mode, class1);
    // u: the class 1a bits, their CRC, then the class 1b bits.
    let mut u = [0u8; MAX_UNCODED_BITS];
    u[..class1a].copy_from_slice(&d[..class1a]);
    if speech.is_some() {
        AMR_CRC6
            .set_bits(&d[..class1a], &mut u[class1a..class1a + CRC_BITS])
            .expect("the sizes are fixed");
    }
    u[class1a + CRC_BITS..class1 + CRC_BITS].copy_from_slice(&d[class1a..class1]);
    let mut coded = [0u8; TCH_HR_CODED_BITS];
    coded[..IN_BAND_BITS].copy_from_slice(&TCH_AHS_IN_BAND[usize::from(in_band.get())]);
    let written = crate::base::conv::encode(
        code.code(),
        &u[..class1 + CRC_BITS],
        &mut coded[IN_BAND_BITS..IN_BAND_BITS + conv_bits],
    )
    .expect("the sizes are fixed");
    debug_assert_eq!(written, conv_bits);
    coded[IN_BAND_BITS + conv_bits..].copy_from_slice(&d[class1..bits]);
    map_speech(bursts, &coded);
    Ok(())
}

/// Decodes a TCH/AHS block from a window of six bursts of soft bits.
///
/// `facch_start` says whether a FACCH/H block may start with the window's first burst,
/// as for [`tch_hr_decode`](super::tch_hr_decode); C's `odd` is its inverse. There the
/// stealing flags of all six bursts decide between FACCH/H and speech. Speech reads only
/// the first four bursts.
///
/// `acs` is the channel's codec set. `phase` says whether the block carries a codec mode
/// indication or a command or request, and `last_cmi` is the last indication received,
/// which gives the mode of a block that doesn't carry one.
///
/// With `dtx`, DTX blocks are recognised and [`TchAhsDecoded::dtx`] gives the kind of
/// block:
///
/// - A SID_UPDATE fills all the data bits of its four bursts, so a single window holds
///   it. It decodes, as [`AmrDtxFrame::AhsSidUpdateCn`], to a SID_UPDATE frame with its
///   comfort noise, its CMI, which also gives the frame's mode indication, and its CMC
///   or CMR.
/// - SID_FIRST_P1 decodes to no frame and the CMI or CMC/CMR of `phase`; the
///   SID_FIRST_P2 in the next window to a SID_FIRST frame with its in-band data.
/// - SID_FIRST_INH and SID_UPDATE_INH, sent in place of the second half of a
///   SID_FIRST_P1 or SID_UPDATE when speech resumes, decode to no frame: the first with
///   the in-band data of `phase`, the second with its CMI.
/// - ONSET decodes to no frame and the CMI of the speech that follows, in either phase
///   (3GPP TS 45.009 clause 3.2.1.2).
///
/// C's `gsm0503_tch_ahs_decode_dtx` reads only the in-band data of SID_FIRST_P2 and
/// ONSET, gives a SID_UPDATE the mode of the first codec in the set in the indication
/// phase, reports an ONSET's CMI as a request in the request phase, and doesn't
/// recognise correctly sent INH blocks. Its FACCH/H decision leaves out `hl` of the
/// sixth burst. See `docs/libosmocore-bugs.md`.
pub fn tch_ahs_decode(
    bursts: &[i8; TCH_HR_BURSTS_BITS],
    facch_start: bool,
    acs: &AmrCodecSet,
    phase: AmrInBandPhase,
    last_cmi: AmrCodecId,
    dtx: bool,
) -> TchAhsDecoded {
    let mut decoded = TchAhsDecoded {
        frame: None,
        cmi: None,
        cmr: None,
        dtx: dtx.then_some(AmrDtxFrame::Other),
        stolen: false,
        flags_stolen: speech_flags_stolen(bursts),
        bit_errors: 0,
        total_bits: 0,
    };
    if facch_start && facch_stolen(bursts) {
        let facch = xcch_decode_coded(&unmap_facch(bursts));
        decoded.frame = facch.data.map(TchAhsFrame::Facch);
        decoded.stolen = true;
        decoded.bit_errors = facch.bit_errors;
        decoded.total_bits = facch.total_bits;
        return decoded;
    }

    let coded = unmap_speech(bursts);
    if dtx {
        let detection = detect_ahs_dtx_frame(&coded);
        decoded.dtx = Some(detection.frame);
        decoded.bit_errors = detection.bit_errors;
        decoded.total_bits = detection.total_bits;
        let id = detection.in_band;
        match detection.frame {
            AmrDtxFrame::AhsSidUpdate => {
                decoded.dtx = Some(AmrDtxFrame::AhsSidUpdateCn);
                decoded.cmi = id;
                return sid_update(bursts, acs, decoded);
            }
            AmrDtxFrame::AhsSidFirstP1 | AmrDtxFrame::AhsSidFirstInh => {
                decoded.in_band(phase, id.expect("detected SID frames carry in-band data"));
                return decoded;
            }
            AmrDtxFrame::AhsSidFirstP2 => {
                let id = id.expect("detected SID frames carry in-band data");
                decoded.in_band(phase, id);
                let mode = match phase {
                    AmrInBandPhase::Indication => acs.get(id),
                    AmrInBandPhase::Request => acs.get(last_cmi),
                };
                decoded.frame = mode.map(|mode| TchAhsFrame::Sid(AmrSidFrame::first(mode)));
                return decoded;
            }
            AmrDtxFrame::AhsSidUpdateInh | AmrDtxFrame::AhsOnset => {
                decoded.cmi = id;
                return decoded;
            }
            _ => {}
        }
    }

    let id = nearest_id(&TCH_AHS_IN_BAND, |index| coded[index]);
    let mode = match phase {
        AmrInBandPhase::Indication => acs.get(id),
        AmrInBandPhase::Request => acs.get(id).and(acs.get(last_cmi)),
    };
    let Some((mode, (code, class1, class1a))) =
        mode.and_then(|mode| Some((mode, mode_coding(mode)?)))
    else {
        // C returns the in-band data when it is beyond the codec set, whatever the phase.
        decoded.in_band(phase, id);
        return decoded;
    };
    let bits = mode.bits();
    let conv_bits = conv_coded_bits(mode, class1);
    let mut u = [0u8; MAX_UNCODED_BITS];
    decoded.bit_errors = decode_counting_errors(
        code.code(),
        &coded[IN_BAND_BITS..IN_BAND_BITS + conv_bits],
        &mut u[..class1 + CRC_BITS],
    );
    decoded.total_bits = conv_bits as u32;
    let mut d = [0u8; MAX_SPEECH_BITS];
    d[..class1a].copy_from_slice(&u[..class1a]);
    d[class1a..class1].copy_from_slice(&u[class1a + CRC_BITS..class1 + CRC_BITS]);
    for (bit, soft) in d[class1..bits]
        .iter_mut()
        .zip(&coded[IN_BAND_BITS + conv_bits..])
    {
        *bit = u8::from(*soft < 0);
    }
    let parity_ok = AMR_CRC6
        .check_bits(&d[..class1a], &u[class1a..class1a + CRC_BITS])
        .expect("the sizes are fixed");
    if parity_ok {
        decoded.frame = Some(TchAhsFrame::Speech(AmrFrame::from_bits(mode, &d[..bits])));
        decoded.in_band(phase, id);
    }
    decoded
}

/// Where the second half of a SID_UPDATE's coded bit `k` sits: interleaved as the first
/// half, with the bursts swapped, the first two for the last two (3GPP TS 45.003 clause
/// 3.10.1.4).
const fn sid_update_second_half_position(k: usize) -> usize {
    let (burst, index) = tch_hr_position(k);
    burst_position((burst + 2) % 4, index)
}

/// Decodes the second half of a SID_UPDATE, c(228) to c(455): its CMC or CMR, then the
/// coded comfort noise (3GPP TS 45.003 clause 3.10.1). `decoded` holds the marker's
/// counts and the CMI.
fn sid_update(
    bursts: &[i8; TCH_HR_BURSTS_BITS],
    acs: &AmrCodecSet,
    mut decoded: TchAhsDecoded,
) -> TchAhsDecoded {
    let second: [i8; TCH_HR_CODED_BITS] =
        std::array::from_fn(|k| bursts[sid_update_second_half_position(k)]);
    let mut u = [0u8; SID_UNCODED_BITS];
    decoded.bit_errors += decode_counting_errors(
        Gsm0503Code::TchAxsSidUpdate.code(),
        &second[SID_IN_BAND_BITS..],
        &mut u,
    );
    decoded.total_bits += SID_CODED_BITS as u32;
    let (parameters, parity) = u.split_at(AMR_SID_PARAMETER_BITS);
    let parity_ok = AMR_CRC14
        .check_bits(parameters, parity)
        .expect("the sizes are fixed");
    if parity_ok {
        decoded.cmr = Some(nearest_id(&IN_BAND_16, |index| second[index]));
        let parameters = parameters.try_into().expect("the sizes are fixed");
        decoded.frame = decoded.cmi.and_then(|cmi| acs.get(cmi)).map(|mode| {
            TchAhsFrame::Sid(AmrSidFrame::update(parameters, mode).expect("decoded bits"))
        });
    }
    decoded
}

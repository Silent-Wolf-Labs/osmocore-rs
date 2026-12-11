// SPDX-License-Identifier: GPL-3.0-or-later

//! TCH/AFS (AMR speech at full rate) encoding and decoding, with FACCH/F and DTX.

use super::amr::{
    AMR_SID_PARAMETER_BITS, AmrCodecId, AmrCodecSet, AmrFrame, AmrInBandPhase, AmrMode,
    AmrSidFrame, IN_BAND_16, nearest_id,
};
use super::amr_dtx::{AmrDtxFrame, detect_afs_dtx_frame};
use super::codes::Gsm0503Code;
use super::codes::decode_counting_errors;
use super::parity::{AMR_CRC6, AMR_CRC14};
use super::tch_fr::{TCH_FR_BURSTS_BITS, TCH_FR_CODED_BITS, facch_stolen, map_block, unmap_block};
use super::xcch::{XCCH_L2_BYTES, xcch_decode_coded, xcch_encode_coded};

/// Coded in-band bits at the start of a TCH/AFS speech block.
const IN_BAND_BITS: usize = 8;
/// Convolutionally coded bits of a speech block, after puncturing, in every mode.
const SPEECH_CODED_BITS: usize = TCH_FR_CODED_BITS - IN_BAND_BITS;
/// CRC bits after the class 1a bits.
const CRC_BITS: usize = 6;
/// Bits of the largest speech frame plus its CRC, the largest convolutional code input.
const MAX_UNCODED_BITS: usize = 244 + CRC_BITS;
/// The comfort noise parameters plus their 14-bit CRC, the input of the SID_UPDATE code.
const SID_UNCODED_BITS: usize = AMR_SID_PARAMETER_BITS + 14;
/// Coded bits of a SID_UPDATE's comfort noise.
const SID_CODED_BITS: usize = 212;
/// Where the comfort noise of a SID_UPDATE starts; it takes the first four of every
/// eight bits from there.
const SID_CODED_START: usize = 32;

/// The coded in-band data of TCH/AFS speech for each [`AmrCodecId`], ic(0) first: 3GPP
/// TS 45.003 clause 3.9, whose table lists ic(7) first. C's `gsm0503_afs_ic_ubit`.
pub const TCH_AFS_IN_BAND: [[u8; IN_BAND_BITS]; 4] = [
    [0, 0, 0, 0, 0, 0, 0, 0],
    [0, 1, 0, 1, 1, 1, 0, 1],
    [1, 0, 1, 1, 1, 0, 1, 0],
    [1, 1, 1, 0, 0, 1, 1, 1],
];

/// The convolutional code and CRC-protected class 1a bits of each mode on TCH/AFS (3GPP
/// TS 45.003 clauses 3.9.4.3 and 3.9.4.4).
const fn mode_coding(mode: AmrMode) -> (Gsm0503Code, usize) {
    match mode {
        AmrMode::Mr475 => (Gsm0503Code::TchAfs4_75, 39),
        AmrMode::Mr515 => (Gsm0503Code::TchAfs5_15, 49),
        AmrMode::Mr59 => (Gsm0503Code::TchAfs5_9, 55),
        AmrMode::Mr67 => (Gsm0503Code::TchAfs6_7, 55),
        AmrMode::Mr74 => (Gsm0503Code::TchAfs7_4, 61),
        AmrMode::Mr795 => (Gsm0503Code::TchAfs7_95, 75),
        AmrMode::Mr102 => (Gsm0503Code::TchAfs10_2, 65),
        AmrMode::Mr122 => (Gsm0503Code::TchAfs12_2, 81),
    }
}

/// A block to send on a TCH/AFS channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TchAfsBlock {
    /// A speech frame, coded in its own mode.
    Speech(AmrFrame),
    /// A block in `mode` that the receiver will take as a bad frame: all-zero bits with
    /// all-zero parity, which no decoder accepts, as C does for a zero-length frame.
    BadFrame(AmrMode),
    /// A FACCH/F L2 frame, which steals the block from speech.
    Facch([u8; XCCH_L2_BYTES]),
}

/// A frame received on a TCH/AFS channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TchAfsFrame {
    /// A speech frame.
    Speech(AmrFrame),
    /// A comfort noise frame, from a SID_FIRST or a SID_UPDATE.
    Sid(AmrSidFrame),
    /// A FACCH/F L2 frame.
    Facch([u8; XCCH_L2_BYTES]),
}

/// The result of [`tch_afs_decode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TchAfsDecoded {
    /// The frame, or `None` if a parity check failed, if the block's mode isn't in the
    /// codec set, or for a DTX block that carries no frame: an ONSET or the marker
    /// window of a SID_UPDATE.
    pub frame: Option<TchAfsFrame>,
    /// The codec mode indication the block carried, if it decoded. It may be beyond the
    /// codec set; the frame is then `None`.
    pub cmi: Option<AmrCodecId>,
    /// The codec mode command or request the block carried, if it decoded. It may be
    /// beyond the codec set.
    pub cmr: Option<AmrCodecId>,
    /// With DTX detection, the kind of block: pass it to the next decode.
    pub dtx: Option<AmrDtxFrame>,
    /// Whether the stealing flags marked the block as FACCH. It then decodes as FACCH
    /// or not at all.
    pub stolen: bool,
    /// Coded bits that disagree with the decoder's best path, or for a DTX block without
    /// a frame with its marker. An unknown soft bit of 0 counts as an error. Counted even
    /// when a parity check fails.
    pub bit_errors: u32,
    /// Coded bits compared to produce `bit_errors`: 456 for FACCH, 448 for speech, 212
    /// for SID frames and the SID_UPDATE marker, 228 for an ONSET, 0 for a block whose
    /// mode isn't in the codec set.
    pub total_bits: u32,
}

impl TchAfsDecoded {
    fn new(dtx: Option<AmrDtxFrame>) -> Self {
        Self {
            frame: None,
            cmi: None,
            cmr: None,
            dtx,
            stolen: false,
            bit_errors: 0,
            total_bits: 0,
        }
    }

    /// Records `id` as the in-band data that `phase` gives.
    fn in_band(&mut self, phase: AmrInBandPhase, id: AmrCodecId) {
        match phase {
            AmrInBandPhase::Indication => self.cmi = Some(id),
            AmrInBandPhase::Request => self.cmr = Some(id),
        }
    }
}

/// Encodes a block into eight TCH/F bursts, with the in-band data `in_band`: the index
/// of the block's mode in the codec set when the block carries a codec mode indication,
/// otherwise the command or request. A FACCH block ignores `in_band`.
///
/// A block takes the even data bits of the first four bursts and the odd data bits of
/// the last four, and each burst's stealing flag, set only for FACCH. The rest belong to
/// the neighbouring blocks, which start four bursts earlier and later.
///
/// ```
/// use osmocore_rs::coding::gsm0503::{
///     AmrCodecId, AmrCodecSet, AmrFrame, AmrInBandPhase, AmrMode, TCH_FR_BURSTS_BITS,
///     TchAfsBlock, TchAfsFrame, tch_afs_decode, tch_afs_encode,
/// };
/// let acs = AmrCodecSet::new(&[AmrMode::Mr59, AmrMode::Mr795, AmrMode::Mr122]).unwrap();
/// let frame = AmrFrame::new(AmrMode::Mr795, &[0x3c; 20]).unwrap();
/// let cmi = AmrCodecId::new(1).unwrap();
/// let mut bursts = [0; TCH_FR_BURSTS_BITS];
/// tch_afs_encode(&mut bursts, &TchAfsBlock::Speech(frame), cmi);
/// let soft = bursts.map(|bit| if bit == 0 { 127 } else { -127 });
/// let decoded = tch_afs_decode(&soft, &acs, AmrInBandPhase::Indication, cmi, None);
/// assert_eq!(decoded.frame, Some(TchAfsFrame::Speech(frame)));
/// assert_eq!(decoded.cmi, Some(cmi));
/// ```
pub fn tch_afs_encode(
    bursts: &mut [u8; TCH_FR_BURSTS_BITS],
    block: &TchAfsBlock,
    in_band: AmrCodecId,
) {
    let mut d = [0u8; MAX_UNCODED_BITS];
    let mode = match block {
        TchAfsBlock::Facch(l2) => return map_block(bursts, &xcch_encode_coded(l2), 1),
        TchAfsBlock::BadFrame(mode) => *mode,
        TchAfsBlock::Speech(frame) => {
            for (bit, value) in d.iter_mut().zip(frame.bits()) {
                *bit = value;
            }
            frame.mode()
        }
    };
    let (code, class1a) = mode_coding(mode);
    let bits = mode.bits();
    // u: the class 1a bits, their CRC, then the rest.
    let mut u = [0u8; MAX_UNCODED_BITS];
    u[..class1a].copy_from_slice(&d[..class1a]);
    if matches!(block, TchAfsBlock::Speech(_)) {
        AMR_CRC6
            .set_bits(&d[..class1a], &mut u[class1a..class1a + CRC_BITS])
            .expect("the sizes are fixed");
    }
    u[class1a + CRC_BITS..bits + CRC_BITS].copy_from_slice(&d[class1a..bits]);
    let mut coded = [0u8; TCH_FR_CODED_BITS];
    coded[..IN_BAND_BITS].copy_from_slice(&TCH_AFS_IN_BAND[usize::from(in_band.get())]);
    let written = crate::base::conv::encode(
        code.code(),
        &u[..bits + CRC_BITS],
        &mut coded[IN_BAND_BITS..],
    )
    .expect("the sizes are fixed");
    debug_assert_eq!(written, SPEECH_CODED_BITS);
    map_block(bursts, &coded, 0);
}

/// Decodes a TCH/AFS block of soft bits.
///
/// `acs` is the channel's codec set. `phase` says whether the block carries a codec mode
/// indication or a command or request, and `last_cmi` is the last indication received,
/// which gives the mode of a block that doesn't carry one.
///
/// With `dtx`, the kind of the previous block (or [`AmrDtxFrame::Other`] to start),
/// DTX blocks are recognised and [`TchAfsDecoded::dtx`] gives the kind of this one:
///
/// - SID_FIRST decodes to a SID_FIRST frame, carrying the CMI or CMC/CMR of `phase`.
/// - A SID_UPDATE spans two windows: the first decodes to no frame and its CMI; the
///   next to a SID_UPDATE frame with its comfort noise and its CMC or CMR. Its mode
///   indication is the mode of `last_cmi`, so update `last_cmi` from the first.
/// - ONSET decodes to no frame and the CMI of the speech that follows, in either phase
///   (3GPP TS 45.009 clause 3.2.1.2).
///
/// C's `gsm0503_tch_afs_decode_dtx` doesn't read the in-band data of SID frames, giving
/// every SID frame the mode of the first codec in the set in the indication phase, and
/// reports an ONSET's CMI as a request in the request phase. See `docs/libosmocore-bugs.md`.
pub fn tch_afs_decode(
    bursts: &[i8; TCH_FR_BURSTS_BITS],
    acs: &AmrCodecSet,
    phase: AmrInBandPhase,
    last_cmi: AmrCodecId,
    dtx: Option<AmrDtxFrame>,
) -> TchAfsDecoded {
    let coded = unmap_block(bursts);
    let mut decoded = TchAfsDecoded::new(dtx.map(|_| AmrDtxFrame::Other));
    if facch_stolen(bursts) {
        let facch = xcch_decode_coded(&coded);
        decoded.frame = facch.data.map(TchAfsFrame::Facch);
        decoded.stolen = true;
        decoded.bit_errors = facch.bit_errors;
        decoded.total_bits = facch.total_bits;
        return decoded;
    }

    if let Some(previous) = dtx {
        let detection = detect_afs_dtx_frame(&coded);
        decoded.dtx = Some(detection.frame);
        decoded.bit_errors = detection.bit_errors;
        decoded.total_bits = detection.total_bits;
        let in_band = detection.in_band;
        match detection.frame {
            AmrDtxFrame::AfsSidFirst => {
                let id = in_band.expect("detected SID frames carry in-band data");
                decoded.in_band(phase, id);
                let mode = match phase {
                    AmrInBandPhase::Indication => acs.get(id),
                    AmrInBandPhase::Request => acs.get(last_cmi),
                };
                decoded.frame = mode.map(|mode| TchAfsFrame::Sid(AmrSidFrame::first(mode)));
                return decoded;
            }
            AmrDtxFrame::AfsSidUpdate | AmrDtxFrame::AfsOnset => {
                decoded.cmi = in_band;
                return decoded;
            }
            AmrDtxFrame::Other if previous == AmrDtxFrame::AfsSidUpdate => {
                decoded.dtx = Some(AmrDtxFrame::AfsSidUpdateCn);
                return sid_update(&coded, acs.get(last_cmi), decoded);
            }
            _ => {}
        }
    }

    let id = nearest_id(&TCH_AFS_IN_BAND, |index| coded[index]);
    let mode = match phase {
        AmrInBandPhase::Indication => acs.get(id),
        AmrInBandPhase::Request => acs.get(id).and(acs.get(last_cmi)),
    };
    let Some(mode) = mode else {
        // C returns the in-band data when it is beyond the codec set, whatever the phase.
        decoded.in_band(phase, id);
        return decoded;
    };
    let (code, class1a) = mode_coding(mode);
    let bits = mode.bits();
    let mut u = [0u8; MAX_UNCODED_BITS];
    decoded.bit_errors = decode_counting_errors(
        code.code(),
        &coded[IN_BAND_BITS..],
        &mut u[..bits + CRC_BITS],
    );
    decoded.total_bits = SPEECH_CODED_BITS as u32;
    let mut d = [0u8; MAX_UNCODED_BITS];
    d[..class1a].copy_from_slice(&u[..class1a]);
    d[class1a..bits].copy_from_slice(&u[class1a + CRC_BITS..bits + CRC_BITS]);
    let parity_ok = AMR_CRC6
        .check_bits(&d[..class1a], &u[class1a..class1a + CRC_BITS])
        .expect("the sizes are fixed");
    if parity_ok {
        decoded.frame = Some(TchAfsFrame::Speech(AmrFrame::from_bits(mode, &d[..bits])));
        decoded.in_band(phase, id);
    }
    decoded
}

/// Decodes the comfort noise window of a SID_UPDATE: its CMC or CMR in the first four of
/// the first 32 bits' every eight, then the coded comfort noise (3GPP TS 45.003 clause
/// 3.9.1).
fn sid_update(
    coded: &[i8; TCH_FR_CODED_BITS],
    mode: Option<AmrMode>,
    mut decoded: TchAfsDecoded,
) -> TchAfsDecoded {
    let sid_coded: [i8; SID_CODED_BITS] =
        std::array::from_fn(|k| coded[SID_CODED_START + 8 * (k / 4) + k % 4]);
    let mut u = [0u8; SID_UNCODED_BITS];
    decoded.bit_errors =
        decode_counting_errors(Gsm0503Code::TchAxsSidUpdate.code(), &sid_coded, &mut u);
    decoded.total_bits = SID_CODED_BITS as u32;
    let (parameters, parity) = u.split_at(AMR_SID_PARAMETER_BITS);
    let parity_ok = AMR_CRC14
        .check_bits(parameters, parity)
        .expect("the sizes are fixed");
    if parity_ok {
        decoded.cmr = Some(nearest_id(&IN_BAND_16, |index| {
            coded[8 * (index / 4) + index % 4]
        }));
        let parameters = parameters.try_into().expect("the sizes are fixed");
        decoded.frame = mode.map(|mode| {
            TchAfsFrame::Sid(AmrSidFrame::update(parameters, mode).expect("decoded bits"))
        });
    }
    decoded
}

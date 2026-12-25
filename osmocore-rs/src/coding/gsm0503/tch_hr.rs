// SPDX-License-Identifier: GPL-3.0-or-later

//! TCH/HS and FACCH/H encoding and decoding.

use super::BlockLengthError;
use super::codes::Gsm0503Code;
use super::codes::decode_counting_errors;
use super::interleaving::{tch_fr_position, tch_hr_position};
use super::parity::TCH_FR_CRC3;
use super::tch_fr::{TCH_BURST_BITS, TCH_BURST_DATA_BITS};
use super::xcch::{XCCH_L2_BYTES, XcchDecoded, xcch_decode_coded, xcch_encode_coded};
use crate::codec::{GSM_HR_BYTES, GSM620_UNVOICED_BITORDER, GSM620_VOICED_BITORDER};

/// Bits in the six bursts a FACCH/H block is spread over. A speech block uses the
/// first four.
pub const TCH_HR_BURSTS_BITS: usize = 6 * TCH_BURST_BITS;
/// Data bits in the four bursts of a TCH/HS block. A block fills half of them.
pub const TCH_HR_INTERLEAVED_BITS: usize = 4 * TCH_BURST_DATA_BITS;
/// Bits of a TCH/HS block after channel coding.
pub const TCH_HR_CODED_BITS: usize = 228;
/// Bytes of an HR frame in RTP format with RFC 5993's ToC octet before it.
pub const GSM_HR_BYTES_RTP_RFC5993: usize = GSM_HR_BYTES + 1;

/// Bits of an HR frame.
const SPEECH_BITS: usize = 8 * GSM_HR_BYTES;
/// Class 1 bits, which the convolutional code protects.
const CLASS1_BITS: usize = 95;
/// The last 22 class 1 bits, the most important, which the 3-bit CRC protects.
const PROTECTED: std::ops::Range<usize> = 73..CLASS1_BITS;
/// Class 1 bits plus the CRC, the input of the convolutional code.
const UNCODED_BITS: usize = CLASS1_BITS + 3;
/// Convolutionally coded bits; the rest of a block are class 2 bits, sent uncoded.
const CONV_CODED_BITS: usize = 211;
/// The two mode bits of an HR frame, which pick the bit order: 0 is unvoiced, the rest
/// voiced. Both orders put them at 94 and 93 in channel order.
const MODE_BITS: [usize; 2] = [34, 35];
/// Stealing flag positions in a burst: `hl` goes with the odd data bits, `hu` with the
/// even ones.
pub(super) const HL: usize = 57;
pub(super) const HU: usize = 58;
/// The bursts a FACCH/H sub-block goes to: the first two take even data bits of bursts
/// 0 to 3, the next two the odd data bits of bursts 4 and 5, then 2 and 3.
const FACCH_BURSTS: [usize; 8] = [0, 1, 2, 3, 4, 5, 2, 3];

/// A frame carried on a TCH/H channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TchHrFrame {
    /// An HR frame in the canonical format of ETSI TS 101 318, without a header.
    Hr([u8; GSM_HR_BYTES]),
    /// A FACCH/H L2 frame, which steals the block and the next one from speech.
    Facch([u8; XCCH_L2_BYTES]),
}

impl TchHrFrame {
    /// Picks the frame type from the length, as C's `gsm0503_tch_hr_encode` does: 14
    /// bytes are HR, 15 bytes HR after RFC 5993's ToC octet, and 23 FACCH. The ToC octet
    /// is dropped without being checked. Any other length is an error.
    pub fn from_bytes(data: &[u8]) -> Result<Self, BlockLengthError> {
        let error = BlockLengthError(data.len());
        match data.len() {
            GSM_HR_BYTES => data.try_into().map(Self::Hr).map_err(|_| error),
            GSM_HR_BYTES_RTP_RFC5993 => data[1..].try_into().map(Self::Hr).map_err(|_| error),
            XCCH_L2_BYTES => data.try_into().map(Self::Facch).map_err(|_| error),
            _ => Err(error),
        }
    }

    /// The frame's bytes.
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Hr(data) => data,
            Self::Facch(data) => data,
        }
    }
}

/// The result of [`tch_hr_decode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TchHrDecoded {
    /// The frame, or `None` if a parity check failed.
    pub frame: Option<TchHrFrame>,
    /// Whether the block was decoded as FACCH: it starts at a FACCH/H position and its
    /// stealing flags mark it as FACCH. It then decodes as FACCH or not at all.
    pub stolen: bool,
    /// Whether the speech block's own four stealing flags, `hu` of the first two bursts
    /// and `hl` of the next two, lean to 1. A FACCH/H sets them on both speech blocks it
    /// replaces. On a block that can't start a FACCH/H, they are the only sign that the
    /// bursts hold the second half of one, which the 3-bit speech CRC passes about one
    /// time in eight. Treat a speech frame with this set as bad.
    pub flags_stolen: bool,
    /// Coded bits that disagree with the decoder's best path. An unknown soft bit of
    /// 0 counts as an error. Counted even when a parity check fails. Speech counts only
    /// its convolutionally coded bits, not the class 2 bits.
    pub bit_errors: u32,
    /// Coded bits compared to produce `bit_errors`: 456 for FACCH, 211 for speech.
    pub total_bits: u32,
}

/// Encodes a frame into a TCH/H block, or with `None` a block that the receiver will
/// take as a bad frame.
///
/// A speech block is spread over four bursts: the even data bits of the first two and
/// the odd data bits of the last two, with one stealing flag in each. A FACCH frame
/// takes six bursts: the even data bits of the first two, all of the middle two and the
/// odd data bits of the last two, with every stealing flag of the block set. Only those
/// positions are written; the rest belong to the neighbouring blocks, which start two
/// bursts earlier and later.
///
/// The bad-frame block codes all-zero bits with all-zero parity, which no decoder
/// accepts, as C does for a zero-length frame.
///
/// ```
/// use osmocore_rs::coding::gsm0503::{
///     TCH_HR_BURSTS_BITS, TchHrFrame, tch_hr_decode, tch_hr_encode,
/// };
/// let frame = [0x5a; 14];
/// let mut bursts = [0; TCH_HR_BURSTS_BITS];
/// tch_hr_encode(&mut bursts, Some(&TchHrFrame::Hr(frame)));
/// let soft = bursts.map(|bit| if bit == 0 { 127 } else { -127 });
/// let decoded = tch_hr_decode(&soft, true);
/// assert_eq!(decoded.frame, Some(TchHrFrame::Hr(frame)));
/// assert_eq!((decoded.bit_errors, decoded.total_bits), (0, 211));
/// ```
pub fn tch_hr_encode(bursts: &mut [u8; TCH_HR_BURSTS_BITS], frame: Option<&TchHrFrame>) {
    match frame {
        Some(TchHrFrame::Hr(data)) => map_speech(bursts, &speech_coded(&channel_order(data))),
        Some(TchHrFrame::Facch(l2)) => tch_hr_facch_encode(bursts, l2),
        None => map_speech(bursts, &bad_frame_coded()),
    }
}

/// Decodes a TCH/H block of soft bits.
///
/// `facch_start` says whether a FACCH/H block may start with the block's first burst:
/// on each subchannel, three of the six speech blocks in a 26-frame multiframe, given by
/// 3GPP TS 45.002 clause 7 table 1. There the stealing flags decide between FACCH and
/// speech. Elsewhere the block always decodes as speech, and
/// [`TchHrDecoded::flags_stolen`] tells whether it is the second half of a FACCH/H.
/// C's `gsm0503_tch_hr_decode2` takes the inverse as `odd`, which its documentation
/// wrongly calls an odd frame number. Speech reads only the first four bursts.
pub fn tch_hr_decode(bursts: &[i8; TCH_HR_BURSTS_BITS], facch_start: bool) -> TchHrDecoded {
    let flags_stolen = speech_flags_stolen(bursts);
    if facch_start && facch_stolen(bursts) {
        let decoded = xcch_decode_coded(&unmap_facch(bursts));
        return TchHrDecoded {
            frame: decoded.data.map(TchHrFrame::Facch),
            stolen: true,
            flags_stolen,
            bit_errors: decoded.bit_errors,
            total_bits: decoded.total_bits,
        };
    }

    let coded = unmap_speech(bursts);
    let mut uncoded = [0u8; UNCODED_BITS];
    let bit_errors = decode_counting_errors(
        Gsm0503Code::TchHr.code(),
        &coded[..CONV_CODED_BITS],
        &mut uncoded,
    );
    let mut d = [0u8; SPEECH_BITS];
    d[..CLASS1_BITS].copy_from_slice(&uncoded[..CLASS1_BITS]);
    for (bit, soft) in d[CLASS1_BITS..].iter_mut().zip(&coded[CONV_CODED_BITS..]) {
        *bit = u8::from(*soft < 0);
    }
    let frame = TCH_FR_CRC3
        .check_bits(&d[PROTECTED], &uncoded[CLASS1_BITS..])
        .expect("the sizes are fixed")
        .then(|| TchHrFrame::Hr(frame_order(&d)));
    TchHrDecoded {
        frame,
        stolen: false,
        flags_stolen,
        bit_errors,
        total_bits: CONV_CODED_BITS as u32,
    }
}

/// Encodes a FACCH/H L2 frame into six bursts, with every stealing flag of the block
/// set. Writes the same positions as [`tch_hr_encode`] does for FACCH.
pub fn tch_hr_facch_encode(bursts: &mut [u8; TCH_HR_BURSTS_BITS], l2: &[u8; XCCH_L2_BYTES]) {
    for (k, bit) in xcch_encode_coded(l2).iter().enumerate() {
        bursts[facch_position(k)] = *bit;
    }
    for burst in 0..4 {
        bursts[burst * TCH_BURST_BITS + HU] = 1;
        bursts[(burst + 2) * TCH_BURST_BITS + HL] = 1;
    }
}

/// Decodes a FACCH/H block, or returns `None` if its stealing flags don't mark it as
/// FACCH.
pub fn tch_hr_facch_decode(bursts: &[i8; TCH_HR_BURSTS_BITS]) -> Option<XcchDecoded> {
    facch_stolen(bursts).then(|| xcch_decode_coded(&unmap_facch(bursts)))
}

/// Whether a speech block's stealing flags, `hu` of bursts 0 and 1 and `hl` of bursts 2
/// and 3, sum to less than zero, so lean to 1.
pub(super) fn speech_flags_stolen(bursts: &[i8; TCH_HR_BURSTS_BITS]) -> bool {
    (0..4)
        .map(|burst| i32::from(bursts[burst * TCH_BURST_BITS + if burst < 2 { HU } else { HL }]))
        .sum::<i32>()
        < 0
}

/// Whether a block is FACCH: the `hu` flags of its first four bursts and the `hl` flags
/// of its last four sum to less than zero, so lean to 1.
pub(super) fn facch_stolen(bursts: &[i8; TCH_HR_BURSTS_BITS]) -> bool {
    (0..4)
        .map(|burst| {
            i32::from(bursts[burst * TCH_BURST_BITS + HU])
                + i32::from(bursts[(burst + 2) * TCH_BURST_BITS + HL])
        })
        .sum::<i32>()
        < 0
}

/// Where data bit `index` of burst `burst` sits, around the stealing flags.
pub(super) const fn burst_position(burst: usize, index: usize) -> usize {
    burst * TCH_BURST_BITS + if index < HL { index } else { index + 2 }
}

/// Where FACCH/H coded bit `k` goes in the six bursts.
const fn facch_position(k: usize) -> usize {
    let (block, index) = tch_fr_position(k);
    burst_position(FACCH_BURSTS[block], index)
}

/// Where speech coded bit `k` goes in the four bursts.
const fn speech_position(k: usize) -> usize {
    let (burst, index) = tch_hr_position(k);
    burst_position(burst, index)
}

pub(super) fn unmap_facch(bursts: &[i8; TCH_HR_BURSTS_BITS]) -> [i8; 456] {
    std::array::from_fn(|k| bursts[facch_position(k)])
}

pub(super) fn unmap_speech(bursts: &[i8; TCH_HR_BURSTS_BITS]) -> [i8; TCH_HR_CODED_BITS] {
    std::array::from_fn(|k| bursts[speech_position(k)])
}

/// Writes a speech block and its stealing flags, cleared: `hu` in the first two bursts
/// and `hl` in the last two.
pub(super) fn map_speech(bursts: &mut [u8; TCH_HR_BURSTS_BITS], coded: &[u8; TCH_HR_CODED_BITS]) {
    for (k, bit) in coded.iter().enumerate() {
        bursts[speech_position(k)] = *bit;
    }
    for burst in 0..4 {
        bursts[burst * TCH_BURST_BITS + if burst < 2 { HU } else { HL }] = 0;
    }
}

/// Channel codes 112 speech bits in channel order, most important class 1 bits last.
fn speech_coded(d: &[u8; SPEECH_BITS]) -> [u8; TCH_HR_CODED_BITS] {
    let mut uncoded = [0u8; UNCODED_BITS];
    uncoded[..CLASS1_BITS].copy_from_slice(&d[..CLASS1_BITS]);
    TCH_FR_CRC3
        .set_bits(&d[PROTECTED], &mut uncoded[CLASS1_BITS..])
        .expect("the sizes are fixed");
    let mut coded = [0u8; TCH_HR_CODED_BITS];
    coded[CONV_CODED_BITS..].copy_from_slice(&d[CLASS1_BITS..]);
    conv_encode(&uncoded, &mut coded);
    coded
}

fn bad_frame_coded() -> [u8; TCH_HR_CODED_BITS] {
    let mut coded = [0u8; TCH_HR_CODED_BITS];
    conv_encode(&[0; UNCODED_BITS], &mut coded);
    coded
}

fn conv_encode(uncoded: &[u8; UNCODED_BITS], coded: &mut [u8; TCH_HR_CODED_BITS]) {
    let written = crate::base::conv::encode(
        Gsm0503Code::TchHr.code(),
        uncoded,
        &mut coded[..CONV_CODED_BITS],
    )
    .expect("the sizes are fixed");
    debug_assert_eq!(written, CONV_CODED_BITS);
}

/// The bit order for a frame whose mode bits are `mode`.
fn bit_order(mode: [u8; 2]) -> &'static [u16; SPEECH_BITS] {
    if mode == [0, 0] {
        &GSM620_UNVOICED_BITORDER
    } else {
        &GSM620_VOICED_BITORDER
    }
}

/// Takes an HR frame's bits into channel order.
fn channel_order(data: &[u8; GSM_HR_BYTES]) -> [u8; SPEECH_BITS] {
    let b: [u8; SPEECH_BITS] = std::array::from_fn(|i| (data[i / 8] >> (7 - i % 8)) & 1);
    bit_order(MODE_BITS.map(|i| b[i])).map(|index| b[usize::from(index)])
}

/// Reverses [`channel_order`]. The mode bits sit at 94 and 93 in both orders.
fn frame_order(d: &[u8; SPEECH_BITS]) -> [u8; GSM_HR_BYTES] {
    let mut data = [0u8; GSM_HR_BYTES];
    for (bit, index) in d.iter().zip(bit_order([d[94], d[93]])) {
        let index = usize::from(*index);
        data[index / 8] |= bit << (7 - index % 8);
    }
    data
}

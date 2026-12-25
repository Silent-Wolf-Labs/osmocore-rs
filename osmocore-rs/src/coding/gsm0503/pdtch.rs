// SPDX-License-Identifier: GPL-3.0-or-later

//! PDTCH CS-1 to CS-4 (GPRS) encoding and decoding.

use super::BlockLengthError;
use super::codes::Gsm0503Code;
use super::codes::decode_counting_errors;
use super::interleaving::{xcch_deinterleave, xcch_interleave};
use super::mapping::{xcch_burst_map, xcch_burst_unmap};
use super::parity::{CS234_CRC16, FIRE_CRC40};
use super::xcch::{
    XCCH_BURST_BITS, XCCH_BURST_DATA_BITS, XCCH_BURSTS_BITS, XCCH_CODED_BITS, xcch_code,
};
use crate::base::bits::{pack_into_offset, unpack_into_offset};
use crate::base::conv;

/// Bits in the four bursts of a PDTCH block, stealing flags included.
pub const PDTCH_BURSTS_BITS: usize = XCCH_BURSTS_BITS;

/// The GPRS coding scheme of a PDTCH block, which its length and its stealing flags
/// give.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CodingScheme {
    /// 23 bytes, coded like xCCH.
    Cs1,
    /// 34 bytes, the last with one spare bit.
    Cs2,
    /// 40 bytes, the last with five spare bits.
    Cs3,
    /// 54 bytes, the last with one spare bit, without convolutional coding.
    Cs4,
}

impl CodingScheme {
    /// All four, in order.
    pub const ALL: [Self; 4] = [Self::Cs1, Self::Cs2, Self::Cs3, Self::Cs4];

    /// Bytes in a block, the last of which may hold spare bits.
    pub const fn block_bytes(self) -> usize {
        match self {
            Self::Cs1 => 23,
            Self::Cs2 => 34,
            Self::Cs3 => 40,
            Self::Cs4 => 54,
        }
    }

    /// Block bits that are coded: the rest of the last byte is spare.
    pub const fn block_bits(self) -> usize {
        match self {
            Self::Cs1 => 184,
            Self::Cs2 => 271,
            Self::Cs3 => 315,
            Self::Cs4 => 431,
        }
    }

    /// The stealing flags `hl(B)` and `hn(B)` of bursts 0 to 3, which tell the receiver
    /// the coding scheme: 3GPP TS 45.003 5.1.1 to 5.1.4.
    pub(super) const fn stealing_flags(self) -> [u8; 8] {
        match self {
            Self::Cs1 => [1, 1, 1, 1, 1, 1, 1, 1],
            Self::Cs2 => [1, 1, 0, 0, 1, 0, 0, 0],
            Self::Cs3 => [0, 0, 1, 0, 0, 0, 0, 1],
            Self::Cs4 => [0, 0, 0, 1, 0, 1, 1, 0],
        }
    }
}

/// A PDTCH RLC/MAC block, whose length gives its coding scheme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PdtchBlock {
    Cs1([u8; 23]),
    Cs2([u8; 34]),
    Cs3([u8; 40]),
    Cs4([u8; 54]),
}

impl PdtchBlock {
    /// Picks the coding scheme from the length, as C's `gsm0503_pdtch_encode` does. Any
    /// other length is an error.
    pub fn from_bytes(data: &[u8]) -> Result<Self, BlockLengthError> {
        let error = BlockLengthError(data.len());
        match data.len() {
            23 => data.try_into().map(Self::Cs1).map_err(|_| error),
            34 => data.try_into().map(Self::Cs2).map_err(|_| error),
            40 => data.try_into().map(Self::Cs3).map_err(|_| error),
            54 => data.try_into().map(Self::Cs4).map_err(|_| error),
            _ => Err(error),
        }
    }

    /// The block's bytes.
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Cs1(data) => data,
            Self::Cs2(data) => data,
            Self::Cs3(data) => data,
            Self::Cs4(data) => data,
        }
    }

    pub const fn coding_scheme(&self) -> CodingScheme {
        match self {
            Self::Cs1(_) => CodingScheme::Cs1,
            Self::Cs2(_) => CodingScheme::Cs2,
            Self::Cs3(_) => CodingScheme::Cs3,
            Self::Cs4(_) => CodingScheme::Cs4,
        }
    }

    /// The Uplink State Flag of a downlink block: the low three bits of the first byte.
    pub fn usf(&self) -> u8 {
        self.as_bytes()[0] & 7
    }
}

/// The result of [`pdtch_decode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PdtchDecoded {
    /// The block, or `None` if the parity check failed. Spare bits of the last byte
    /// are 0.
    pub block: Option<PdtchBlock>,
    /// The coding scheme whose stealing flags are nearest the received ones.
    pub coding_scheme: CodingScheme,
    /// The Uplink State Flag, 0 to 7, decoded even when the parity check fails. It
    /// matters only on the downlink. CS-2 to CS-4 take the nearest USF code word.
    pub usf: u8,
    /// Coded bits that disagree with the decoder's best path; an unknown soft bit of 0
    /// counts as an error. CS-4 has no code to check against, so it reports 0, or all
    /// 444 bits when the parity check fails, as C does.
    pub bit_errors: u32,
    /// Coded bits compared to produce `bit_errors`: 456, or 444 for CS-4, whose 12 USF
    /// bits aren't counted.
    pub total_bits: u32,
}

/// Encodes a PDTCH block into four bursts of unpacked bits, with the stealing flags of
/// its coding scheme.
///
/// ```
/// use osmocore_rs::coding::gsm0503::{PdtchBlock, pdtch_decode, pdtch_encode};
/// let mut data = [0x2a; 34];
/// data[33] &= 0x7f; // the spare bit
/// let bursts = pdtch_encode(&PdtchBlock::Cs2(data));
/// let decoded = pdtch_decode(&bursts.map(|bit| if bit == 0 { 127 } else { -127 }));
/// assert_eq!(decoded.block, Some(PdtchBlock::Cs2(data)));
/// assert_eq!(decoded.usf, 2);
/// ```
pub fn pdtch_encode(block: &PdtchBlock) -> [u8; PDTCH_BURSTS_BITS] {
    let scheme = block.coding_scheme();
    let coded = match block {
        PdtchBlock::Cs1(data) => cs1_coded(data),
        PdtchBlock::Cs2(data) => convolutional_coded(scheme, data),
        PdtchBlock::Cs3(data) => convolutional_coded(scheme, data),
        PdtchBlock::Cs4(data) => cs4_coded(data),
    };
    let interleaved = xcch_interleave(&coded);
    let flags = scheme.stealing_flags();
    let mut output = [0u8; PDTCH_BURSTS_BITS];
    let (bursts, _) = output.as_chunks_mut::<XCCH_BURST_BITS>();
    let (data, _) = interleaved.as_chunks::<XCCH_BURST_DATA_BITS>();
    for (index, (burst, data)) in bursts.iter_mut().zip(data).enumerate() {
        xcch_burst_map(
            data,
            burst,
            Some(flags[2 * index]),
            Some(flags[2 * index + 1]),
        );
    }
    output
}

/// Decodes four bursts of soft bits. The stealing flags pick the coding scheme: the
/// nearest of the four, the first on a tie.
pub fn pdtch_decode(bursts: &[i8; PDTCH_BURSTS_BITS]) -> PdtchDecoded {
    let mut interleaved = [0i8; XCCH_CODED_BITS];
    let mut flags = [0i8; 8];
    let (data, _) = interleaved.as_chunks_mut::<XCCH_BURST_DATA_BITS>();
    let (bursts, _) = bursts.as_chunks::<XCCH_BURST_BITS>();
    for (index, (data, burst)) in data.iter_mut().zip(bursts).enumerate() {
        (*data, flags[2 * index], flags[2 * index + 1]) = xcch_burst_unmap(burst);
    }
    let coded = xcch_deinterleave(&interleaved);
    let scheme = nearest(CodingScheme::ALL, |scheme| {
        soft_distance(&scheme.stealing_flags(), &flags)
    });
    match scheme {
        CodingScheme::Cs1 => cs1_decode(&coded),
        CodingScheme::Cs2 | CodingScheme::Cs3 => convolutional_decode(scheme, &coded),
        CodingScheme::Cs4 => cs4_decode(&coded),
    }
}

/// Returns the first candidate with the smallest distance.
fn nearest<T: Copy, const N: usize>(candidates: [T; N], distance: impl Fn(T) -> u32) -> T {
    let mut best = candidates[0];
    let mut best_distance = distance(best);
    for candidate in &candidates[1..] {
        let candidate_distance = distance(*candidate);
        if candidate_distance < best_distance {
            (best, best_distance) = (*candidate, candidate_distance);
        }
    }
    best
}

/// How far soft bits are from the bits they should be: 0 reads as 127, 1 as -127.
fn soft_distance(bits: &[u8], soft: &[i8]) -> u32 {
    bits.iter()
        .zip(soft)
        .map(|(bit, soft)| {
            let expected: i32 = if *bit == 0 { 127 } else { -127 };
            expected.abs_diff(i32::from(*soft))
        })
        .sum()
}

/// The USF code words of CS-2 and CS-3: 3GPP TS 45.003 5.1.2.2 and 5.1.3.2 precode the
/// three USF bits into six. Entry `i` is the code word for bit `i` of the USF, and a
/// USF's word is the sum of the words for its bits.
const USF_SIX: [[u8; 6]; 3] = [[1, 0, 0, 1, 0, 1], [0, 1, 0, 1, 1, 0], [0, 0, 1, 0, 1, 1]];
/// The USF code words of CS-4 (3GPP TS 45.003 5.1.4.2), as for [`USF_SIX`].
const USF_TWELVE: [[u8; 12]; 3] = [
    [1, 1, 0, 1, 0, 0, 0, 0, 1, 0, 1, 1],
    [0, 0, 1, 1, 0, 1, 1, 1, 0, 1, 1, 0],
    [0, 0, 0, 0, 1, 1, 0, 1, 1, 1, 0, 1],
];

/// The CS-4 code word for a USF, which MCS-1 to MCS-4 use too.
pub(super) fn usf_twelve(usf: u8) -> [u8; 12] {
    usf_code(&USF_TWELVE, usf)
}

/// The code word for a USF.
fn usf_code<const N: usize>(words: &[[u8; N]; 3], usf: u8) -> [u8; N] {
    let mut code = [0u8; N];
    for (bit, word) in words.iter().enumerate() {
        if usf >> bit & 1 == 1 {
            for (code, word) in code.iter_mut().zip(word) {
                *code ^= word;
            }
        }
    }
    code
}

const USFS: [u8; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

/// A block's coded bits, least significant bit of each byte first.
fn block_bits(data: &[u8], bits: usize, output: &mut [u8]) {
    unpack_into_offset(output, 0, data, 0, bits, true).expect("the sizes are fixed");
}

/// The block whose coded bits are `bits`, with the spare bits 0.
fn block_from_bits(scheme: CodingScheme, bits: &[u8]) -> PdtchBlock {
    let mut data = [0u8; 54];
    pack_into_offset(&mut data, 0, bits, 0, scheme.block_bits(), true)
        .expect("the sizes are fixed");
    PdtchBlock::from_bytes(&data[..scheme.block_bytes()]).expect("a coding scheme length")
}

/// The USF from the first three block bits.
fn usf_of(bits: &[u8]) -> u8 {
    bits[0] | bits[1] << 1 | bits[2] << 2
}

fn cs1_coded(data: &[u8; 23]) -> [u8; XCCH_CODED_BITS] {
    let mut uncoded = [0u8; 224];
    let (bits, parity) = uncoded.split_at_mut(184);
    block_bits(data, 184, bits);
    FIRE_CRC40
        .set_bits(bits, parity)
        .expect("the sizes are fixed");
    let mut coded = [0u8; XCCH_CODED_BITS];
    conv::encode(xcch_code(), &uncoded, &mut coded).expect("the sizes are fixed");
    coded
}

fn cs1_decode(coded: &[i8; XCCH_CODED_BITS]) -> PdtchDecoded {
    let mut uncoded = [0u8; 224];
    let bit_errors = decode_counting_errors(xcch_code(), coded, &mut uncoded);
    let (bits, parity) = uncoded.split_at(184);
    let block = FIRE_CRC40
        .check_bits(bits, parity)
        .expect("the sizes are fixed")
        .then(|| block_from_bits(CodingScheme::Cs1, bits));
    PdtchDecoded {
        block,
        coding_scheme: CodingScheme::Cs1,
        // The USF isn't precoded in CS-1: it is the first three bits.
        usf: usf_of(bits),
        bit_errors,
        total_bits: XCCH_CODED_BITS as u32,
    }
}

/// The convolutional code and input length of CS-2 or CS-3.
fn code_of(scheme: CodingScheme) -> (Gsm0503Code, usize) {
    match scheme {
        CodingScheme::Cs2 => (Gsm0503Code::Cs2, 290),
        _ => (Gsm0503Code::Cs3, 334),
    }
}

/// CS-2 and CS-3: the block bits after the six-bit USF code word, the parity over the
/// block bits with the USF itself, then the punctured convolutional code.
fn convolutional_coded(scheme: CodingScheme, data: &[u8]) -> [u8; XCCH_CODED_BITS] {
    let (code, len) = code_of(scheme);
    let bits = scheme.block_bits();
    let mut uncoded = [0u8; 334];
    block_bits(data, bits, &mut uncoded[3..3 + bits]);
    let (block, parity) = uncoded[3..len].split_at_mut(bits);
    CS234_CRC16
        .set_bits(block, parity)
        .expect("the sizes are fixed");
    let word = usf_code(&USF_SIX, usf_of(&uncoded[3..6]));
    uncoded[..6].copy_from_slice(&word);
    let mut coded = [0u8; XCCH_CODED_BITS];
    let written =
        conv::encode(code.code(), &uncoded[..len], &mut coded).expect("the sizes are fixed");
    debug_assert_eq!(written, XCCH_CODED_BITS);
    coded
}

fn convolutional_decode(scheme: CodingScheme, coded: &[i8; XCCH_CODED_BITS]) -> PdtchDecoded {
    let (code, len) = code_of(scheme);
    let mut uncoded = [0u8; 334];
    let bit_errors = decode_counting_errors(code.code(), coded, &mut uncoded[..len]);
    let usf = nearest(USFS, |usf| {
        let word = usf_code(&USF_SIX, usf);
        word.iter().zip(&uncoded).filter(|(a, b)| a != b).count() as u32
    });
    for (bit, value) in uncoded[3..6].iter_mut().enumerate() {
        *value = usf >> bit & 1;
    }
    let (block, parity) = uncoded[3..len].split_at(scheme.block_bits());
    let block = CS234_CRC16
        .check_bits(block, parity)
        .expect("the sizes are fixed")
        .then(|| block_from_bits(scheme, block));
    PdtchDecoded {
        block,
        coding_scheme: scheme,
        usf,
        bit_errors,
        total_bits: XCCH_CODED_BITS as u32,
    }
}

/// CS-4: the twelve-bit USF code word, the block bits after the USF and the parity,
/// without convolutional coding.
fn cs4_coded(data: &[u8; 54]) -> [u8; XCCH_CODED_BITS] {
    let mut coded = [0u8; XCCH_CODED_BITS];
    block_bits(data, 431, &mut coded[9..440]);
    let (block, parity) = coded[9..].split_at_mut(431);
    CS234_CRC16
        .set_bits(block, parity)
        .expect("the sizes are fixed");
    coded[..12].copy_from_slice(&usf_code(&USF_TWELVE, data[0] & 7));
    coded
}

fn cs4_decode(coded: &[i8; XCCH_CODED_BITS]) -> PdtchDecoded {
    let usf = nearest(USFS, |usf| {
        soft_distance(&usf_code(&USF_TWELVE, usf), &coded[..12])
    });
    let mut bits = [0u8; XCCH_CODED_BITS];
    for (bit, soft) in bits.iter_mut().zip(coded).skip(12) {
        *bit = u8::from(*soft < 0);
    }
    for (bit, value) in bits[9..12].iter_mut().enumerate() {
        *value = usf >> bit & 1;
    }
    let (block, parity) = bits[9..].split_at(431);
    let block = CS234_CRC16
        .check_bits(block, parity)
        .expect("the sizes are fixed")
        .then(|| block_from_bits(CodingScheme::Cs4, block));
    let total_bits = (XCCH_CODED_BITS - 12) as u32;
    PdtchDecoded {
        bit_errors: if block.is_some() { 0 } else { total_bits },
        block,
        coding_scheme: CodingScheme::Cs4,
        usf,
        total_bits,
    }
}

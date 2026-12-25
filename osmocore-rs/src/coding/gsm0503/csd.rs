// SPDX-License-Identifier: GPL-3.0-or-later

//! Circuit switched data channels: TCH/F14.4, TCH/F9.6, TCH/F4.8, TCH/H4.8, TCH/F2.4
//! and TCH/H2.4 (3GPP TS 45.003 clauses 3.3 to 3.8).

use std::fmt;

use crate::base::conv;

use super::codes::Gsm0503Code;
use super::codes::decode_counting_errors;
use super::interleaving::tch_f96_position;
use super::tch_fr::{
    TCH_BURST_BITS, TCH_BURST_DATA_BITS, TCH_FR_BURSTS_BITS, TCH_FR_CODED_BITS, map_block,
    unmap_block,
};

/// Bursts a TCH/F9.6-interleaved block spans. A new block starts every fourth burst.
pub const TCH_CSD_BURSTS: usize = 22;
/// Burst bits of a TCH/F9.6-interleaved block, flags included.
pub const TCH_CSD_BURSTS_BITS: usize = TCH_CSD_BURSTS * TCH_BURST_BITS;
/// Data bits of the bursts a TCH/F9.6-interleaved block spans.
pub const TCH_CSD_INTERLEAVED_BITS: usize = TCH_CSD_BURSTS * TCH_BURST_DATA_BITS;
/// Data bits of a TCH/F2.4 block: two 36-bit data frames.
pub const TCH_F24_DATA_BITS: usize = 72;
/// The largest block, TCH/F14.4's.
const MAX_DATA_BITS: usize = 290;
/// TCH/F4.8 and TCH/H2.4 code 152 bits at rate 1/3.
const F48_UNCODED_BITS: usize = 152;
/// TCH/F4.8 adds four zero bits after every 15 data bits.
const F48_GROUP_BITS: usize = 15;
const F48_GROUP_SPACING: usize = 19;
/// TCH/H2.4 codes each half of its block on its own, ending in four zero tail bits.
const H24_HALF_CODED_BITS: usize = TCH_FR_CODED_BITS / 2;

/// A circuit switched data channel interleaved over 22 bursts like TCH/F9.6. TCH/F2.4,
/// interleaved like TCH/FS, has its own functions, [`tch_f24_encode`] and
/// [`tch_f24_decode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CsdRate {
    /// TCH/F14.4, 14.5 kbit/s on the radio interface (clause 3.8).
    TchF144,
    /// TCH/F9.6, 12.0 kbit/s (clause 3.3).
    TchF96,
    /// TCH/F4.8, 6.0 kbit/s at full rate (clause 3.4).
    TchF48,
    /// TCH/H4.8, 6.0 kbit/s at half rate, coded as TCH/F9.6 (clause 3.5).
    TchH48,
    /// TCH/H2.4, 3.6 kbit/s at half rate (clause 3.7).
    TchH24,
}

impl CsdRate {
    pub const ALL: [Self; 5] = [
        Self::TchF144,
        Self::TchF96,
        Self::TchF48,
        Self::TchH48,
        Self::TchH24,
    ];

    /// Data bits in a block: 290, 240, 120, 240 and 144.
    pub const fn data_bits(self) -> usize {
        match self {
            Self::TchF144 => 290,
            Self::TchF96 | Self::TchH48 => 240,
            Self::TchF48 => 120,
            Self::TchH24 => 2 * TCH_F24_DATA_BITS,
        }
    }
}

/// Why data can't be a CSD block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CsdDataError {
    /// The block holds a different number of bits.
    Length { expected: usize, actual: usize },
    /// The byte at `index` isn't an unpacked bit, 0 or 1.
    NotABit { index: usize },
}

impl fmt::Display for CsdDataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length { expected, actual } => {
                write!(f, "a CSD block holds {expected} bits, not {actual}")
            }
            Self::NotABit { index } => write!(f, "byte {index} is not a bit"),
        }
    }
}

impl std::error::Error for CsdDataError {}

fn check_bits(bits: &[u8], expected: usize) -> Result<(), CsdDataError> {
    if bits.len() != expected {
        return Err(CsdDataError::Length {
            expected,
            actual: bits.len(),
        });
    }
    match bits.iter().position(|bit| *bit > 1) {
        Some(index) => Err(CsdDataError::NotABit { index }),
        None => Ok(()),
    }
}

/// The data bits of one block of a [`CsdRate`] channel, unpacked one to a byte, first
/// sent first.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CsdFrame {
    rate: CsdRate,
    bits: [u8; MAX_DATA_BITS],
}

impl CsdFrame {
    /// A block of `bits`, which must hold [`CsdRate::data_bits`] bytes, each 0 or 1.
    pub fn new(rate: CsdRate, bits: &[u8]) -> Result<Self, CsdDataError> {
        check_bits(bits, rate.data_bits())?;
        let mut frame = Self {
            rate,
            bits: [0; MAX_DATA_BITS],
        };
        frame.bits[..bits.len()].copy_from_slice(bits);
        Ok(frame)
    }

    pub fn rate(&self) -> CsdRate {
        self.rate
    }

    pub fn bits(&self) -> &[u8] {
        &self.bits[..self.rate.data_bits()]
    }
}

impl fmt::Debug for CsdFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CsdFrame")
            .field("rate", &self.rate)
            .field("bits", &self.bits())
            .finish()
    }
}

/// The result of [`tch_csd_decode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CsdDecoded {
    /// The decoder's best guess at the block. Data channels have no parity check, so a
    /// block always decodes.
    pub frame: CsdFrame,
    /// Coded bits that disagree with the decoder's best path. An unknown soft bit of 0
    /// counts as an error, and so does each bit a FACCH stole.
    pub bit_errors: u32,
    /// Coded bits compared to produce `bit_errors`, always 456.
    pub total_bits: u32,
}

/// The result of [`tch_f24_decode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TchF24Decoded {
    /// The decoder's best guess at the 72 data bits.
    pub data: [u8; TCH_F24_DATA_BITS],
    /// As [`CsdDecoded::bit_errors`].
    pub bit_errors: u32,
    /// Always 456.
    pub total_bits: u32,
}

fn encode_with(code: Gsm0503Code, uncoded: &[u8], coded: &mut [u8]) {
    let len = conv::encode(code.code(), uncoded, coded).expect("the sizes are fixed");
    debug_assert_eq!(len, coded.len());
}

/// The 152 bits TCH/F4.8 codes: four zero bits after every 15 data bits.
fn f48_spread(bits: &[u8]) -> [u8; F48_UNCODED_BITS] {
    let mut uncoded = [0; F48_UNCODED_BITS];
    for (group, chunk) in bits.chunks(F48_GROUP_BITS).enumerate() {
        uncoded[F48_GROUP_SPACING * group..][..F48_GROUP_BITS].copy_from_slice(chunk);
    }
    uncoded
}

fn coded_block(frame: &CsdFrame) -> [u8; TCH_FR_CODED_BITS] {
    let mut coded = [0; TCH_FR_CODED_BITS];
    let bits = frame.bits();
    match frame.rate {
        CsdRate::TchF144 => encode_with(Gsm0503Code::TchF144, bits, &mut coded),
        CsdRate::TchF96 | CsdRate::TchH48 => encode_with(Gsm0503Code::TchF96, bits, &mut coded),
        // The code takes 148 bits and adds four zero bits, which are the spread
        // block's own last four.
        CsdRate::TchF48 => encode_with(Gsm0503Code::TchF48, &f48_spread(bits), &mut coded),
        // Each half ends in four zero tail bits, which return the encoder to its start,
        // so coding the halves apart is coding TS 45.003's 152-bit block.
        CsdRate::TchH24 => {
            let (first, second) = coded.split_at_mut(H24_HALF_CODED_BITS);
            encode_with(Gsm0503Code::TchH24, &bits[..TCH_F24_DATA_BITS], first);
            encode_with(Gsm0503Code::TchH24, &bits[TCH_F24_DATA_BITS..], second);
        }
    }
    coded
}

/// Where coded bit `k` goes in the 22 bursts of a block, and its stealing flag: `hu` for
/// the even data bits, `hl` for the odd ones.
const fn csd_position(k: usize) -> (usize, usize) {
    let (burst, index) = tch_f96_position(k);
    let start = burst * TCH_BURST_BITS;
    let position = start + if index < 57 { index } else { index + 2 };
    let flag = start + if index % 2 == 0 { 58 } else { 57 };
    (position, flag)
}

/// Encodes a block into the 22 bursts from its first, as TS 45.003 clauses 3.3 to 3.5,
/// 3.7 and 3.8 specify.
///
/// A block's 456 coded bits are spread over 22 bursts, and a new block starts every
/// fourth burst, so each burst holds bits of six blocks. This writes only this block's
/// positions; keep the bursts from block to block and pass the window that starts at
/// this block's first burst. Where a FACCH stole a half burst, marked by its stealing
/// flag (`hu` for the even data bits, `hl` for the odd ones), this block's bits there
/// aren't written, so encode a FACCH before or after the data blocks it overlaps. The
/// stealing flags themselves are never written: clear them for the data blocks.
///
/// ```
/// use osmocore_rs::coding::gsm0503::{
///     CsdFrame, CsdRate, TCH_CSD_BURSTS_BITS, tch_csd_decode, tch_csd_encode,
/// };
/// let bits: Vec<u8> = (0..240).map(|i| (i % 3 == 0) as u8).collect();
/// let frame = CsdFrame::new(CsdRate::TchF96, &bits).unwrap();
/// let mut bursts = [0u8; TCH_CSD_BURSTS_BITS];
/// tch_csd_encode(&mut bursts, &frame);
/// let soft = bursts.map(|bit| if bit == 0 { 127i8 } else { -127 });
/// let decoded = tch_csd_decode(&soft, CsdRate::TchF96);
/// assert_eq!((decoded.frame, decoded.bit_errors), (frame, 0));
/// ```
pub fn tch_csd_encode(bursts: &mut [u8; TCH_CSD_BURSTS_BITS], frame: &CsdFrame) {
    for (k, bit) in coded_block(frame).into_iter().enumerate() {
        let (position, flag) = csd_position(k);
        if bursts[flag] == 0 {
            bursts[position] = bit;
        }
    }
}

/// Decodes the block whose first burst starts `bursts`. The stealing flags aren't read:
/// bits a FACCH stole decode as data, and count as errors where they differ.
pub fn tch_csd_decode(bursts: &[i8; TCH_CSD_BURSTS_BITS], rate: CsdRate) -> CsdDecoded {
    let coded: [i8; TCH_FR_CODED_BITS] = std::array::from_fn(|k| bursts[csd_position(k).0]);
    let mut bits = [0u8; MAX_DATA_BITS];
    let bit_errors = match rate {
        CsdRate::TchF144 => {
            decode_counting_errors(Gsm0503Code::TchF144.code(), &coded, &mut bits[..290])
        }
        CsdRate::TchF96 | CsdRate::TchH48 => {
            decode_counting_errors(Gsm0503Code::TchF96.code(), &coded, &mut bits[..240])
        }
        CsdRate::TchF48 => {
            let mut uncoded = [0u8; F48_UNCODED_BITS];
            let errors = decode_counting_errors(Gsm0503Code::TchF48.code(), &coded, &mut uncoded);
            for (group, chunk) in bits[..120].chunks_mut(F48_GROUP_BITS).enumerate() {
                chunk.copy_from_slice(&uncoded[F48_GROUP_SPACING * group..][..F48_GROUP_BITS]);
            }
            errors
        }
        CsdRate::TchH24 => {
            let (first, second) = bits[..2 * TCH_F24_DATA_BITS].split_at_mut(TCH_F24_DATA_BITS);
            let code = Gsm0503Code::TchH24.code();
            decode_counting_errors(code, &coded[..H24_HALF_CODED_BITS], first)
                + decode_counting_errors(code, &coded[H24_HALF_CODED_BITS..], second)
        }
    };
    CsdDecoded {
        frame: CsdFrame { rate, bits },
        bit_errors,
        total_bits: TCH_FR_CODED_BITS as u32,
    }
}

/// Encodes 72 data bits, unpacked one to a byte, into a TCH/F2.4 block (TS 45.003 clause
/// 3.6). The block is interleaved and mapped like TCH/FS: the even data bits of its first
/// four bursts and the odd ones of its last four, with those bursts' stealing flags
/// cleared. Other positions are left alone. Fails, writing nothing, if a byte isn't 0
/// or 1.
pub fn tch_f24_encode(
    bursts: &mut [u8; TCH_FR_BURSTS_BITS],
    data: &[u8; TCH_F24_DATA_BITS],
) -> Result<(), CsdDataError> {
    check_bits(data, TCH_F24_DATA_BITS)?;
    let mut coded = [0; TCH_FR_CODED_BITS];
    encode_with(Gsm0503Code::TchF24, data, &mut coded);
    map_block(bursts, &coded, 0);
    Ok(())
}

/// Decodes a TCH/F2.4 block from its eight bursts. The stealing flags aren't read.
pub fn tch_f24_decode(bursts: &[i8; TCH_FR_BURSTS_BITS]) -> TchF24Decoded {
    let mut data = [0; TCH_F24_DATA_BITS];
    let bit_errors =
        decode_counting_errors(Gsm0503Code::TchF24.code(), &unmap_block(bursts), &mut data);
    TchF24Decoded {
        data,
        bit_errors,
        total_bits: TCH_FR_CODED_BITS as u32,
    }
}

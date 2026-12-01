// SPDX-License-Identifier: GPL-3.0-or-later

//! RACH (access burst) encoding and decoding, with 8 or 11 information bits.

use super::codes::Gsm0503Code;
use super::coding::decode_counting_errors;
use super::parity::RACH_CRC6;
use crate::base::conv;

/// Coded bits in an access burst, for both formats.
pub const RACH_BURST_BITS: usize = 36;

const PARITY_BITS: usize = RACH_CRC6.bits as usize;
const MAX_UNCODED_BITS: usize = 11 + PARITY_BITS;

/// A base station identity code: the 3-bit PLMN colour code followed by the 3-bit BS
/// colour code, so 0 to 63.
///
/// ```
/// use osmocore_rs::coding::gsm0503::Bsic;
/// assert_eq!(Bsic::new(0x3f).map(Bsic::get), Some(0x3f));
/// assert_eq!(Bsic::new(64), None);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Bsic(u8);

impl Bsic {
    /// The largest BSIC.
    pub const MAX: u8 = 63;

    /// Returns the BSIC, or `None` above [`Bsic::MAX`].
    pub const fn new(value: u8) -> Option<Self> {
        if value <= Self::MAX {
            Some(Self(value))
        } else {
            None
        }
    }

    /// Returns the BSIC's value.
    pub const fn get(self) -> u8 {
        self.0
    }
}

/// How many information bits an access burst carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RachFormat {
    /// The 8-bit RACH and packet access burst (3GPP TS 45.003, 4.6.1 and 5.3.1).
    Bits8,
    /// The 11-bit extended packet access burst (3GPP TS 45.003, 5.3.2), punctured to
    /// the same 36 coded bits.
    Bits11,
}

impl RachFormat {
    /// Returns the number of information bits: 8 or 11.
    pub const fn info_bits(self) -> usize {
        match self {
            RachFormat::Bits8 => 8,
            RachFormat::Bits11 => 11,
        }
    }

    /// Returns the largest RA this format carries: 255 or 2047.
    pub const fn max_ra(self) -> u16 {
        (1 << self.info_bits()) - 1
    }

    fn code(self) -> &'static conv::ConvCode {
        match self {
            RachFormat::Bits8 => Gsm0503Code::Rach.code(),
            RachFormat::Bits11 => Gsm0503Code::RachExt.code(),
        }
    }
}

/// The result of [`rach_decode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RachDecoded {
    /// The RA, or `None` if the parity check failed, including with another BSIC.
    pub ra: Option<u16>,
    /// Coded bits that disagree with the decoder's best path. An unknown soft bit of
    /// 0 counts as an error. Counted even when the parity check fails.
    pub bit_errors: u32,
    /// Coded bits compared to produce `bit_errors`: always [`RACH_BURST_BITS`].
    pub total_bits: u32,
}

/// Places the RA in the information bits d(0) onwards. The 8-bit RA goes least
/// significant bit first. The 11-bit RA sends its upper eight bits the same way, then its
/// lowest three bits, least significant first.
fn ra_to_bits(ra: u16, format: RachFormat, bits: &mut [u8]) {
    let first = match format {
        RachFormat::Bits8 => ra,
        RachFormat::Bits11 => ra >> 3,
    };
    for (index, bit) in bits.iter_mut().enumerate() {
        let value = if index < 8 {
            first >> index
        } else {
            ra >> (index - 8)
        };
        *bit = (value & 1) as u8;
    }
}

fn bits_to_ra(bits: &[u8], format: RachFormat) -> u16 {
    let value = |bits: &[u8]| {
        bits.iter()
            .enumerate()
            .fold(0u16, |ra, (index, bit)| ra | (u16::from(*bit) << index))
    };
    match format {
        RachFormat::Bits8 => value(bits),
        RachFormat::Bits11 => (value(&bits[..8]) << 3) | value(&bits[8..]),
    }
}

/// Adds the BSIC to the parity bits, its most significant bit to the first.
fn add_bsic(parity: &mut [u8], bsic: Bsic) {
    for (index, bit) in parity.iter_mut().enumerate() {
        *bit ^= (bsic.get() >> (PARITY_BITS - 1 - index)) & 1;
    }
}

/// Encodes an RA into an access burst for the cell with `bsic`, or returns `None` if
/// the RA is above [`RachFormat::max_ra`].
///
/// ```
/// use osmocore_rs::coding::gsm0503::{Bsic, RachFormat, rach_decode, rach_encode};
/// let bsic = Bsic::new(0x1a).unwrap();
/// let burst = rach_encode(0x5a5, RachFormat::Bits11, bsic).unwrap();
/// let soft = burst.map(|bit| if bit == 0 { 127 } else { -127 });
/// assert_eq!(rach_decode(&soft, RachFormat::Bits11, bsic).ra, Some(0x5a5));
/// // Another cell's BSIC fails the parity check.
/// let other = Bsic::new(0x1b).unwrap();
/// assert_eq!(rach_decode(&soft, RachFormat::Bits11, other).ra, None);
/// assert_eq!(rach_encode(0x100, RachFormat::Bits8, bsic), None);
/// ```
pub fn rach_encode(ra: u16, format: RachFormat, bsic: Bsic) -> Option<[u8; RACH_BURST_BITS]> {
    if ra > format.max_ra() {
        return None;
    }
    let mut buffer = [0u8; MAX_UNCODED_BITS];
    let uncoded = &mut buffer[..format.info_bits() + PARITY_BITS];
    let (data, parity) = uncoded.split_at_mut(format.info_bits());
    ra_to_bits(ra, format, data);
    RACH_CRC6
        .set_bits(data, parity)
        .expect("the sizes are fixed");
    add_bsic(parity, bsic);

    let mut burst = [0u8; RACH_BURST_BITS];
    let len = conv::encode(format.code(), uncoded, &mut burst).expect("the sizes are fixed");
    debug_assert_eq!(len, RACH_BURST_BITS);
    Some(burst)
}

/// Decodes an access burst of soft bits for the cell with `bsic`.
pub fn rach_decode(burst: &[i8; RACH_BURST_BITS], format: RachFormat, bsic: Bsic) -> RachDecoded {
    let mut buffer = [0u8; MAX_UNCODED_BITS];
    let uncoded = &mut buffer[..format.info_bits() + PARITY_BITS];
    let bit_errors = decode_counting_errors(format.code(), burst, uncoded);

    let (data, parity) = uncoded.split_at_mut(format.info_bits());
    add_bsic(parity, bsic);
    let parity_ok = RACH_CRC6
        .check_bits(data, parity)
        .expect("the sizes are fixed");
    RachDecoded {
        ra: parity_ok.then(|| bits_to_ra(data, format)),
        bit_errors,
        total_bits: RACH_BURST_BITS as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bsic_and_format_limits() {
        assert_eq!(Bsic::new(0).map(Bsic::get), Some(0));
        assert_eq!(Bsic::new(Bsic::MAX).map(Bsic::get), Some(63));
        assert_eq!(Bsic::new(64), None);
        assert_eq!(RachFormat::Bits8.max_ra(), 255);
        assert_eq!(RachFormat::Bits11.max_ra(), 2047);
        let bsic = Bsic::new(0).unwrap();
        assert!(rach_encode(255, RachFormat::Bits8, bsic).is_some());
        assert_eq!(rach_encode(256, RachFormat::Bits8, bsic), None);
        assert!(rach_encode(2047, RachFormat::Bits11, bsic).is_some());
        assert_eq!(rach_encode(2048, RachFormat::Bits11, bsic), None);
    }

    #[test]
    fn ra_bits_round_trip() {
        for format in [RachFormat::Bits8, RachFormat::Bits11] {
            for ra in 0..=format.max_ra() {
                let mut bits = [0u8; 11];
                let bits = &mut bits[..format.info_bits()];
                ra_to_bits(ra, format, bits);
                assert_eq!(bits_to_ra(bits, format), ra);
            }
        }
    }

    #[test]
    fn soft_bit_minus_128_does_not_panic() {
        let bsic = Bsic::new(0x3f).unwrap();
        for format in [RachFormat::Bits8, RachFormat::Bits11] {
            let decoded = rach_decode(&[-128; RACH_BURST_BITS], format, bsic);
            assert_eq!(decoded.total_bits, 36);
        }
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later

//! SCH (synchronisation burst) encoding and decoding.

use super::codes::Gsm0503Code;
use super::parity::SCH_CRC10;
use crate::base::bits::{pack_into_offset, unpack_into_offset};
use crate::base::conv;

/// Coded bits in a synchronisation burst.
pub const SCH_BURST_BITS: usize = 78;
/// Information bits in a synchronisation burst.
pub const SCH_INFO_BITS: usize = 25;
/// Bytes that hold the [`SCH_INFO_BITS`]. Only bit 0 of the last byte is information.
pub const SCH_INFO_BYTES: usize = 4;

const PARITY_BITS: usize = SCH_CRC10.bits as usize;
const UNCODED_BITS: usize = SCH_INFO_BITS + PARITY_BITS;

/// Encodes the SCH information into a synchronisation burst (3GPP TS 45.003, 4.7).
///
/// Information bit d(k) is bit `k % 8` of byte `k / 8`, counted from the least
/// significant bit, so d(24) is bit 0 of the last byte. That byte's other seven bits are
/// ignored.
///
/// ```
/// use osmocore_rs::coding::gsm0503::{sch_decode, sch_encode};
/// let info = [0xa3, 0xaf, 0x5f, 0x01];
/// let burst = sch_encode(&info);
/// let soft = burst.map(|bit| if bit == 0 { 127 } else { -127 });
/// assert_eq!(sch_decode(&soft), Some(info));
/// // The seven bits after the information don't change the burst.
/// assert_eq!(sch_encode(&[0xa3, 0xaf, 0x5f, 0xff]), burst);
/// ```
pub fn sch_encode(info: &[u8; SCH_INFO_BYTES]) -> [u8; SCH_BURST_BITS] {
    let mut uncoded = [0u8; UNCODED_BITS];
    let (data, parity) = uncoded.split_at_mut(SCH_INFO_BITS);
    unpack_into_offset(data, 0, info, 0, SCH_INFO_BITS, true).expect("the sizes are fixed");
    SCH_CRC10
        .set_bits(data, parity)
        .expect("the sizes are fixed");

    let mut burst = [0u8; SCH_BURST_BITS];
    conv::encode(Gsm0503Code::Sch.code(), &uncoded, &mut burst).expect("the sizes are fixed");
    burst
}

/// Decodes a synchronisation burst of soft bits, or returns `None` if the parity check
/// fails. The seven bits after the information are 0.
pub fn sch_decode(burst: &[i8; SCH_BURST_BITS]) -> Option<[u8; SCH_INFO_BYTES]> {
    let mut uncoded = [0u8; UNCODED_BITS];
    conv::decode(Gsm0503Code::Sch.code(), burst, &mut uncoded).expect("the sizes are fixed");
    let (data, parity) = uncoded.split_at(SCH_INFO_BITS);
    let parity_ok = SCH_CRC10
        .check_bits(data, parity)
        .expect("the sizes are fixed");
    parity_ok.then(|| {
        let mut info = [0u8; SCH_INFO_BYTES];
        pack_into_offset(&mut info, 0, data, 0, SCH_INFO_BITS, true).expect("the sizes are fixed");
        info
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_bit_minus_128_does_not_panic() {
        let _ = sch_decode(&[-128; SCH_BURST_BITS]);
    }
}

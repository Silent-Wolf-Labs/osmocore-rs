// SPDX-License-Identifier: GPL-3.0-or-later

use super::tables::USF_36;
use super::*;

fn sent(puncturing: &[bool]) -> usize {
    puncturing.iter().filter(|punctured| !**punctured).count()
}

#[test]
fn puncturing_leaves_the_specified_lengths() {
    assert_eq!(sent(&puncture::MCS1_DL_HDR), 68);
    assert_eq!(sent(&puncture::MCS1_UL_HDR), 80);
    assert_eq!(sent(&puncture::MCS7_DL_HDR), 124);
    assert_eq!(sent(&puncture::MCS7_UL_HDR), 160);
    for mcs in Mcs::ALL {
        let schemes: &[Puncturing] = match mcs {
            Mcs::Mcs1 | Mcs::Mcs2 | Mcs::Mcs5 | Mcs::Mcs6 => &[Puncturing::P1, Puncturing::P2],
            _ => &[Puncturing::P1, Puncturing::P2, Puncturing::P3],
        };
        for scheme in schemes {
            let puncturing = mcs.puncturing(*scheme);
            assert_eq!(puncturing.len(), 3 * (mcs.data_bits() + DATA_PARITY + 6));
            assert_eq!(sent(puncturing), mcs.data_coded_bits(), "{mcs} {scheme:?}");
        }
    }
}

#[test]
fn mcs1_p1_sends_c73_not_c71() {
    // 3GPP TS 45.003 5.1.5.1.4: C(71) = C(8 + 21 * 3) is left out, C(73) is the
    // exception sent. C's table has them the other way round (LB-048).
    assert!(puncture::MCS1_P1[71]);
    assert!(!puncture::MCS1_P1[73]);
}

#[test]
fn mcs5_interleaving_is_a_permutation() {
    let mut seen = [false; PSK_DATA_BITS];
    for position in MCS5_INTERLEAVING {
        assert!(!seen[usize::from(position)]);
        seen[usize::from(position)] = true;
    }
}

#[test]
fn psk_bursts_carry_every_part_once() {
    for (header, downlink) in [
        (HeaderType::Type1, true),
        (HeaderType::Type1, false),
        (HeaderType::Type2, true),
        (HeaderType::Type2, false),
    ] {
        let (mut data, mut header_bits, mut usf, mut q) = (0, 0, 0, 0);
        for b in 0..4 {
            for j in 0..PSK_BURST_BITS {
                match psk_part(header, downlink, b, j) {
                    PskPart::Data(_) => data += 1,
                    PskPart::Header(_) => header_bits += 1,
                    PskPart::Usf(_) => usf += 1,
                    PskPart::Q(_) => q += 1,
                }
            }
        }
        let expected_header = match (header, downlink) {
            (HeaderType::Type2, true) => 100,
            (HeaderType::Type2, false) => 136,
            (_, true) => 124,
            (_, false) => 160,
        };
        let expected_data = if header == HeaderType::Type2 {
            1248
        } else {
            1224
        };
        assert_eq!(data, expected_data);
        assert_eq!(header_bits, expected_header);
        assert_eq!(usf, if downlink { 36 } else { 0 });
        assert_eq!(q, 8);
    }
}

#[test]
fn usf_rows_follow_the_first_bit_sent() {
    // USF 1 sends d(0) = 1: the specification's row 100.
    assert_eq!(usf_36(1), &USF_36[0b100]);
    assert_eq!(usf_36(4), &USF_36[0b001]);
    assert_eq!(usf_36(6), &USF_36[0b011]);
    assert_eq!(usf_36(7), &USF_36[0b111]);
}

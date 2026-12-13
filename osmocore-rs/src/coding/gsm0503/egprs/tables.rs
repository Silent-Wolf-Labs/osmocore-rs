// SPDX-License-Identifier: GPL-3.0-or-later

//! The 8PSK tables of 3GPP TS 45.003 5.1.9: the MCS-5 and MCS-6 data interleaver, the
//! USF code words, the MCS-7 to MCS-9 stealing bits and the burst bit swaps.

use super::PSK_DATA_BITS;

/// The MCS-5 and MCS-6 data interleaver of 3GPP TS 45.003 5.1.9.1.5, which gives no
/// closed form: a 1392-bit block interleaver, with the positions that fall on the
/// header removed and the rest renumbered. Entry `k` is where coded bit `k` goes.
pub(super) const MCS5_INTERLEAVING: [u16; PSK_DATA_BITS] = {
    let mut table = [0u16; PSK_DATA_BITS];
    let (mut k, mut kept) = (0, 0);
    while k < 1392 {
        let burst = k % 4;
        let d = k % 464;
        let offset = 2 * (25 * d % 58) + d % 8 / 4;
        // 2(-1)^B div(d, 232): when it's -2, the offset is at least 2, or this wouldn't
        // compile.
        let shift = 2 * (d / 232);
        let position = if burst % 2 == 0 {
            3 * (offset + shift)
        } else {
            3 * (offset - shift)
        } + k % 3;
        if position < 156 || position > 191 {
            let renumbered = if position < 156 {
                position
            } else {
                position - 36
            };
            table[kept] = (312 * burst + renumbered) as u16;
            kept += 1;
        }
        k += 1;
    }
    assert!(kept == PSK_DATA_BITS);
    table
};

/// The USF code words of MCS-5 to MCS-9, 3GPP TS 45.003 5.1.9.1.2.1, by the
/// specification's row: d(0), d(1), d(2) read as a binary number, d(0) the most
/// significant. Bursts 0 to 3 take nine bits each.
pub(super) const USF_36: [[u8; 36]; 8] = [
    usf_row(b"000000000 000000000 000000000 000000000"),
    usf_row(b"111110000 111100000 111111000 111110001"),
    usf_row(b"111001110 111011100 110000110 110001100"),
    usf_row(b"100111100 110000011 101110111 001001111"),
    usf_row(b"000110011 001011010 100001101 111111110"),
    usf_row(b"110101011 000110101 011101011 100101011"),
    usf_row(b"001001101 101111111 011010001 001110100"),
    usf_row(b"011010111 010101111 000111110 010010011"),
];

const fn usf_row(text: &[u8; 39]) -> [u8; 36] {
    let mut row = [0u8; 36];
    let (mut index, mut bit) = (0, 0);
    while index < text.len() {
        if text[index] != b' ' {
            row[bit] = text[index] - b'0';
            bit += 1;
        }
        index += 1;
    }
    row
}

/// The 36-bit code word of a USF. d(0), the first bit sent, is the USF's least
/// significant bit (3GPP TS 44.060 10.0b.3.2), so it selects the table's top row bit.
pub(super) fn usf_36(usf: u8) -> &'static [u8; 36] {
    let row = (usf & 1) << 2 | (usf & 2) | (usf >> 2 & 1);
    &USF_36[usize::from(row)]
}

/// The stealing bits `q(0)` to `q(7)` of MCS-7 to MCS-9 bursts; MCS-5 and MCS-6 send 0.
pub(super) const Q_TYPE1: [u8; 8] = [1, 1, 1, 0, 0, 1, 1, 1];

/// The burst bits 3GPP TS 45.003 5.1.9.1.6 b) swaps in every 8PSK burst.
const SWAPS: [(usize, usize); 14] = [
    (142, 155),
    (144, 158),
    (145, 161),
    (147, 164),
    (148, 167),
    (150, 170),
    (151, 173),
    (176, 195),
    (179, 196),
    (182, 198),
    (185, 199),
    (188, 201),
    (191, 202),
    (194, 204),
];

pub(super) fn swap<T>(burst: &mut [T]) {
    for (a, b) in SWAPS {
        burst.swap(a, b);
    }
}

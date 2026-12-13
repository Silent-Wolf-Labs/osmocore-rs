// SPDX-License-Identifier: GPL-3.0-or-later

//! The puncturing of 3GPP TS 45.003 5.1.5 to 5.1.13, built from the rules the
//! specification gives: true where a coded bit isn't sent.

/// Marks `offset + period * j` for each offset and `j` below `count`, then flips
/// each of `flipped`: the specification lists bits by a pattern with exceptions.
const fn listed<const N: usize>(
    period: usize,
    offsets: &[usize],
    count: usize,
    flipped: &[usize],
) -> [bool; N] {
    let mut listed = [false; N];
    let mut j = 0;
    while j < count {
        let mut offset = 0;
        while offset < offsets.len() {
            listed[period * j + offsets[offset]] = true;
            offset += 1;
        }
        j += 1;
    }
    let mut index = 0;
    while index < flipped.len() {
        listed[flipped[index]] = !listed[flipped[index]];
        index += 1;
    }
    listed
}

/// The bits not listed: for rules that list the bits sent.
const fn sent<const N: usize>(listed: [bool; N]) -> [bool; N] {
    let mut punctured = [false; N];
    let mut index = 0;
    while index < N {
        punctured[index] = !listed[index];
        index += 1;
    }
    punctured
}

// 5.1.5.1.3 and 5.1.5.2.2.
pub(super) static MCS1_DL_HDR: [bool; 108] = listed(3, &[2], 36, &[34, 58, 82, 106]);
pub(super) static MCS1_UL_HDR: [bool; 117] = listed(
    12,
    &[5, 8, 11],
    9,
    &[26, 38, 50, 62, 74, 86, 98, 110, 113, 116],
);
// 5.1.11.1.3 and 5.1.11.2.2.
pub(super) static MCS7_DL_HDR: [bool; 135] =
    listed(1, &[], 0, &[14, 23, 33, 50, 59, 69, 86, 95, 105, 122, 131]);
pub(super) static MCS7_UL_HDR: [bool; 162] = listed(1, &[], 0, &[35, 131]);

// 5.1.5.1.4.
pub(super) static MCS1_P1: [bool; 588] = listed(
    21,
    &[2, 5, 8, 10, 11, 14, 17, 20],
    28,
    &[73, 136, 199, 262, 325, 388, 451, 514],
);
pub(super) static MCS1_P2: [bool; 588] = listed(
    21,
    &[1, 4, 7, 9, 13, 15, 16, 19],
    28,
    &[78, 141, 204, 267, 330, 393, 456, 519],
);
// 5.1.6.1.4.
pub(super) static MCS2_P1: [bool; 732] =
    sent(listed(6, &[0, 1, 5], 122, &[57, 171, 285, 399, 513, 627]));
pub(super) static MCS2_P2: [bool; 732] =
    sent(listed(6, &[2, 3, 4], 122, &[108, 222, 336, 450, 564, 678]));
// 5.1.7.1.4.
pub(super) static MCS3_P1: [bool; 948] = sent(listed(
    18,
    &[0, 1, 3, 6, 10, 14, 17],
    52,
    &[241, 475, 709, 936, 937, 939, 942, 946],
));
pub(super) static MCS3_P2: [bool; 948] = sent(listed(
    18,
    &[2, 5, 6, 7, 9, 12, 16],
    52,
    &[121, 355, 589, 938, 941, 942, 943, 945],
));
pub(super) static MCS3_P3: [bool; 948] = sent(listed(
    18,
    &[0, 4, 8, 11, 12, 13, 15],
    52,
    &[181, 289, 523, 811, 936, 940, 944, 947],
));
// 5.1.8.1.4.
pub(super) static MCS4_P1: [bool; 1116] = sent(listed(3, &[0], 372, &[]));
pub(super) static MCS4_P2: [bool; 1116] = sent(listed(3, &[1], 372, &[]));
pub(super) static MCS4_P3: [bool; 1116] = sent(listed(3, &[2], 372, &[]));
// 5.1.9.1.4: the six bits from 1388 and 1387 are left out too.
pub(super) static MCS5_P1: [bool; 1404] = listed(
    9,
    &[2],
    154,
    &[1388, 1391, 1394, 1397, 1400, 1403, 47, 371, 695, 1019],
);
pub(super) static MCS5_P2: [bool; 1404] = listed(
    9,
    &[1],
    154,
    &[1387, 1390, 1393, 1396, 1399, 1402, 136, 460, 784, 1108],
);
// 5.1.10.1.4.
pub(super) static MCS6_P1: [bool; 1836] = listed(
    3,
    &[2],
    612,
    &[
        32, 98, 164, 230, 296, 428, 494, 560, 626, 692, 824, 890, 956, 1022, 1088, 1220, 1286,
        1352, 1418, 1484, 1616, 1682, 1748, 1814,
    ],
);
pub(super) static MCS6_P2: [bool; 1836] = listed(
    3,
    &[1],
    612,
    &[
        16, 82, 148, 214, 280, 412, 478, 544, 610, 676, 808, 874, 940, 1006, 1072, 1204, 1270,
        1336, 1402, 1468, 1600, 1666, 1732, 1798,
    ],
);
// 5.1.11.1.4.
pub(super) static MCS7_P1: [bool; 1404] = sent(listed(
    18,
    &[0, 1, 4, 8, 11, 12, 13, 15],
    78,
    &[1, 19, 37, 235, 415, 595, 775, 955, 1135, 1351, 1369, 1387],
));
pub(super) static MCS7_P2: [bool; 1404] = sent(listed(
    18,
    &[2, 3, 5, 6, 10, 14, 16, 17],
    78,
    &[16, 34, 52, 196, 376, 556, 736, 916, 1096, 1366, 1384, 1402],
));
pub(super) static MCS7_P3: [bool; 1404] = sent(listed(
    18,
    &[2, 5, 6, 7, 9, 12, 13, 16],
    78,
    &[13, 31, 49, 301, 481, 661, 841, 1021, 1201, 1363, 1381, 1399],
));
// 5.1.12.1.4.
pub(super) static MCS8_P1: [bool; 1692] = sent(listed(
    36,
    &[0, 2, 5, 6, 10, 13, 16, 20, 23, 24, 27, 31, 35],
    47,
    &[845],
));
pub(super) static MCS8_P2: [bool; 1692] = sent(listed(
    36,
    &[1, 4, 8, 11, 12, 15, 17, 19, 22, 25, 28, 30, 33],
    47,
    &[582],
));
pub(super) static MCS8_P3: [bool; 1692] = sent(listed(
    36,
    &[2, 3, 7, 9, 14, 17, 18, 21, 26, 27, 29, 32, 34],
    47,
    &[1156],
));
// 5.1.13.1.4.
pub(super) static MCS9_P1: [bool; 1836] = sent(listed(3, &[0], 612, &[]));
pub(super) static MCS9_P2: [bool; 1836] = sent(listed(3, &[1], 612, &[]));
pub(super) static MCS9_P3: [bool; 1836] = sent(listed(3, &[2], 612, &[]));

// SPDX-License-Identifier: GPL-3.0-or-later

//! GSM 06.20 half rate (HR) frames.

/// Bytes in an HR frame in the canonical format of ETSI TS 101 318: the 112 bits,
/// without a header.
pub const GSM_HR_BYTES: usize = 14;

/// Where each bit of an unvoiced HR frame (mode 0) goes between the codec's order and
/// channel coding: entry `i` is the position in the frame of the bit that GSM 05.03
/// Table 3a orders `i`th. Entries 93 and 94 are the two mode bits, 35 and 34.
pub const GSM620_UNVOICED_BITORDER: [u16; 112] = [
    3, 25, 52, 71, 90, 109, 15, 19, 20, 21, 22, 23, 26, 27, 28, 29, 30, 31, 61, 62, 63, 64, 65, 66,
    67, 68, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 32, 4, 33, 60, 59, 58, 57, 56, 55, 49, 48,
    47, 46, 45, 44, 43, 42, 41, 40, 39, 38, 37, 36, 111, 92, 73, 54, 24, 110, 91, 72, 53, 14, 13,
    12, 11, 10, 108, 89, 70, 51, 16, 17, 18, 107, 88, 69, 50, 9, 8, 7, 6, 2, 5, 1, 0, 35, 34, 106,
    105, 104, 103, 102, 101, 100, 99, 98, 97, 96, 95, 94, 93, 87, 86, 85,
];

/// As [`GSM620_UNVOICED_BITORDER`], for voiced HR frames (modes 1 to 3).
pub const GSM620_VOICED_BITORDER: [u16; 112] = [
    13, 14, 18, 19, 20, 53, 71, 89, 107, 54, 72, 90, 108, 55, 73, 91, 109, 44, 45, 46, 47, 48, 49,
    50, 51, 52, 62, 63, 64, 65, 68, 69, 70, 80, 66, 67, 56, 74, 92, 110, 57, 75, 93, 111, 33, 24,
    32, 97, 31, 23, 96, 79, 61, 43, 95, 78, 60, 42, 30, 29, 28, 22, 27, 26, 21, 4, 25, 15, 94, 77,
    59, 41, 3, 76, 58, 40, 39, 17, 16, 12, 11, 10, 9, 2, 38, 37, 36, 8, 7, 6, 5, 1, 0, 35, 34, 106,
    105, 104, 103, 102, 101, 100, 99, 98, 88, 87, 86, 85, 84, 83, 82, 81,
];

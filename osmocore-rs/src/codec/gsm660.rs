// SPDX-License-Identifier: GPL-3.0-or-later

//! GSM 06.60 enhanced full rate (EFR) frames: the bit order, the decoder homing frame and
//! SID frame handling of GSM 06.62 and 06.81.

use super::sid::{SidClass, deviations, set_bit};

/// Bytes in an EFR frame in RTP format: a 4-bit `0xc` signature, then the 244 bits.
pub const GSM_EFR_BYTES: usize = 31;

/// Where each EFR bit goes between serial order and channel coding: entry `i` is the
/// position, among the 260 bits after GSM 05.03's CRC and repetition, of the bit that
/// channel coding orders `i`th, with the most important bits first.
pub const GSM660_BITORDER: [u16; 260] = [
    38, 39, 40, 41, 42, 43, 145, 146, 147, 148, 149, 150, 93, 94, 200, 201, 47, 88, 99, 140, 44,
    151, 95, 202, 1, 2, 7, 9, 17, 18, 23, 45, 46, 152, 153, 96, 203, 3, 4, 10, 11, 15, 8, 5, 6, 12,
    16, 19, 97, 204, 0, 13, 14, 20, 24, 25, 27, 154, 206, 195, 247, 89, 141, 196, 248, 252, 253,
    254, 255, 256, 257, 258, 259, 48, 100, 155, 207, 21, 22, 26, 28, 51, 55, 59, 63, 67, 103, 107,
    111, 115, 119, 158, 162, 166, 170, 174, 210, 214, 218, 222, 226, 90, 142, 197, 249, 49, 101,
    156, 208, 29, 30, 31, 32, 33, 34, 35, 98, 205, 52, 56, 60, 64, 68, 104, 108, 112, 116, 120,
    159, 163, 167, 171, 175, 211, 215, 219, 223, 227, 53, 57, 61, 65, 105, 109, 113, 117, 160, 164,
    168, 172, 212, 220, 224, 91, 143, 198, 250, 50, 102, 157, 209, 92, 144, 199, 251, 54, 58, 62,
    66, 106, 110, 114, 118, 161, 165, 169, 173, 213, 221, 225, 36, 37, 69, 71, 72, 121, 123, 124,
    176, 178, 179, 228, 230, 231, 216, 217, 70, 122, 177, 229, 73, 76, 79, 82, 85, 125, 128, 131,
    134, 137, 180, 183, 186, 189, 192, 232, 235, 238, 241, 244, 74, 77, 80, 83, 86, 126, 129, 132,
    135, 138, 181, 184, 187, 190, 193, 233, 236, 239, 242, 245, 75, 78, 81, 84, 87, 127, 130, 133,
    136, 139, 182, 185, 188, 191, 194, 234, 237, 240, 243, 246,
];

/// The decoder homing frame of GSM 06.60 (3GPP TS 46.053 `d_homing.c`) in RTP format. A
/// decoder that receives it resets to its initial state.
pub const GSM660_HOMING_FRAME: [u8; GSM_EFR_BYTES] = [
    0xc0, 0x85, 0xeb, 0x49, 0x0f, 0xaa, 0xd6, 0x03, 0xe3, 0xa1, 0x86, 0x07, 0xb0, 0xc4, 0x2c, 0x08,
    0x04, 0x80, 0x55, 0x80, 0x00, 0x00, 0x00, 0x00, 0x03, 0x6b, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Each parameter's width in serial order (GSM 06.60 table 6): five LSF indices, then for
/// each subframe the LTP lag, LTP gain, ten pulse indices and fixed codebook gain.
const PARAM_BITS: [usize; 57] = {
    let mut bits = [0; 57];
    let lsf = [7, 8, 9, 8, 6];
    let mut i = 0;
    while i < 5 {
        bits[i] = lsf[i];
        i += 1;
    }
    let mut subframe = 0;
    while subframe < 4 {
        let start = 5 + 13 * subframe;
        bits[start] = if subframe % 2 == 0 { 9 } else { 6 };
        bits[start + 1] = 4;
        let mut pulse = 0;
        while pulse < 10 {
            bits[start + 2 + pulse] = if pulse < 5 { 4 } else { 3 };
            pulse += 1;
        }
        bits[start + 12] = 5;
        subframe += 1;
    }
    bits
};

/// The SID field in RTP format (GSM 06.62 table 1): per subframe, the low bits of the LTP
/// lag and gain and of the first five pulse indices. The SID code word sets all 95 to 1.
const SID_FIELD: [u16; 95] = {
    // Per subframe: low bits of the lag, of the gain, then from which bit and how many of
    // pulses 1 to 5.
    const LAG: [usize; 4] = [2, 3, 2, 4];
    const GAIN: [usize; 4] = [3, 3, 4, 4];
    const PULSES: [[(usize, usize); 5]; 4] = [
        [(0, 4), (0, 4), (0, 4), (0, 4), (2, 2)],
        [(0, 4), (0, 4), (0, 4), (0, 4), (2, 2)],
        [(0, 4), (0, 4), (0, 4), (0, 4), (2, 2)],
        [(0, 4), (2, 2), (0, 4), (0, 4), (2, 2)],
    ];
    // RTP position of bit `k` (0 the least significant) of parameter `param`.
    const fn position(param: usize, k: usize) -> u16 {
        let mut start = 4;
        let mut i = 0;
        while i < param {
            start += PARAM_BITS[i];
            i += 1;
        }
        (start + PARAM_BITS[param] - 1 - k) as u16
    }
    let mut field = [0; 95];
    let mut count = 0;
    let mut subframe = 0;
    while subframe < 4 {
        let start = 5 + 13 * subframe;
        let mut k = 0;
        while k < LAG[subframe] {
            field[count] = position(start, k);
            count += 1;
            k += 1;
        }
        k = 0;
        while k < GAIN[subframe] {
            field[count] = position(start + 1, k);
            count += 1;
            k += 1;
        }
        let mut pulse = 0;
        while pulse < 5 {
            let (from, bits) = PULSES[subframe][pulse];
            k = from;
            while k < from + bits {
                field[count] = position(start + 2 + pulse, k);
                count += 1;
                k += 1;
            }
            pulse += 1;
        }
        subframe += 1;
    }
    assert!(count == 95);
    field
};

/// Whether `frame` is a perfect SID frame in RTP format: the `0xc` signature and all 95
/// bits of the SID field 1 (ETSI TS 101 318 5.3.2).
pub fn efr_check_sid(frame: &[u8; GSM_EFR_BYTES]) -> bool {
    frame[0] >> 4 == 0xc && deviations(frame, &SID_FIELD, true) == 0
}

/// Classifies a received frame as speech, invalid SID or valid SID by the bits of its
/// SID field that are 0 (GSM 06.81 6.1.1). The signature isn't checked.
pub fn efr_sid_classify(frame: &[u8; GSM_EFR_BYTES]) -> SidClass {
    SidClass::from_deviations(deviations(frame, &SID_FIELD, true))
}

/// Restores a SID frame's code word for retransmission: sets the 95 bits of the SID field
/// to 1. Like C, it leaves the 91 bits that GSM 06.62 5.3 sets to 0 in a fresh SID frame
/// alone.
pub fn efr_sid_reset(frame: &mut [u8; GSM_EFR_BYTES]) {
    for &position in &SID_FIELD {
        set_bit(frame, usize::from(position), true);
    }
}

/// Makes a received frame fit to pass on: a speech frame stays as it is, a valid SID frame
/// is restored with [`efr_sid_reset`], and an invalid SID frame returns `false` untouched.
pub fn efr_sid_preen(frame: &mut [u8; GSM_EFR_BYTES]) -> bool {
    match efr_sid_classify(frame) {
        SidClass::Speech => true,
        SidClass::Invalid => false,
        SidClass::Valid => {
            efr_sid_reset(frame);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::sid::bit;

    fn sid_frame() -> [u8; GSM_EFR_BYTES] {
        let mut frame = [0; GSM_EFR_BYTES];
        frame[0] = 0xc0;
        efr_sid_reset(&mut frame);
        frame
    }

    #[test]
    fn parameters_fill_the_frame() {
        assert_eq!(PARAM_BITS.iter().sum::<usize>(), 244);
    }

    #[test]
    fn sid_field_positions_are_distinct_codec_bits() {
        let mut sorted = SID_FIELD;
        sorted.sort_unstable();
        assert!(sorted.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(SID_FIELD.iter().all(|&p| (4..248).contains(&p)));
    }

    #[test]
    fn classify_counts_deviations() {
        let mut frame = sid_frame();
        assert!(efr_check_sid(&frame));
        for (count, &position) in SID_FIELD.iter().enumerate() {
            assert_eq!(efr_sid_classify(&frame), SidClass::from_deviations(count));
            set_bit(&mut frame, usize::from(position), false);
        }
        assert_eq!(efr_sid_classify(&frame), SidClass::Speech);
        assert_eq!(efr_sid_classify(&GSM660_HOMING_FRAME), SidClass::Speech);
    }

    #[test]
    fn reset_sets_only_the_sid_field() {
        let mut frame = [0; GSM_EFR_BYTES];
        efr_sid_reset(&mut frame);
        let ones = (0..GSM_EFR_BYTES * 8).filter(|&p| bit(&frame, p)).count();
        assert_eq!(ones, 95);
        let mut preened = sid_frame();
        set_bit(&mut preened, usize::from(SID_FIELD[50]), false);
        assert!(efr_sid_preen(&mut preened));
        assert_eq!(preened, sid_frame());
    }
}

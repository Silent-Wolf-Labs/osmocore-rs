// SPDX-License-Identifier: GPL-3.0-or-later

//! GSM 06.20 half rate (HR) frames: the bit orders, the silence and decoder homing
//! frames, and SID frame handling of GSM 06.22 and 06.41.

use super::sid::{SidClass, bit, deviations, set_bit};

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

/// An HR frame of comfort silence in TS 101 318 format: R0 0, LPC 0x164, 0x171 and 0xcb,
/// and every other parameter 0. No specification defines an HR silence frame; libosmocore
/// documents this as what the GSM 06.06 reference encoder gives for all-zero input.
pub const GSM620_SILENCE_FRAME: [u8; GSM_HR_BYTES] = [
    0x01, 0x64, 0xb8, 0xe5, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// The decoder homing frame of GSM 06.20 (3GPP TS 46.006 `homing.c`) in TS 101 318 format.
/// A decoder that receives it resets to its initial state.
pub const GSM620_HOMING_FRAME: [u8; GSM_HR_BYTES] = [
    0x03, 0x71, 0xaf, 0x61, 0xc8, 0xf2, 0x80, 0x25, 0x31, 0xc0, 0x00, 0x00, 0x00, 0x00,
];

/// First bit of the SID field (GSM 06.22 table 1): INT_LPC, the two mode bits and every
/// subframe parameter of a voiced frame, 79 bits to the end of the frame. The SID code word
/// sets them all to 1.
const SID_FIELD_START: usize = 33;
/// The two mode bits.
const MODE_BITS: [usize; 2] = [34, 35];
/// Class 1 bits: the first 95 bits channel coding takes. The other 17 are class 2.
const CLASS_1_BITS: usize = 95;

const SID_FIELD: [u16; 79] = {
    let mut field = [0; 79];
    let mut i = 0;
    while i < 79 {
        field[i] = (SID_FIELD_START + i) as u16;
        i += 1;
    }
    field
};

/// Where the SID field's bits land when channel errors flip both mode bits to 0 and the
/// receiver reorders a voiced SID frame as unvoiced.
const SID_FIELD_AS_UNVOICED: [u16; 79] = {
    let mut field = [0; 79];
    let mut channel = 0;
    let mut count = 0;
    while channel < GSM_HR_BYTES * 8 {
        if GSM620_VOICED_BITORDER[channel] as usize >= SID_FIELD_START {
            field[count] = GSM620_UNVOICED_BITORDER[channel];
            count += 1;
        }
        channel += 1;
    }
    assert!(count == 79);
    field
};

/// The class 2 bits of a frame reordered as voiced, or as unvoiced. All are in the SID
/// field, or where the unvoiced order puts it.
const fn class_2(order: &[u16; 112]) -> [u16; 17] {
    let mut bits = [0; 17];
    let mut i = 0;
    while i < 17 {
        bits[i] = order[CLASS_1_BITS + i];
        i += 1;
    }
    bits
}
const CLASS_2_VOICED: [u16; 17] = class_2(&GSM620_VOICED_BITORDER);
const CLASS_2_UNVOICED: [u16; 17] = class_2(&GSM620_UNVOICED_BITORDER);

/// Whether `frame` holds the SID code word: all 79 bits of the SID field 1 (ETSI TS 101
/// 318 5.2.2). GSM 06.41 gives no rule to count damaged SID frames after reordering, so
/// this accepts only perfect ones.
pub fn hr_check_sid(frame: &[u8; GSM_HR_BYTES]) -> bool {
    deviations(frame, &SID_FIELD, true) == 0
}

/// Restores a SID frame's code word for retransmission: sets the 79 bits of the SID field
/// to 1 (GSM 06.22 5.3). An HR SID frame can only be recognised by an indication outside the
/// frame, such as a TRAU frame's or the RFC 5993 ToC.
pub fn hr_sid_reset(frame: &mut [u8; GSM_HR_BYTES]) {
    for position in SID_FIELD_START..GSM_HR_BYTES * 8 {
        set_bit(frame, position, true);
    }
}

/// What [`hr_sid_classify`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HrSidClassification {
    /// The SID flag.
    pub class: SidClass,
    /// Whether the frame should be marked bad: with the BCI flag set, a frame whose SID
    /// field has 16 to 25 bits at 0 is taken as a damaged frame.
    pub bfi_from_bci: bool,
}

/// Classifies a frame straight from the TCH/HS channel decoder as speech, invalid SID or
/// valid SID, with ETSI's recommended rule (GSM 06.06 `reid.c`, `swSidDetection`).
///
/// It counts the SID field's bits at 0, and those among the class 1 bits, where the frame's
/// mode bits say the decoder reordered them. Fewer than 3 class 1 zeros is a valid SID
/// frame, fewer than 11 zeros, or 16 with `bci`, an invalid one. A frame reordered as
/// unvoiced can't be a valid SID frame: its comfort noise parameters are scrambled.
///
/// Only the element that channel-decodes the frame can use this: the class split is lost
/// once the frame leaves it, for instance over RTP.
pub fn hr_sid_classify(frame: &[u8; GSM_HR_BYTES], bci: bool) -> HrSidClassification {
    let voiced = MODE_BITS.iter().any(|&position| bit(frame, position));
    let (field, class_2): (&[u16], &[u16]) = if voiced {
        (&SID_FIELD, &CLASS_2_VOICED)
    } else {
        (&SID_FIELD_AS_UNVOICED, &CLASS_2_UNVOICED)
    };
    let zeros = deviations(frame, field, true);
    let class_1_zeros = zeros - deviations(frame, class_2, true);
    let invalid_below = if bci { 16 } else { 11 };
    let class = if class_1_zeros < 3 {
        if voiced {
            SidClass::Valid
        } else {
            SidClass::Invalid
        }
    } else if zeros < invalid_below {
        SidClass::Invalid
    } else {
        SidClass::Speech
    };
    HrSidClassification {
        class,
        bfi_from_bci: bci && (16..=25).contains(&zeros),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_2_bits_lie_in_the_sid_field() {
        assert!(CLASS_2_VOICED.iter().all(|p| SID_FIELD.contains(p)));
        assert!(
            CLASS_2_UNVOICED
                .iter()
                .all(|p| SID_FIELD_AS_UNVOICED.contains(p))
        );
        let mut sorted = SID_FIELD_AS_UNVOICED;
        sorted.sort_unstable();
        assert!(sorted.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn check_and_reset() {
        let mut frame = GSM620_SILENCE_FRAME;
        assert!(!hr_check_sid(&frame));
        hr_sid_reset(&mut frame);
        assert!(hr_check_sid(&frame));
        assert_eq!(frame[..4], GSM620_SILENCE_FRAME[..4]);
        assert_eq!(frame[4], 0xff);
        let classified = hr_sid_classify(&frame, false);
        assert_eq!(classified.class, SidClass::Valid);
        assert!(!classified.bfi_from_bci);
    }

    #[test]
    fn classify_follows_the_thresholds() {
        let mut sid = [0; GSM_HR_BYTES];
        hr_sid_reset(&mut sid);
        let class_1: Vec<usize> = (SID_FIELD_START..112)
            .filter(|&p| !CLASS_2_VOICED.contains(&(p as u16)) && !MODE_BITS.contains(&p))
            .collect();
        // Zeros among class 1 bits: 2 still valid, 3 not.
        let mut frame = sid;
        for &p in &class_1[..2] {
            set_bit(&mut frame, p, false);
        }
        assert_eq!(hr_sid_classify(&frame, false).class, SidClass::Valid);
        set_bit(&mut frame, class_1[2], false);
        assert_eq!(hr_sid_classify(&frame, false).class, SidClass::Invalid);
        // Up to 10 zeros in all is invalid, 11 is speech, unless BCI raises it to 16.
        for &p in &class_1[3..10] {
            set_bit(&mut frame, p, false);
        }
        assert_eq!(hr_sid_classify(&frame, false).class, SidClass::Invalid);
        set_bit(&mut frame, class_1[10], false);
        assert_eq!(hr_sid_classify(&frame, false).class, SidClass::Speech);
        assert_eq!(hr_sid_classify(&frame, true).class, SidClass::Invalid);
        for &p in &class_1[11..16] {
            set_bit(&mut frame, p, false);
        }
        let classified = hr_sid_classify(&frame, true);
        assert_eq!(classified.class, SidClass::Speech);
        assert!(classified.bfi_from_bci);
        assert!(!hr_sid_classify(&frame, false).bfi_from_bci);
        // Unvoiced reordering turns a valid SID frame into an invalid one.
        let mut unvoiced = [0xff; GSM_HR_BYTES];
        for p in MODE_BITS {
            set_bit(&mut unvoiced, p, false);
        }
        assert_eq!(hr_sid_classify(&unvoiced, false).class, SidClass::Invalid);
    }
}

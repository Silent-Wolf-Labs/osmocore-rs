// SPDX-License-Identifier: GPL-3.0-or-later

//! Comfort noise (SID) frame classes shared by FR, EFR and HR.

/// How the RX radio subsystem classifies a received traffic frame: the ternary SID
/// flag of GSM 06.31 (FR), 06.81 (EFR) and 06.41 (HR) clause 6.1.1. The discriminants
/// are the flag's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum SidClass {
    /// SID flag 0: a speech frame.
    Speech = 0,
    /// SID flag 1: a SID frame too damaged to update the comfort noise parameters, but
    /// enough to start or continue comfort noise.
    Invalid = 1,
    /// SID flag 2: a SID frame whose comfort noise parameters can be used.
    Valid = 2,
}

impl SidClass {
    /// FR and EFR: the class of a frame whose SID field differs from the SID code word in
    /// `deviations` bits (GSM 06.31 and 06.81 clause 6.1.1).
    pub(super) const fn from_deviations(deviations: usize) -> Self {
        match deviations {
            0 | 1 => Self::Valid,
            2..=15 => Self::Invalid,
            _ => Self::Speech,
        }
    }

    /// Whether the frame is a SID frame, valid or invalid.
    pub const fn is_sid(self) -> bool {
        !matches!(self, Self::Speech)
    }
}

/// Bit `position` of a packed frame, the most significant bit of byte 0 first.
pub(super) const fn bit(frame: &[u8], position: usize) -> bool {
    frame[position / 8] & (0x80 >> (position % 8)) != 0
}

/// Sets bit `position` of a packed frame to `value`.
pub(super) fn set_bit(frame: &mut [u8], position: usize, value: bool) {
    let mask = 0x80 >> (position % 8);
    if value {
        frame[position / 8] |= mask;
    } else {
        frame[position / 8] &= !mask;
    }
}

/// How many of `positions` hold a bit other than `expected`.
pub(super) fn deviations(frame: &[u8], positions: &[u16], expected: bool) -> usize {
    positions
        .iter()
        .filter(|&&position| bit(frame, usize::from(position)) != expected)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_follow_the_bit_count() {
        assert_eq!(SidClass::from_deviations(0), SidClass::Valid);
        assert_eq!(SidClass::from_deviations(1), SidClass::Valid);
        assert_eq!(SidClass::from_deviations(2), SidClass::Invalid);
        assert_eq!(SidClass::from_deviations(15), SidClass::Invalid);
        assert_eq!(SidClass::from_deviations(16), SidClass::Speech);
        assert_eq!(SidClass::from_deviations(95), SidClass::Speech);
        assert!(SidClass::Invalid.is_sid());
        assert!(!SidClass::Speech.is_sid());
    }

    #[test]
    fn bits_are_most_significant_first() {
        let mut frame = [0u8; 2];
        set_bit(&mut frame, 0, true);
        set_bit(&mut frame, 9, true);
        assert_eq!(frame, [0x80, 0x40]);
        assert!(bit(&frame, 9));
        set_bit(&mut frame, 0, false);
        assert_eq!(frame, [0x00, 0x40]);
        assert_eq!(deviations(&frame, &[8, 9, 10], false), 1);
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later

//! GSM 06.10 full rate (FR) frames: the bit order, the frame's fields in RTP format, the
//! GSM 06.11 silence frame and SID frame handling of GSM 06.12 and 06.31.

use super::sid::{SidClass, bit, deviations, set_bit};

/// Bytes in an FR frame in RTP format: a 4-bit `0xd` signature, then the 260 bits.
pub const GSM_FR_BYTES: usize = 33;

/// Where each FR bit goes between the codec's serial output and channel coding: entry
/// `i` is the serial position of the bit that GSM 05.03 Table 2 orders `i`th, with the
/// most important bits first.
pub const GSM610_BITORDER: [u16; 260] = [
    0, 47, 103, 159, 215, 1, 6, 12, 2, 7, 13, 17, 36, 92, 148, 204, 48, 104, 160, 216, 8, 22, 26,
    37, 93, 149, 205, 38, 94, 150, 206, 39, 95, 151, 207, 40, 96, 152, 208, 49, 105, 161, 217, 3,
    18, 30, 41, 97, 153, 209, 23, 27, 43, 99, 155, 211, 42, 98, 154, 210, 45, 101, 157, 213, 4, 9,
    14, 33, 19, 24, 31, 44, 100, 156, 212, 50, 106, 162, 218, 53, 56, 59, 62, 65, 68, 71, 74, 77,
    80, 83, 86, 89, 109, 112, 115, 118, 121, 124, 127, 130, 133, 136, 139, 142, 145, 165, 168, 171,
    174, 177, 180, 183, 186, 189, 192, 195, 198, 201, 221, 224, 227, 230, 233, 236, 239, 242, 245,
    248, 251, 254, 257, 46, 102, 158, 214, 51, 107, 163, 219, 54, 57, 60, 63, 66, 69, 72, 75, 78,
    81, 84, 87, 90, 110, 113, 116, 119, 122, 125, 128, 131, 134, 137, 140, 143, 146, 166, 169, 172,
    175, 178, 181, 184, 187, 190, 193, 196, 199, 202, 222, 225, 228, 231, 234, 237, 240, 243, 246,
    249, 252, 255, 258, 5, 10, 15, 28, 32, 34, 35, 16, 20, 21, 25, 52, 108, 164, 220, 55, 58, 61,
    64, 67, 70, 73, 76, 79, 82, 85, 88, 91, 111, 114, 117, 120, 123, 126, 129, 132, 135, 138, 141,
    144, 147, 167, 170, 173, 176, 179, 182, 185, 188, 191, 194, 197, 200, 203, 223, 226, 229, 232,
    235, 238, 241, 244, 247, 250, 253, 256, 259, 11, 29,
];

/// The bits of each log area ratio, LARc 1 to 8 (GSM 06.10 table 1.1).
const LARC_BITS: [usize; 8] = [6, 6, 5, 5, 4, 4, 3, 3];
/// Where the first subframe starts in RTP format, after the signature and the LARc.
const SUBFRAME_START: usize = 40;
/// Bits in each of the four subframes.
const SUBFRAME_BITS: usize = 56;

/// A field of an FR frame in RTP format (RFC 3551 4.5.8.1, GSM 06.10 table 1.1): the
/// 4-bit signature, then each field most significant bit first. Subframes count from 0 to
/// 3, LARc from 0 to 7 and RPE pulses from 0 to 12 within their subframe.
///
/// ```
/// use osmocore_rs::codec::{FrField, GSM611_SILENCE_FRAME};
/// assert_eq!(FrField::Xmaxc(0).offset(), 51);
/// assert_eq!(FrField::Nc(1).get(&GSM611_SILENCE_FRAME), 40);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrField {
    /// The `0xd` signature.
    Signature,
    /// A log area ratio, LARc\[0\] to LARc\[7\].
    Larc(usize),
    /// A subframe's LTP lag.
    Nc(usize),
    /// A subframe's LTP gain.
    Bc(usize),
    /// A subframe's RPE grid position.
    Mc(usize),
    /// A subframe's block amplitude.
    Xmaxc(usize),
    /// An RPE pulse: subframe, then pulse.
    Xmc(usize, usize),
}

impl FrField {
    /// The field's width in bits.
    ///
    /// # Panics
    ///
    /// If the subframe, LARc or pulse is out of range.
    pub const fn bits(self) -> usize {
        self.layout().1
    }

    /// Where the field's most significant bit is, counted from the start of the frame
    /// with the signature.
    ///
    /// # Panics
    ///
    /// If the subframe, LARc or pulse is out of range.
    pub const fn offset(self) -> usize {
        self.layout().0
    }

    const fn layout(self) -> (usize, usize) {
        const fn subframe(index: usize, within: usize, bits: usize) -> (usize, usize) {
            assert!(index < 4, "FR frames have 4 subframes");
            (SUBFRAME_START + index * SUBFRAME_BITS + within, bits)
        }
        match self {
            Self::Signature => (0, 4),
            Self::Larc(index) => {
                assert!(index < 8, "FR frames have 8 LARc");
                let mut offset = 4;
                let mut i = 0;
                while i < index {
                    offset += LARC_BITS[i];
                    i += 1;
                }
                (offset, LARC_BITS[index])
            }
            Self::Nc(index) => subframe(index, 0, 7),
            Self::Bc(index) => subframe(index, 7, 2),
            Self::Mc(index) => subframe(index, 9, 2),
            Self::Xmaxc(index) => subframe(index, 11, 6),
            Self::Xmc(index, pulse) => {
                assert!(pulse < 13, "FR subframes have 13 RPE pulses");
                subframe(index, 17 + 3 * pulse, 3)
            }
        }
    }

    /// Reads the field from a frame in RTP format.
    pub fn get(self, frame: &[u8; GSM_FR_BYTES]) -> u8 {
        let (offset, bits) = self.layout();
        (offset..offset + bits).fold(0, |value, position| {
            (value << 1) | u8::from(bit(frame, position))
        })
    }

    /// Writes the low bits of `value` into the field.
    pub fn set(self, frame: &mut [u8; GSM_FR_BYTES], value: u8) {
        let (offset, bits) = self.layout();
        for i in 0..bits {
            set_bit(frame, offset + i, value >> (bits - 1 - i) & 1 != 0);
        }
    }
}

/// The silence frame of 3GPP TS 46.011 (GSM 06.11) table 1 in RTP format, which the RX DTX
/// handler passes to the decoder once muting has brought the block amplitude down to 0.
pub const GSM611_SILENCE_FRAME: [u8; GSM_FR_BYTES] = [
    0xda, 0xa7, 0xaa, 0xa5, 0x1a, 0x50, 0x20, 0x38, 0xe4, 0x6d, 0xb9, 0x1b, 0x50, 0x20, 0x38, 0xe4,
    0x6d, 0xb9, 0x1b, 0x50, 0x20, 0x38, 0xe4, 0x6d, 0xb9, 0x1b, 0x50, 0x20, 0x38, 0xe4, 0x6d, 0xb9,
    0x1b,
];

/// The SID field in RTP format (GSM 06.12 5.2): the RPE pulse bits that GSM 05.03 puts
/// in class I. The SID code word sets all 95 to 0.
const SID_FIELD: [u16; 95] = {
    let mut field = [0; 95];
    let mut count = 0;
    let mut i = 0;
    while i < 182 {
        let serial = GSM610_BITORDER[i] as usize;
        if serial >= 36 && (serial - 36) % SUBFRAME_BITS >= 17 {
            field[count] = (serial + 4) as u16;
            count += 1;
        }
        i += 1;
    }
    assert!(count == 95);
    field
};

/// Whether `frame` is a perfect SID frame in RTP format: the `0xd` signature and all 95
/// bits of the SID field 0 (ETSI TS 101 318 5.1.2).
pub fn fr_check_sid(frame: &[u8; GSM_FR_BYTES]) -> bool {
    frame[0] >> 4 == 0xd && deviations(frame, &SID_FIELD, false) == 0
}

/// Classifies a received frame as speech, invalid SID or valid SID by the bits of its
/// SID field that are 1 (GSM 06.31 6.1.1). The signature isn't checked.
pub fn fr_sid_classify(frame: &[u8; GSM_FR_BYTES]) -> SidClass {
    SidClass::from_deviations(deviations(frame, &SID_FIELD, false))
}

/// Restores a SID frame for retransmission: keeps the signature, the LARc and the four
/// block amplitudes, and clears the other 200 bits, as a fresh SID frame of GSM 06.12 5.2
/// has them.
pub fn fr_sid_reset(frame: &mut [u8; GSM_FR_BYTES]) {
    for index in 0..4 {
        FrField::Nc(index).set(frame, 0);
        FrField::Bc(index).set(frame, 0);
        FrField::Mc(index).set(frame, 0);
        for pulse in 0..13 {
            FrField::Xmc(index, pulse).set(frame, 0);
        }
    }
}

/// Makes a received frame fit to pass on: a speech frame stays as it is, a valid SID frame
/// is restored with [`fr_sid_reset`], and an invalid SID frame returns `false` untouched.
pub fn fr_sid_preen(frame: &mut [u8; GSM_FR_BYTES]) -> bool {
    match fr_sid_classify(frame) {
        SidClass::Speech => true,
        SidClass::Invalid => false,
        SidClass::Valid => {
            fr_sid_reset(frame);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sid_frame() -> [u8; GSM_FR_BYTES] {
        let mut frame = GSM611_SILENCE_FRAME;
        fr_sid_reset(&mut frame);
        frame
    }

    #[test]
    fn fields_tile_the_frame() {
        let mut fields = vec![FrField::Signature];
        fields.extend((0..8).map(FrField::Larc));
        for index in 0..4 {
            fields.extend([
                FrField::Nc(index),
                FrField::Bc(index),
                FrField::Mc(index),
                FrField::Xmaxc(index),
            ]);
            fields.extend((0..13).map(|pulse| FrField::Xmc(index, pulse)));
        }
        let mut next = 0;
        for field in fields {
            assert_eq!(field.offset(), next, "{field:?}");
            next += field.bits();
        }
        assert_eq!(next, GSM_FR_BYTES * 8);
    }

    #[test]
    fn fields_read_and_write() {
        let mut frame = [0; GSM_FR_BYTES];
        FrField::Xmaxc(2).set(&mut frame, 0x2b);
        assert_eq!(FrField::Xmaxc(2).get(&frame), 0x2b);
        FrField::Xmc(3, 12).set(&mut frame, 0xff);
        assert_eq!(frame[32], 0x07);
        assert_eq!(FrField::Larc(0).get(&GSM611_SILENCE_FRAME), 42);
    }

    #[test]
    fn silence_frame_follows_table_1() {
        let larc = [42, 39, 21, 10, 9, 4, 3, 2];
        for (index, value) in larc.into_iter().enumerate() {
            assert_eq!(FrField::Larc(index).get(&GSM611_SILENCE_FRAME), value);
        }
        let pulses = [3, 4, 3, 4, 4, 3, 3, 3, 3, 4, 4, 3, 3];
        for index in 0..4 {
            let get = |field: FrField| field.get(&GSM611_SILENCE_FRAME);
            assert_eq!(
                [
                    get(FrField::Nc(index)),
                    get(FrField::Bc(index)),
                    get(FrField::Mc(index)),
                    get(FrField::Xmaxc(index))
                ],
                [40, 0, 1, 0]
            );
            for (pulse, value) in pulses.into_iter().enumerate() {
                assert_eq!(get(FrField::Xmc(index, pulse)), value);
            }
        }
    }

    #[test]
    fn sid_field_is_the_class_one_pulse_bits() {
        let frame = sid_frame();
        assert!(fr_check_sid(&frame));
        assert_eq!(fr_sid_classify(&frame), SidClass::Valid);
        // Pulse 4 of subframe 3 has only its most significant bit in class I.
        let mut frame = sid_frame();
        FrField::Xmc(3, 4).set(&mut frame, 0b011);
        assert!(fr_check_sid(&frame));
        FrField::Xmc(3, 4).set(&mut frame, 0b100);
        assert!(!fr_check_sid(&frame));
        assert_eq!(fr_sid_classify(&frame), SidClass::Valid);
    }

    #[test]
    fn classify_counts_deviations() {
        let mut frame = sid_frame();
        for (count, &position) in SID_FIELD.iter().enumerate() {
            let expected = SidClass::from_deviations(count);
            assert_eq!(fr_sid_classify(&frame), expected);
            set_bit(&mut frame, usize::from(position), true);
        }
        assert_eq!(fr_sid_classify(&frame), SidClass::Speech);
        let mut wrong_signature = sid_frame();
        wrong_signature[0] = 0x0a;
        assert!(!fr_check_sid(&wrong_signature));
        assert_eq!(fr_sid_classify(&wrong_signature), SidClass::Valid);
    }

    #[test]
    fn preen_repairs_valid_sid_frames_only() {
        let mut frame = sid_frame();
        set_bit(&mut frame, usize::from(SID_FIELD[7]), true);
        FrField::Nc(2).set(&mut frame, 99);
        assert!(fr_sid_preen(&mut frame));
        assert_eq!(frame, sid_frame());

        let mut invalid = sid_frame();
        set_bit(&mut invalid, usize::from(SID_FIELD[0]), true);
        set_bit(&mut invalid, usize::from(SID_FIELD[1]), true);
        let before = invalid;
        assert!(!fr_sid_preen(&mut invalid));
        assert_eq!(invalid, before);

        let mut speech = [0xff; GSM_FR_BYTES];
        assert!(fr_sid_preen(&mut speech));
        assert_eq!(speech, [0xff; GSM_FR_BYTES]);
    }
}

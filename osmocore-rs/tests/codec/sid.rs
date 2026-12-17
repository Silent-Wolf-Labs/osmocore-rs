//! FR, EFR and HR silence and homing frames, the FR field layout and SID frame handling
//! against C. C's results are all correct here: LB-053 is an over-read that changes no
//! result, and TD-008 is kept in `compat`.

use crate::codec_sid_fixture::{self, Codec, GUARD, Record};
use osmocore_rs::codec::*;
use osmocore_rs::compat::codec as compat;

const FIXTURE: &str = include_str!("../compatibility/vectors/codec/sid_vectors.ndjson");

fn records() -> Vec<Record> {
    codec_sid_fixture::validate(FIXTURE)
}

#[test]
fn fixture_rejects_corruption() {
    codec_sid_fixture::check_corruptions(FIXTURE);
}

fn array<const N: usize>(bytes: &[u8]) -> [u8; N] {
    bytes
        .try_into()
        .expect("frame length checked by the reader")
}

#[test]
fn silence_and_homing_frames_match_c() {
    let rust: [(&str, &[u8]); 4] = [
        ("osmo_gsm611_silence_frame", &GSM611_SILENCE_FRAME),
        ("osmo_gsm620_silence_frame", &GSM620_SILENCE_FRAME),
        ("osmo_gsm620_homing_frame", &GSM620_HOMING_FRAME),
        ("osmo_gsm660_homing_frame", &GSM660_HOMING_FRAME),
    ];
    let mut compared = 0;
    for record in records() {
        if let Record::Frame { name, bytes } = record {
            let (_, frame) = rust
                .iter()
                .find(|(rust_name, _)| *rust_name == name)
                .unwrap();
            assert_eq!(*frame, &bytes[..], "{name}");
            compared += 1;
        }
    }
    assert_eq!(compared, 4);
    assert_eq!(compat::OSMO_GSM611_SILENCE_FRAME, GSM611_SILENCE_FRAME);
    assert_eq!(compat::OSMO_GSM620_SILENCE_FRAME, GSM620_SILENCE_FRAME);
    assert_eq!(compat::OSMO_GSM620_HOMING_FRAME, GSM620_HOMING_FRAME);
    assert_eq!(compat::OSMO_GSM660_HOMING_FRAME, GSM660_HOMING_FRAME);
}

/// The field and bit, 0 the most significant, that a `gsm610_rtp_bit_offsets` name
/// gives. C writes the block amplitudes as `XMAXC00` to `XMAXC35`, and numbers the RPE
/// pulses 0 to 51 across the subframes. Two names are misspelt: `XMAX15` and `XCM12_2`.
fn fr_field(name: &str) -> (FrField, usize) {
    let name = name.strip_prefix("GSM610_RTP_").unwrap();
    let name = &name.replace("XCM", "XMC");
    let digits = |text: &str| text.parse::<usize>().unwrap();
    if let Some(rest) = name
        .strip_prefix("XMAXC")
        .or_else(|| name.strip_prefix("XMAX"))
    {
        let (subframe, bit) = rest.split_at(1);
        return (FrField::Xmaxc(digits(subframe)), digits(bit));
    }
    let (field, bit) = name.rsplit_once('_').unwrap();
    let bit = digits(bit);
    let split = field
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(field.len());
    let (kind, index) = field.split_at(split);
    let field = match kind {
        "SIGNATURE" => FrField::Signature,
        "LARC" => FrField::Larc(digits(index)),
        "NC" => FrField::Nc(digits(index)),
        "BC" => FrField::Bc(digits(index)),
        "MC" => FrField::Mc(digits(index)),
        "XMC" => FrField::Xmc(digits(index) / 13, digits(index) % 13),
        _ => panic!("unknown FR field {name}"),
    };
    (field, bit)
}

#[test]
fn fr_fields_match_c_bit_offsets() {
    let records = records();
    let Some(Record::FrBitOffsets { names, values }) = records
        .iter()
        .find(|record| matches!(record, Record::FrBitOffsets { .. }))
    else {
        panic!("no FR bit offsets");
    };
    for (name, &value) in names.iter().zip(values) {
        let (field, bit) = fr_field(name);
        assert!(bit < field.bits(), "{name}");
        assert_eq!(field.offset() + bit, usize::from(value), "{name}");
    }
    assert_eq!(names.len(), 264);
}

fn check(codec: Codec, frame: &[u8]) -> bool {
    match codec {
        Codec::Fr => fr_check_sid(&array(frame)),
        Codec::Efr => efr_check_sid(&array(frame)),
        Codec::Hr => hr_check_sid(&array(frame)),
    }
}

fn classify(codec: Codec, frame: &[u8]) -> SidClass {
    match codec {
        Codec::Fr => fr_sid_classify(&array(frame)),
        Codec::Efr => efr_sid_classify(&array(frame)),
        Codec::Hr => hr_sid_classify(&array(frame), false).class,
    }
}

#[test]
fn classification_matches_c() {
    let mut compared = 0;
    for record in records() {
        let Record::Classify {
            codec,
            case,
            frame,
            check: c_check,
            class,
            class_bci,
            bfi,
        } = record
        else {
            continue;
        };
        let context = format!("{codec:?} {case} {frame:02x?}");
        assert_eq!(check(codec, &frame), c_check, "{context}");
        assert_eq!(classify(codec, &frame) as u8, class, "{context}");
        match codec {
            Codec::Fr => {
                let frame = array(&frame);
                assert_eq!(compat::osmo_fr_sid_classify(&frame) as u8, class);
                assert_eq!(compat::osmo_fr_is_any_sid(&frame), class != 0);
            }
            Codec::Efr => {
                let frame = array(&frame);
                assert_eq!(compat::osmo_efr_sid_classify(&frame) as u8, class);
                assert_eq!(compat::osmo_efr_is_any_sid(&frame), class != 0);
            }
            Codec::Hr => {
                let frame = array(&frame);
                let with_bci = hr_sid_classify(&frame, true);
                assert_eq!(with_bci.class as u8 as i8, class_bci, "{context}");
                assert_eq!(i8::from(with_bci.bfi_from_bci), bfi, "{context}");
                let mut c_bfi = false;
                let compat_class = compat::osmo_hr_sid_classify(&frame, true, Some(&mut c_bfi));
                assert_eq!(compat_class as u8 as i8, class_bci);
                assert_eq!(i8::from(c_bfi), bfi);
            }
        }
        compared += 1;
    }
    assert_eq!(compared, 1219 + 390);
}

#[test]
fn hr_bfi_output_matches_c() {
    let mut compared = 0;
    for record in records() {
        let Record::Bfi {
            frame,
            bci,
            bfi_init,
            class,
            bfi,
        } = record
        else {
            continue;
        };
        let frame = array(&frame);
        let mut output = bfi_init == 1;
        let pointer = (bfi_init != -1).then_some(&mut output);
        assert_eq!(
            compat::osmo_hr_sid_classify(&frame, bci, pointer) as u8,
            class
        );
        if bfi_init != -1 {
            assert_eq!(i8::from(output), bfi);
        }
        compared += 1;
    }
    assert_eq!(compared, 18);
}

#[test]
fn checks_of_any_length_match_c() {
    let mut compared = 0;
    for record in records() {
        let Record::Check {
            codec,
            payload,
            result,
            ..
        } = record
        else {
            continue;
        };
        let compat_result = match codec {
            Codec::Fr => compat::osmo_fr_check_sid(&payload),
            Codec::Efr => compat::osmo_efr_check_sid(&payload),
            Codec::Hr => compat::osmo_hr_check_sid(&payload),
        };
        assert_eq!(compat_result, result, "{codec:?} {payload:02x?}");
        if payload.len() == codec.bytes() {
            assert_eq!(check(codec, &payload), result);
        }
        compared += 1;
    }
    assert_eq!(compared, 116 + 20);
}

#[test]
fn reset_and_preen_match_c() {
    let mut compared = 0;
    for record in records() {
        let Record::Change {
            preen,
            codec,
            input,
            rc,
            output,
            ..
        } = record
        else {
            continue;
        };
        let bytes = codec.bytes();
        let mut frame = input.clone();
        let mut compat_frame = input.clone();
        let result = match (codec, preen) {
            (Codec::Fr, false) => {
                fr_sid_reset(frame.as_mut_slice().try_into().unwrap());
                compat::osmo_fr_sid_reset(compat_frame.as_mut_slice().try_into().unwrap());
                -1
            }
            (Codec::Efr, false) => {
                efr_sid_reset(frame.as_mut_slice().try_into().unwrap());
                compat::osmo_efr_sid_reset(compat_frame.as_mut_slice().try_into().unwrap());
                -1
            }
            (Codec::Hr, false) => {
                hr_sid_reset(frame.as_mut_slice().try_into().unwrap());
                compat::osmo_hr_sid_reset(compat_frame.as_mut_slice().try_into().unwrap());
                -1
            }
            (Codec::Fr, true) => {
                let rust = fr_sid_preen(frame.as_mut_slice().try_into().unwrap());
                let c = compat::osmo_fr_sid_preen(compat_frame.as_mut_slice().try_into().unwrap());
                assert_eq!(rust, c);
                i8::from(rust)
            }
            (Codec::Efr, true) => {
                let rust = efr_sid_preen(frame.as_mut_slice().try_into().unwrap());
                let c = compat::osmo_efr_sid_preen(compat_frame.as_mut_slice().try_into().unwrap());
                assert_eq!(rust, c);
                i8::from(rust)
            }
            (Codec::Hr, true) => unreachable!("C has no HR preen"),
        };
        assert_eq!(result, rc, "{codec:?} {input:02x?}");
        assert_eq!(frame, output[..bytes], "{codec:?} {input:02x?}");
        assert_eq!(compat_frame, frame);
        assert_eq!(output.len(), bytes + GUARD);
        compared += 1;
    }
    assert_eq!(compared, 50);
}

#[test]
fn compat_sid_classes_are_c_values() {
    assert_eq!(compat::OSMO_GSM631_SID_CLASS_SPEECH as u8, 0);
    assert_eq!(compat::OSMO_GSM631_SID_CLASS_INVALID as u8, 1);
    assert_eq!(compat::OSMO_GSM631_SID_CLASS_VALID as u8, 2);
}

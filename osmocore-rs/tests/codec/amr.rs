//! AMR frames, bit orders, parameters and RTP payloads against C, with the corrections
//! of LB-050 to LB-052.

use crate::codec_amr_fixture::{
    self, BFI_INIT, CMI_INIT, CMR_INIT, FILL, FILL16, FT_INIT, GUARD, MAX_BITS, MAX_PARAMS,
    PAYLOAD_LEN, Record, STI_INIT,
};
use osmocore_rs::codec::*;
use osmocore_rs::compat::codec as compat;

const FIXTURE: &str = include_str!("../compatibility/vectors/codec/amr_vectors.ndjson");

fn records() -> Vec<Record> {
    codec_amr_fixture::validate(FIXTURE)
}

#[test]
fn fixture_rejects_corruption() {
    codec_amr_fixture::check_corruptions(FIXTURE);
}

fn mode(value: i32) -> Option<AmrMode> {
    u8::try_from(value).ok().and_then(AmrMode::from_index)
}

fn param_set(value: i32) -> Option<AmrParamSet> {
    u8::try_from(value)
        .ok()
        .and_then(AmrFrameType::from_index)
        .and_then(AmrParamSet::from_frame_type)
}

/// Rust's value for each C table, by C's name.
fn rust_table(name: &str) -> Vec<u16> {
    let widen = |table: &[u8; 16]| table.map(u16::from).to_vec();
    let bitorders = ["4_75", "5_15", "5_9", "6_7", "7_4", "7_95", "10_2", "12_2"];
    let homing = [
        "4_75", "5_15", "5_90", "6_70", "7_40", "7_95", "10_2", "12_2",
    ];
    let by_suffix = |names: &[&str; 8], suffix: &str| {
        let index = names.iter().position(|n| *n == suffix).unwrap();
        AmrMode::ALL[index]
    };
    match name {
        "gsm690_bitlength" => widen(&compat::GSM690_BITLENGTH),
        "osmo_amr_sbits_per_mode" => widen(&compat::OSMO_AMR_SBITS_PER_MODE),
        "osmo_amr_params_per_mode" => widen(&compat::OSMO_AMR_PARAMS_PER_MODE),
        _ => {
            if let Some(mode) = name
                .strip_prefix("gsm690_")
                .and_then(|rest| rest.strip_suffix("_bitorder"))
            {
                by_suffix(&bitorders, mode).bit_order().to_vec()
            } else {
                let mode = name.strip_prefix("osmo_amr_dhf_").unwrap();
                by_suffix(&homing, mode).decoder_homing_frame().to_vec()
            }
        }
    }
}

#[test]
fn tables_match_c() {
    let mut compared = 0;
    for record in records() {
        let Record::Table { name, values } = record else {
            continue;
        };
        assert_eq!(rust_table(&name), values, "{name}");
        compared += 1;
    }
    assert_eq!(compared, 19);
    assert_eq!(GSM690_12_2_BITORDER.len(), 244);
    assert_eq!(AMR_DHF_4_75.len(), 17);
}

#[test]
fn frame_type_names_match_c() {
    let mut compared = 0;
    for record in records() {
        let Record::Type {
            value,
            name,
            is_speech,
        } = record
        else {
            continue;
        };
        assert_eq!(compat::osmo_amr_type_name(value), name, "{value}");
        assert_eq!(compat::osmo_amr_is_speech(value), is_speech, "{value}");
        if let Some(frame_type) = u8::try_from(value).ok().and_then(AmrFrameType::from_index) {
            assert_eq!(frame_type.name(), name);
            assert_eq!(frame_type.is_speech(), is_speech);
            assert_eq!(i32::from(frame_type.index()), value);
        }
        compared += 1;
    }
    assert_eq!(compared, 19);
}

#[test]
fn reordering_matches_c_except_partial_frames() {
    let (mut compared, mut partial) = (0, 0);
    for record in records() {
        let Record::Reorder {
            to_d,
            case,
            mode: amr_mode,
            n_bits,
            input,
            rc,
            output,
        } = record
        else {
            continue;
        };
        let n_bits = u16::try_from(n_bits).unwrap();
        let mut out = vec![FILL; MAX_BITS + GUARD];
        let rust = if to_d {
            compat::osmo_amr_s_to_d(&mut out, &input, n_bits, amr_mode)
        } else {
            compat::osmo_amr_d_to_s(&mut out, &input, n_bits, amr_mode)
        };
        let full = mode(amr_mode).map(AmrMode::bits);
        if rc > 0 && full != Some(usize::from(n_bits)) {
            // LB-052: C reorders a partial frame, reading or writing past `n_bits`.
            assert_eq!(rust, -22, "{case}");
            assert!(out.iter().all(|byte| *byte == FILL), "{case}");
            partial += 1;
        } else {
            assert_eq!((rust, &out), (rc, &output), "{case} mode {amr_mode}");
        }
        if let (Some(len), true) = (full, rc > 0 && full == Some(usize::from(n_bits))) {
            let mode = mode(amr_mode).unwrap();
            let mut preferred = vec![0u8; len];
            if to_d {
                mode.s_to_d(&input[..len], &mut preferred).unwrap();
            } else {
                mode.d_to_s(&input[..len], &mut preferred).unwrap();
            }
            assert_eq!(preferred, output[..len], "{case}");
        }
        compared += 1;
    }
    assert_eq!(compared, 150);
    // n_bits_one, n_bits_half and n_bits_short for each mode and direction.
    assert_eq!(partial, 48);
}

#[test]
fn parameter_conversion_matches_c() {
    let mut compared = 0;
    for record in records() {
        match record {
            Record::ParamToSbits {
                case,
                mode,
                param,
                rc,
                s_bits,
            } => {
                let mut out = vec![FILL; MAX_BITS + GUARD];
                assert_eq!(compat::osmo_amr_param_to_sbits(&mut out, &param, mode), rc);
                assert_eq!(out, s_bits, "{case} {mode}");
                if let Some(set) = param_set(mode) {
                    let mut preferred = vec![0u8; set.s_bits()];
                    set.to_s_bits(&param[..set.len()], &mut preferred).unwrap();
                    assert_eq!(preferred, s_bits[..set.s_bits()], "{case} {mode}");
                }
            }
            Record::SbitsToParam {
                case,
                mode,
                s_bits,
                rc,
                param,
            } => {
                let mut out = vec![FILL16; MAX_PARAMS + GUARD];
                assert_eq!(compat::osmo_amr_sbits_to_param(&mut out, &s_bits, mode), rc);
                assert_eq!(out, param, "{case} {mode}");
                if let Some(set) = param_set(mode) {
                    let mut preferred = vec![0u16; set.len()];
                    set.from_s_bits(&s_bits[..set.s_bits()], &mut preferred)
                        .unwrap();
                    assert_eq!(preferred, param[..set.len()], "{case} {mode}");
                }
            }
            _ => continue,
        }
        compared += 1;
    }
    assert_eq!(compared, 60);
}

#[test]
fn decoder_homing_frames_convert_to_d_bits() {
    // C's records turn each homing frame into s-bits and then d-bits.
    let records = records();
    for mode in AmrMode::ALL {
        let mut s = vec![0u8; mode.bits()];
        AmrParamSet::Speech(mode)
            .to_s_bits(mode.decoder_homing_frame(), &mut s)
            .unwrap();
        let mut d = vec![0u8; mode.bits()];
        mode.s_to_d(&s, &mut d).unwrap();
        let c = records
            .iter()
            .find_map(|record| match record {
                Record::Reorder {
                    to_d: true,
                    case,
                    mode: m,
                    output,
                    ..
                } if case == "dhf" && *m == i32::from(mode.index()) => Some(output),
                _ => None,
            })
            .unwrap();
        assert_eq!(d, c[..mode.bits()], "{mode:?}");
    }
}

#[test]
fn rtp_header_encoding_matches_c() {
    let mut compared = 0;
    for record in records() {
        let Record::RtpEnc {
            case,
            cmr,
            ft,
            bfi,
            rc,
            payload,
        } = record
        else {
            continue;
        };
        let mut out = vec![FILL; PAYLOAD_LEN];
        let rust = compat::osmo_amr_rtp_enc(&mut out, cmr as u8, ft, bfi);
        // C takes the CMR as a uint8_t, so 255 is the largest it was called with.
        assert!(u8::try_from(cmr).is_ok());
        assert_eq!((rust, &out), (rc, &payload), "{case} {cmr} {ft} {bfi}");

        // The preferred API encodes the frame types RFC 4867 allows, with a zeroed frame.
        let frame_type = u8::try_from(ft).ok().and_then(AmrFrameType::from_index);
        let cmr = u8::try_from(cmr).ok().and_then(AmrCmr::new);
        let payload_kind = match frame_type {
            Some(AmrFrameType::Speech(mode)) => Some(AmrRtpPayload::Speech(
                AmrFrame::new(mode, &vec![0; mode.bytes()]).unwrap(),
            )),
            Some(AmrFrameType::Sid) => Some(AmrRtpPayload::Sid(AmrSidFrame::from_bytes(&[0; 5]))),
            Some(AmrFrameType::NoData) => Some(AmrRtpPayload::NoData),
            _ => None,
        };
        if let (Some(cmr), Some(payload_kind), 0..=1) = (cmr, payload_kind, bfi) {
            let frame = AmrRtpFrame {
                cmr,
                good: bfi == 1,
                payload: payload_kind,
            };
            let encoded = frame.encode();
            assert_eq!(encoded.len() as i32, rc, "{case}");
            assert_eq!(encoded[..2], payload[..2], "{case}");
        }
        compared += 1;
    }
    assert_eq!(compared, 64);
}

/// The SID mode indication by 3GPP TS 26.101 4.2.3: d(36) to d(38), least significant
/// bit first, at bits 3 to 1 of the payload's seventh byte.
fn spec_mode_indication(payload: &[u8]) -> i8 {
    let d = |k: usize| (payload[2 + k / 8] >> (7 - k % 8)) & 1;
    (d(36) | d(37) << 1 | d(38) << 2) as i8
}

/// C's decode, corrected for LB-050 and LB-051, as `(rc, cmr, cmi, ft, bfi, sti)`.
fn expected_decode(
    payload: Option<&[u8]>,
    payload_len: i32,
    c: (i32, u8, i8, i32, i32, i8),
) -> (i32, u8, i8, i32, i32, i8) {
    let untouched = (CMR_INIT, CMI_INIT, FT_INIT, BFI_INIT, STI_INIT);
    if c.0 > payload_len {
        // LB-051: the header doesn't count in C's length check.
        return (
            -95,
            untouched.0,
            untouched.1,
            untouched.2,
            untouched.3,
            untouched.4,
        );
    }
    if c.0 >= 0 && c.3 == 8 && c.1 != CMR_INIT {
        // LB-050: C reads the mode indication most significant bit first.
        return (
            c.0,
            c.1,
            spec_mode_indication(payload.unwrap()),
            c.3,
            c.4,
            c.5,
        );
    }
    c
}

fn rtp_decodes(records: &[Record]) -> impl Iterator<Item = &Record> {
    records
        .iter()
        .filter(|record| matches!(record, Record::RtpDec { .. }))
}

#[test]
fn rtp_decoding_matches_c_with_corrections() {
    let records = records();
    let (mut compared, mut lb050, mut lb051) = (0, 0, 0);
    for record in rtp_decodes(&records) {
        let Record::RtpDec {
            case,
            outputs,
            payload_len,
            payload,
            rc,
            cmr,
            cmi,
            ft,
            bfi,
            sti,
        } = record
        else {
            unreachable!()
        };
        let (mut r_cmr, mut r_cmi, mut r_ft, mut r_bfi, mut r_sti) =
            (CMR_INIT, CMI_INIT, FT_INIT, BFI_INIT, STI_INIT);
        let rust = if *outputs {
            compat::osmo_amr_rtp_dec(
                payload.as_deref(),
                *payload_len,
                Some(&mut r_cmr),
                Some(&mut r_cmi),
                Some(&mut r_ft),
                Some(&mut r_bfi),
                Some(&mut r_sti),
            )
        } else {
            compat::osmo_amr_rtp_dec(
                payload.as_deref(),
                *payload_len,
                None,
                None,
                None,
                None,
                None,
            )
        };
        let c = (*rc, *cmr, *cmi, *ft, *bfi, *sti);
        let expected = expected_decode(payload.as_deref(), *payload_len, c);
        if *rc > *payload_len {
            lb051 += 1;
        } else if expected != c {
            lb050 += 1;
        }
        assert_eq!(
            (rust, r_cmr, r_cmi, r_ft, r_bfi, r_sti),
            expected,
            "{case} len {payload_len}"
        );
        compared += 1;
    }
    assert_eq!(compared, 142);
    // SID frames whose mode indication isn't a bit palindrome: modes 1, 3, 4 and 6.
    assert!(lb050 >= 8, "{lb050}");
    // Speech and SID payloads one or two bytes short.
    assert!(lb051 >= 18, "{lb051}");
}

#[test]
fn preferred_rtp_decoding_follows_the_specification() {
    let records = records();
    let mut compared = 0;
    for record in rtp_decodes(&records) {
        let Record::RtpDec {
            case,
            outputs: true,
            payload_len,
            payload: Some(payload),
            rc,
            cmr,
            cmi,
            ft,
            bfi,
            sti,
        } = record
        else {
            continue;
        };
        let Ok(len) = usize::try_from(*payload_len) else {
            continue;
        };
        let rust = amr_rtp_decode(&payload[..len]);
        let (rc, _, cmi, ..) = expected_decode(
            Some(payload),
            *payload_len,
            (*rc, *cmr, *cmi, *ft, *bfi, *sti),
        );
        match rust {
            Ok(frame) => {
                assert_eq!(i32::try_from(frame.len()).unwrap(), rc, "{case}");
                assert_eq!(i32::from(frame.payload.frame_type().index()), *ft, "{case}");
                assert_eq!(frame.cmr.get(), *cmr, "{case}");
                assert_eq!(i32::from(frame.good), *bfi, "{case}");
                let bytes = frame.payload.as_bytes();
                // Only the padding bits after the frame may differ.
                let bits = frame.payload.frame_type().core_bits().unwrap();
                for k in 0..bits {
                    let bit = |data: &[u8]| (data[k / 8] >> (7 - k % 8)) & 1;
                    assert_eq!(bit(bytes), bit(&payload[2..]), "{case} bit {k}");
                }
                if let AmrRtpPayload::Sid(sid) = frame.payload {
                    assert_eq!(sid.mode_indication().index() as i8, cmi, "{case}");
                    assert_eq!(sid.is_update(), *sti != 0, "{case}");
                }
            }
            Err(AmrRtpError::FrameType(frame_type)) => {
                // RFC 4867 4.3.2: discard frame types 9 to 14, which C accepts (TD-007).
                assert!((9..=14).contains(&frame_type), "{case}");
                assert_eq!(i32::from(frame_type), *ft, "{case}");
                assert!(rc >= 0, "{case}");
            }
            Err(AmrRtpError::Compound) => assert_eq!((case.as_str(), rc), ("compound", -95)),
            Err(AmrRtpError::TooShort { needed, actual }) => {
                assert_eq!(actual, len, "{case}");
                assert!(needed > len && rc < 0, "{case}");
            }
            Err(error) => panic!("{case}: {error}"),
        }
        compared += 1;
    }
    // All but the NULL payloads, the calls without outputs and the negative length.
    assert_eq!(compared, 137);
}

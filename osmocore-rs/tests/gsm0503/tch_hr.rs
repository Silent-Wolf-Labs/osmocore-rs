//! TCH/HS and FACCH/H coding against C.

use crate::gsm0503_tch_hr_fixture::{self, FILL, GUARD, Record};
use osmocore_rs::codec::{GSM_HR_BYTES, GSM620_UNVOICED_BITORDER, GSM620_VOICED_BITORDER};
use osmocore_rs::coding::gsm0503::*;

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0503/tch_hr_vectors.ndjson");

fn records() -> Vec<Record> {
    gsm0503_tch_hr_fixture::validate(FIXTURE)
}

/// Checks a C destination against Rust's output and its untouched guard.
fn assert_destination<T: Copy + PartialEq + std::fmt::Debug>(
    what: &str,
    c: &[T],
    rust: &[T],
    fill: T,
) {
    assert_eq!(&c[..rust.len()], rust, "{what}");
    assert_eq!(c.len(), rust.len() + GUARD, "{what}");
    assert!(c[rust.len()..].iter().all(|value| *value == fill), "{what}");
}

#[test]
fn tables_match_c() {
    let mut compared = 0;
    for record in records() {
        let Record::Table { name, values } = record else {
            continue;
        };
        match name.as_str() {
            "gsm620_unvoiced_bitorder" => assert_eq!(GSM620_UNVOICED_BITORDER, values[..]),
            "gsm620_voiced_bitorder" => assert_eq!(GSM620_VOICED_BITORDER, values[..]),
            "gsm0503_tch_hr_interleaving" => {
                // C holds each entry as the data bit, then the burst.
                let c: Vec<(u8, u8)> = values
                    .chunks(2)
                    .map(|pair| (pair[1] as u8, pair[0] as u8))
                    .collect();
                assert_eq!(TCH_HR_INTERLEAVING, c[..]);
            }
            other => panic!("unexpected table {other}"),
        }
        compared += 1;
    }
    assert_eq!(compared, 3);
    assert_eq!((GSM_HR_BYTES, GSM_HR_BYTES_RTP_RFC5993), (14, 15));
}

#[test]
fn interleaving_matches_c() {
    let mut compared = 0;
    for record in records() {
        let Record::Interleave {
            inverse,
            case,
            input,
            output,
        } = record
        else {
            continue;
        };
        if inverse {
            let rust = tch_hr_deinterleave(input.as_slice().try_into().unwrap());
            assert_destination(&case, &output, &rust, FILL);
        } else {
            let mut rust = [FILL; TCH_HR_INTERLEAVED_BITS];
            tch_hr_interleave(input.as_slice().try_into().unwrap(), &mut rust);
            assert_destination(&case, &output, &rust, FILL);
        }
        compared += 1;
    }
    assert_eq!(compared, 6);
}

/// Encodes like C's length dispatch, or returns `None` for a length C rejects.
fn encode(len: i32, data: &[u8]) -> Option<[u8; TCH_HR_BURSTS_BITS]> {
    let mut bursts = [FILL; TCH_HR_BURSTS_BITS];
    match len {
        0 => tch_hr_encode(&mut bursts, None),
        1.. => {
            let frame = TchHrFrame::from_bytes(data).ok()?;
            // RFC 5993's ToC octet is dropped.
            assert!(data.ends_with(frame.as_bytes()));
            tch_hr_encode(&mut bursts, Some(&frame));
        }
        _ => return None,
    }
    Some(bursts)
}

#[test]
fn encoding_matches_c() {
    let mut compared = 0;
    for record in records() {
        match record {
            Record::Encode {
                case,
                len,
                data,
                rc,
                bursts,
            } => match encode(len, &data) {
                Some(rust) => {
                    assert_eq!(rc, 0, "{case}");
                    assert_destination(&case, &bursts, &rust, FILL);
                }
                None => {
                    assert_eq!(rc, -1, "{case}");
                    assert!(bursts.iter().all(|bit| *bit == FILL), "{case}");
                }
            },
            Record::FacchEncode {
                case, data, bursts, ..
            } => {
                let mut rust = [FILL; TCH_HR_BURSTS_BITS];
                tch_hr_facch_encode(&mut rust, data.as_slice().try_into().unwrap());
                assert_destination(&case, &bursts, &rust, FILL);
            }
            _ => continue,
        }
        compared += 1;
    }
    assert_eq!(compared, 270 + 8);
}

#[test]
fn decoding_matches_c() {
    let mut compared = 0;
    for record in records() {
        let Record::Decode {
            case,
            odd,
            input,
            rc,
            n_errors,
            n_bits_total,
            data,
        } = record
        else {
            continue;
        };
        // C's `odd` is 1 where a FACCH/H can't start.
        let decoded = tch_hr_decode(input.as_slice().try_into().unwrap(), !odd);
        let frame = decoded.frame.as_ref().map_or(&[][..], TchHrFrame::as_bytes);
        assert_eq!(
            rc,
            decoded.frame.map_or(-1, |_| frame.len() as i32),
            "{case}"
        );
        assert_destination(&case, &data[..frame.len() + GUARD], frame, FILL);
        assert!(
            data[frame.len()..].iter().all(|byte| *byte == FILL),
            "{case}"
        );
        assert_eq!(
            (decoded.bit_errors as i32, decoded.total_bits as i32),
            (n_errors, n_bits_total),
            "{case}"
        );
        assert_eq!(decoded.stolen, n_bits_total == 456, "{case}");
        // C has no counterpart: the speech block's own flags, read from C's input.
        let flag = |burst: usize, offset: usize| i32::from(input[burst * TCH_BURST_BITS + offset]);
        let speech_flags = flag(0, 58) + flag(1, 58) + flag(2, 57) + flag(3, 57);
        assert_eq!(decoded.flags_stolen, speech_flags < 0, "{case}");
        if decoded.stolen {
            assert!(!odd, "{case}");
            assert!(matches!(decoded.frame, None | Some(TchHrFrame::Facch(_))));
        }
        compared += 1;
    }
    assert_eq!(compared, 431);
}

#[test]
fn facch_decoding_matches_c() {
    let mut compared = 0;
    for record in records() {
        let Record::FacchDecode {
            case,
            input,
            rc,
            n_errors,
            n_bits_total,
            data,
        } = record
        else {
            continue;
        };
        match tch_hr_facch_decode(input.as_slice().try_into().unwrap()) {
            None => {
                assert_eq!((rc, n_errors, n_bits_total), (-1, -1, -1), "{case}");
                assert!(data.iter().all(|byte| *byte == FILL), "{case}");
            }
            Some(decoded) => {
                assert_eq!(
                    (decoded.bit_errors as i32, decoded.total_bits as i32),
                    (n_errors, n_bits_total),
                    "{case}"
                );
                match decoded.data {
                    Some(l2) => {
                        assert_eq!(rc, 23, "{case}");
                        assert_destination(&case, &data, &l2, FILL);
                    }
                    None => {
                        assert_eq!(rc, -1, "{case}");
                        assert!(data.iter().all(|byte| *byte == FILL), "{case}");
                    }
                }
            }
        }
        compared += 1;
    }
    assert_eq!(compared, 88);
}

/// Replays upstream's `test_facch`: FACCH/H blocks four bursts apart share bursts 4
/// and 5 of one with bursts 0 and 1 of the next.
#[test]
fn neighbouring_blocks_share_bursts_like_c() {
    let mut compared = 0;
    for record in records() {
        let Record::FacchOffsets { data, bursts } = record else {
            continue;
        };
        let l2 = data.as_slice().try_into().unwrap();
        let mut rust = vec![0u8; bursts.len()];
        for block in 0..3 {
            let start = 4 * TCH_BURST_BITS * block;
            let window = &mut rust[start..start + TCH_HR_BURSTS_BITS];
            tch_hr_facch_encode(window.try_into().unwrap(), l2);
        }
        assert_eq!(rust, bursts);
        let soft: Vec<i8> = rust
            .iter()
            .map(|bit| if *bit == 0 { 127 } else { -127 })
            .collect();
        for block in 0..3 {
            let start = 4 * TCH_BURST_BITS * block;
            let window = soft[start..start + TCH_HR_BURSTS_BITS].try_into().unwrap();
            let decoded = tch_hr_facch_decode(window).unwrap();
            assert_eq!(decoded.data.as_ref().map(|l2| &l2[..]), Some(&data[..]));
            assert_eq!((decoded.bit_errors, decoded.total_bits), (0, 456));
        }
        compared += 1;
    }
    assert_eq!(compared, 3);
}

/// Speech blocks two bursts apart share bursts 2 and 3 of one with bursts 0 and 1 of
/// the next, and each decodes from its own half.
#[test]
fn neighbouring_speech_blocks_share_bursts() {
    let frames: [[u8; GSM_HR_BYTES]; 3] =
        std::array::from_fn(|n| std::array::from_fn(|i| (17 * i + 91 * n) as u8));
    // The last block's window reaches burst 10, though speech uses only its first four.
    let mut bursts = vec![0u8; 10 * TCH_BURST_BITS];
    for (block, frame) in frames.iter().enumerate() {
        let start = 2 * TCH_BURST_BITS * block;
        let window = &mut bursts[start..start + TCH_HR_BURSTS_BITS];
        tch_hr_encode(window.try_into().unwrap(), Some(&TchHrFrame::Hr(*frame)));
    }
    let soft: Vec<i8> = bursts
        .iter()
        .map(|bit| if *bit == 0 { 127 } else { -127 })
        .collect();
    for (block, frame) in frames.iter().enumerate() {
        let start = 2 * TCH_BURST_BITS * block;
        let window = soft[start..start + TCH_HR_BURSTS_BITS].try_into().unwrap();
        let decoded = tch_hr_decode(window, block % 2 == 0);
        assert_eq!(decoded.frame, Some(TchHrFrame::Hr(*frame)));
        assert!(!decoded.flags_stolen);
        assert_eq!((decoded.bit_errors, decoded.total_bits), (0, 211));
    }
}

/// A FACCH/H replaces two speech blocks. The second can't start a FACCH/H, so it
/// decodes as speech, and its stealing flags show it was stolen.
#[test]
fn both_blocks_a_facch_replaces_have_their_flags_stolen() {
    let l2: [u8; 23] = std::array::from_fn(|i| (29 * i + 7) as u8);
    let mut bursts = vec![0u8; 8 * TCH_BURST_BITS];
    let facch: &mut [u8; TCH_HR_BURSTS_BITS] =
        (&mut bursts[..TCH_HR_BURSTS_BITS]).try_into().unwrap();
    tch_hr_encode(facch, Some(&TchHrFrame::Facch(l2)));
    let soft: Vec<i8> = bursts
        .iter()
        .map(|bit| if *bit == 0 { 127 } else { -127 })
        .collect();

    let first = tch_hr_decode(soft[..TCH_HR_BURSTS_BITS].try_into().unwrap(), true);
    assert_eq!(first.frame, Some(TchHrFrame::Facch(l2)));
    assert!(first.stolen && first.flags_stolen);

    let start = 2 * TCH_BURST_BITS;
    let window = soft[start..start + TCH_HR_BURSTS_BITS].try_into().unwrap();
    let second = tch_hr_decode(window, false);
    assert!(!second.stolen);
    assert!(second.flags_stolen);
    assert!(matches!(second.frame, None | Some(TchHrFrame::Hr(_))));
}

/// C's `sbit_t` stops at -127; Rust takes -128 without panicking.
#[test]
fn minimum_soft_bits_decode_without_panicking() {
    let bursts = [-128; TCH_HR_BURSTS_BITS];
    assert!(tch_hr_decode(&bursts, true).stolen);
    let speech = tch_hr_decode(&bursts, false);
    assert!(!speech.stolen && speech.flags_stolen);
    assert!(tch_hr_facch_decode(&bursts).is_some());
}

#[test]
fn corrupted_fixtures_are_rejected() {
    gsm0503_tch_hr_fixture::check_corruptions(FIXTURE);
}

//! RACH and SCH coding against C.

use crate::gsm0503_rach_sch_fixture::{self, FILL, Record, UPSTREAM_RACH};
use osmocore_rs::coding::gsm0503::*;

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0503/rach_sch_vectors.ndjson");

fn records() -> Vec<Record> {
    gsm0503_rach_sch_fixture::validate(FIXTURE)
}

fn format(is_11bit: bool) -> RachFormat {
    if is_11bit {
        RachFormat::Bits11
    } else {
        RachFormat::Bits8
    }
}

#[test]
fn rach_encoding_matches_c() {
    let (mut compared, mut rejected) = (0, 0);
    for record in records() {
        let Record::RachEncode {
            case,
            ra,
            bsic,
            is_11bit,
            burst,
            ..
        } = record
        else {
            continue;
        };
        let format = format(is_11bit);
        // C keeps only the low bits of an RA or BSIC that is too large. Rust rejects them.
        let Some(bsic) = Bsic::new(bsic) else {
            assert_eq!(case, "bsic_out_of_range");
            rejected += 1;
            continue;
        };
        let Some(rust) = rach_encode(ra, format, bsic) else {
            assert_eq!(case, "ra_out_of_range");
            assert!(ra > format.max_ra());
            rejected += 1;
            continue;
        };
        assert_eq!(rust, burst[..RACH_BURST_BITS], "{case} {ra} {bsic:?}");
        compared += 1;
    }
    assert_eq!((compared, rejected), (UPSTREAM_RACH + 128 + 10, 12));
}

#[test]
fn rach_decoding_matches_c() {
    let (mut compared, mut rejected) = (0, 0);
    for record in records() {
        let Record::RachDecode {
            case,
            bsic,
            is_11bit,
            input,
            rc,
            ra,
            n_errors,
            n_bits_total,
        } = record
        else {
            continue;
        };
        let Some(bsic) = Bsic::new(bsic) else {
            assert!(case.ends_with("bsic_out_of_range"), "{case}");
            rejected += 1;
            continue;
        };
        let rust = rach_decode(input.as_slice().try_into().unwrap(), format(is_11bit), bsic);
        let expected = (rc == 0).then_some(ra);
        assert_eq!(rust.ra, expected, "{case}");
        assert_eq!(i64::from(rust.bit_errors), i64::from(n_errors), "{case}");
        assert_eq!(
            i64::from(rust.total_bits),
            i64::from(n_bits_total),
            "{case}"
        );
        compared += 1;
    }
    assert_eq!((compared, rejected), (UPSTREAM_RACH + 6 + 294, 20));
}

#[test]
fn sch_encoding_matches_c() {
    let mut compared = 0;
    for record in records() {
        if let Record::SchEncode {
            case, info, burst, ..
        } = record
        {
            let rust = sch_encode(info.as_slice().try_into().unwrap());
            assert_eq!(rust, burst[..SCH_BURST_BITS], "{case}");
            compared += 1;
        }
    }
    assert_eq!(compared, 3 + 41 + 5);
}

#[test]
fn sch_decoding_matches_c() {
    let mut compared = 0;
    for record in records() {
        if let Record::SchDecode {
            case,
            input,
            rc,
            info,
        } = record
        {
            let rust = sch_decode(input.as_slice().try_into().unwrap());
            // C writes only bit 0 of the last byte and leaves the others as they were.
            // Rust returns them as 0.
            let expected = (rc == 0).then(|| [info[0], info[1], info[2], info[3] & 1]);
            assert_eq!(rust, expected, "{case}");
            if rc == 0 {
                assert_eq!(info[3] & 0xfe, FILL & 0xfe, "{case}");
            }
            compared += 1;
        }
    }
    assert_eq!(compared, 3 + 110);
}

#[test]
fn rach_sch_fixture_rejects_corruption() {
    gsm0503_rach_sch_fixture::check_corruptions(FIXTURE);
}

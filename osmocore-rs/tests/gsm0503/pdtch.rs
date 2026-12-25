//! PDTCH CS-1 to CS-4 coding against C.

use crate::gsm0503_pdtch_fixture::{self, FILL, GUARD, Record};
use osmocore_rs::coding::gsm0503::*;

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0503/pdtch_vectors.ndjson");

fn records() -> Vec<Record> {
    gsm0503_pdtch_fixture::validate(FIXTURE)
}

/// The coded bits of a block's last byte; the rest are spare.
fn last_byte_mask(scheme: CodingScheme) -> u8 {
    match scheme.block_bits() % 8 {
        0 => 0xff,
        bits => (1u8 << bits) - 1,
    }
}

#[test]
fn coding_schemes_have_their_lengths() {
    let lengths = CodingScheme::ALL.map(CodingScheme::block_bytes);
    assert_eq!(lengths, gsm0503_pdtch_fixture::BLOCK_BYTES);
    for scheme in CodingScheme::ALL {
        assert_eq!(scheme.block_bits().div_ceil(8), scheme.block_bytes());
    }
    assert_eq!(PDTCH_BURSTS_BITS, gsm0503_pdtch_fixture::BURSTS_LEN);
}

#[test]
fn encoding_matches_c() {
    let mut compared = 0;
    for record in records() {
        let Record::Encode {
            case,
            data,
            rc,
            bursts,
            ..
        } = record
        else {
            continue;
        };
        match PdtchBlock::from_bytes(&data) {
            Ok(block) => {
                assert_eq!(block.as_bytes(), data);
                assert_eq!(rc, PDTCH_BURSTS_BITS as i32, "{case}");
                let rust = pdtch_encode(&block);
                assert_eq!(&bursts[..PDTCH_BURSTS_BITS], rust, "{case}");
                assert!(bursts[PDTCH_BURSTS_BITS..].iter().all(|b| *b == FILL));
            }
            Err(error) => {
                assert_eq!(error.0, data.len());
                assert_eq!(rc, -1, "{case}");
                assert!(bursts.iter().all(|bit| *bit == FILL), "{case}");
            }
        }
        compared += 1;
    }
    assert_eq!(compared, 1319);
}

/// C's CS-1 decoder returns the USF with its three bits reversed (LB-041).
fn cs1_usf_corrected(usf: u8) -> u8 {
    (usf & 1) << 2 | (usf & 2) | (usf >> 2 & 1)
}

#[test]
fn decoding_matches_c() {
    let mut compared = 0;
    for record in records() {
        let Record::Decode {
            case,
            input,
            rc,
            usf,
            n_errors,
            n_bits_total,
            data,
        } = record
        else {
            continue;
        };
        assert_eq!(data.len(), gsm0503_pdtch_fixture::MAX_BLOCK + GUARD);
        let decoded = pdtch_decode(input.as_slice().try_into().unwrap());
        assert_eq!(
            (decoded.bit_errors as i32, decoded.total_bits as i32),
            (n_errors, n_bits_total),
            "{case}"
        );
        let scheme = decoded.coding_scheme;
        assert_eq!(scheme == CodingScheme::Cs4, n_bits_total == 444, "{case}");
        let expected_usf = if scheme == CodingScheme::Cs1 {
            cs1_usf_corrected(usf)
        } else {
            usf
        };
        assert_eq!(decoded.usf, expected_usf, "{case}");
        match decoded.block {
            None => {
                assert_eq!(rc, -1, "{case}");
                assert!(data.iter().all(|byte| *byte == FILL), "{case}");
            }
            Some(block) => {
                let rust = block.as_bytes();
                assert_eq!(rc, rust.len() as i32, "{case}");
                assert_eq!(block.coding_scheme(), scheme, "{case}");
                // C leaves the spare bits of the last byte as they were; Rust clears them.
                let last = rust.len() - 1;
                let mask = last_byte_mask(scheme);
                assert_eq!(&data[..last], &rust[..last], "{case}");
                assert_eq!(data[last] & mask, rust[last], "{case}");
                assert_eq!(data[last] & !mask, FILL & !mask, "{case}");
                assert!(data[rust.len()..].iter().all(|byte| *byte == FILL));
                assert_eq!(decoded.usf, block.usf(), "{case}");
            }
        }
        compared += 1;
    }
    assert_eq!(compared, 459);
}

/// A block decodes back with its USF for every coding scheme, CS-1 included.
#[test]
fn every_usf_round_trips() {
    for scheme in CodingScheme::ALL {
        for usf in 0..8u8 {
            let mut data = [0x5au8; 54];
            data[0] = (data[0] & !7) | usf;
            let len = scheme.block_bytes();
            data[len - 1] &= last_byte_mask(scheme);
            let block = PdtchBlock::from_bytes(&data[..len]).unwrap();
            let soft = pdtch_encode(&block).map(|bit| if bit == 0 { 127 } else { -127 });
            let decoded = pdtch_decode(&soft);
            assert_eq!(decoded.block, Some(block));
            assert_eq!((decoded.usf, decoded.coding_scheme), (usf, scheme));
        }
    }
}

/// C's `sbit_t` stops at -127; Rust takes -128 without panicking.
#[test]
fn minimum_soft_bits_decode_without_panicking() {
    let decoded = pdtch_decode(&[-128; PDTCH_BURSTS_BITS]);
    assert_eq!(decoded.coding_scheme, CodingScheme::Cs1);
}

#[test]
fn corrupted_fixtures_are_rejected() {
    gsm0503_pdtch_fixture::check_corruptions(FIXTURE);
}

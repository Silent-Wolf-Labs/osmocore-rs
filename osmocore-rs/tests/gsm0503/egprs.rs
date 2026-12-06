//! EGPRS PDTCH MCS-1 to MCS-9 against C.
//!
//! Three C bugs give some expected values from 3GPP TS 45.003 instead:
//!
//! - LB-047: C sends the MCS-5 to MCS-9 USF code word of the USF with its bits
//!   reversed. Rust's bursts for USF u are C's for the reversed USF, which the records of
//!   each USF for one block give; elsewhere the USF positions are compared only when the
//!   USF reads the same both ways.
//! - LB-048: C's MCS-1 P1 puncturing sends C(71) and leaves out C(73), the other way
//!   round from the specification. Two coded bits in a row are C(71) and C(72) in C and
//!   C(72) and C(73) in Rust, so the bursts differ in those two positions at most. The harness codes uplink inputs as the specification
//!   does, so C counts bit errors in a clean MCS-1 P1 block; Rust counts none.
//! - LB-049: C counts the whole mother code as `n_bits_total`, bits never sent
//!   included. Rust counts the bits sent.

use std::collections::{BTreeMap, BTreeSet};

use crate::gsm0503_egprs_fixture::{
    self, EFAULT, EINVAL, EIO, ENOTSUP, EOVERFLOW, FILL, MCS, PSK_LEN, Record, downlink_mcs,
    uplink_mcs,
};
use osmocore_rs::coding::gsm0503::*;

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0503/egprs_vectors.ndjson");

fn records() -> Vec<Record> {
    gsm0503_egprs_fixture::validate(FIXTURE)
}

fn mcs(number: usize) -> Mcs {
    Mcs::ALL[number - 1]
}

fn reversed(usf: u8) -> u8 {
    (usf & 1) << 2 | (usf & 2) | usf >> 2 & 1
}

/// The CPS value of a valid downlink block: 3GPP TS 44.060 10.3a.3.
fn downlink_cps(data: &[u8]) -> u8 {
    let (start, width) = match downlink_mcs(data.len()).unwrap() {
        1..=4 => (25, 4),
        5 | 6 => (25, 3),
        _ => (35, 5),
    };
    (0..width).fold(0, |value, offset| {
        let bit = start + offset;
        value | (data[bit / 8] >> (bit % 8) & 1) << offset
    })
}

/// The burst positions of the USF code word: those that differ between the records of
/// each USF for one block.
fn usf_positions(records: &[Record]) -> BTreeMap<usize, BTreeSet<usize>> {
    let mut positions = BTreeMap::<usize, BTreeSet<usize>>::new();
    let mut first = BTreeMap::<usize, &[u8]>::new();
    for record in records {
        if let Record::Encode {
            case, data, bursts, ..
        } = record
            && case.starts_with("usf_")
        {
            let number = downlink_mcs(data.len()).unwrap();
            let len = mcs(number).bursts_bits();
            let first = first.entry(number).or_insert(&bursts[..len]);
            let changed = first.iter().zip(&bursts[..len]).enumerate();
            positions
                .entry(number)
                .or_default()
                .extend(changed.filter(|(_, (a, b))| a != b).map(|(index, _)| index));
        }
    }
    positions
}

#[test]
fn egprs_fixture_has_the_recorded_c_observations() {
    let total: usize = gsm0503_egprs_fixture::SECTIONS
        .iter()
        .map(|(_, count)| count)
        .sum();
    assert_eq!(records().len(), total);
}

#[test]
fn egprs_fixture_rejects_corruption() {
    gsm0503_egprs_fixture::check_corruptions(FIXTURE);
}

#[test]
fn usf_code_words_take_their_specified_positions() {
    let positions = usf_positions(&records());
    for number in 1..=9 {
        let expected = if number <= 4 { 12 } else { 36 };
        assert_eq!(positions[&number].len(), expected, "MCS-{number}");
    }
}

#[test]
fn encodes_match_c() {
    let records = records();
    let usf_positions = usf_positions(&records);
    // C's bursts for the blocks recorded with each USF.
    let by_block: BTreeMap<&[u8], &[u8]> = records
        .iter()
        .filter_map(|record| match record {
            Record::Encode {
                case,
                data,
                rc,
                bursts,
            } if case.starts_with("usf_") => {
                Some((&data[..], &bursts[..usize::try_from(*rc).unwrap()]))
            }
            _ => None,
        })
        .collect();
    let (mut exact, mut corrected, mut mcs1_p1_blocks, mut refused) = (0, 0, 0, 0);
    let mut mcs1_p1 = BTreeSet::new();
    for record in &records {
        let Record::Encode {
            case,
            data,
            rc,
            bursts,
        } = record
        else {
            continue;
        };
        let block = EgprsDownlinkBlock::from_bytes(data);
        if *rc == -1 {
            let error = block.expect_err(case);
            match downlink_mcs(data.len()) {
                None => assert_eq!(error, EgprsBlockError::Length { actual: data.len() }),
                Some(number) => assert!(
                    matches!(error, EgprsBlockError::Cps { mcs: m, .. } if m == mcs(number)),
                    "{case}: {error:?}"
                ),
            }
            refused += 1;
            continue;
        }
        let block = block.unwrap_or_else(|error| panic!("{case}: {error}"));
        let number = downlink_mcs(data.len()).unwrap();
        assert_eq!(block.mcs(), mcs(number));
        let encoded = pdtch_egprs_encode(&block);
        let actual = encoded.as_slice();
        let len = usize::try_from(*rc).unwrap();
        assert_eq!(actual.len(), len, "{case}");
        assert_eq!(encoded.mcs(), block.mcs());
        let mut expected = bursts[..len].to_vec();
        let usf = block.usf();
        let mut masked = BTreeSet::new();
        if number >= 5 && reversed(usf) != usf {
            let mut reversed_data = data.clone();
            reversed_data[0] = data[0] & !7 | reversed(usf);
            match by_block.get(&reversed_data[..]) {
                Some(bursts) => expected = bursts.to_vec(),
                None => masked.extend(usf_positions[&number].iter().copied()),
            }
        }
        let differing: Vec<usize> = (0..len)
            .filter(|index| actual[*index] != expected[*index] && !masked.contains(index))
            .collect();
        if number == 1 && downlink_cps(data) == 11 {
            mcs1_p1.extend(differing);
            mcs1_p1_blocks += 1;
        } else {
            assert!(differing.is_empty(), "{case}: differs at {differing:?}");
            if expected[..] == bursts[..len] {
                exact += 1;
            } else {
                corrected += 1;
            }
        }
    }
    // MCS-1 P1 differs in two positions at most: two coded bits in a row, which are
    // C(71) and C(72) in C and C(72) and C(73) in Rust.
    assert_eq!(mcs1_p1.len(), 2, "{mcs1_p1:?}");
    // Corrected: the 20 MCS-5 to MCS-9 records of USFs 1, 3, 4 and 6.
    assert_eq!(
        (exact, corrected, mcs1_p1_blocks, refused),
        (262, 20, 43, 143)
    );
}

/// The MCS a decode record's case names, for failed data blocks.
fn named_mcs(case: &str) -> Option<usize> {
    let number = case.strip_prefix("mcs")?.split('_').next()?;
    number.parse().ok()
}

/// Rust's `total_bits` for C's `n_bits_total`: the bits sent of each data block counted.
fn sent_bits(number: usize, c_total: i32) -> u32 {
    let (_, _, mother, sent) = MCS[number - 1];
    assert_eq!(c_total % mother, 0);
    u32::try_from(c_total / mother * sent).unwrap()
}

#[test]
fn decodes_match_c() {
    let mut outcomes = BTreeMap::<&str, usize>::new();
    for record in records() {
        let Record::Decode {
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
        let decoded = pdtch_egprs_decode(&input);
        let outcome = match rc {
            EOVERFLOW => {
                assert_eq!(
                    decoded,
                    Err(EgprsDecodeError::Length {
                        actual: input.len()
                    })
                );
                "length"
            }
            EIO => {
                // A header that fails, or a type 1 CPS value past C's table.
                match decoded {
                    Err(EgprsDecodeError::Header) => "header",
                    Err(EgprsDecodeError::Cps { cps: 29..=31 }) if input.len() == PSK_LEN => "cps",
                    other => panic!("{case}: {other:?}"),
                }
            }
            ENOTSUP => {
                assert_eq!(decoded, Err(EgprsDecodeError::Cps { cps: 15 }), "{case}");
                "cps"
            }
            EINVAL => {
                assert!(
                    matches!(decoded, Err(EgprsDecodeError::Cps { cps: 3 | 7 })),
                    "{case}: {decoded:?}"
                );
                "cps"
            }
            EFAULT => {
                let number = named_mcs(&case).expect("failed data blocks are named");
                let decoded = decoded.unwrap_or_else(|error| panic!("{case}: {error}"));
                assert_eq!(decoded.mcs, mcs(number), "{case}");
                assert_eq!(decoded.block, None, "{case}");
                assert_eq!(decoded.bit_errors, n_errors as u32, "{case}");
                assert_eq!(
                    decoded.total_bits,
                    sent_bits(number, n_bits_total),
                    "{case}"
                );
                "data"
            }
            rc => {
                let number = uplink_mcs(rc).unwrap();
                let decoded = decoded.unwrap_or_else(|error| panic!("{case}: {error}"));
                assert_eq!(decoded.mcs, mcs(number), "{case}");
                let block = decoded.block.as_ref().expect(&case);
                let len = mcs(number).uplink_bytes();
                assert_eq!(block.len(), len);
                // C leaves the spare bits of the last byte alone; Rust clears them.
                let header = [31, 31, 31, 31, 37, 37, 46, 46, 46][number - 1];
                let (_, _, mother, sent) = MCS[number - 1];
                let blocks = if number >= 7 { 2 } else { 1 };
                let data_bits = (mother / 3 - 18) as usize * blocks;
                let used = (header + data_bits) % 8;
                let spare = 0xffu8 << used;
                assert_eq!(block[..len - 1], data[..len - 1], "{case}");
                assert_eq!(block[len - 1] & !spare, data[len - 1] & !spare, "{case}");
                assert_eq!(block[len - 1] & spare, 0, "{case}");
                assert_eq!(data[len - 1] & spare, FILL & spare, "{case}");
                if case == "cps_type3_11" {
                    // A clean block coded as the specification does: C misreads two bits.
                    assert_eq!(n_errors, 2);
                    assert_eq!(decoded.bit_errors, 0);
                } else {
                    assert_eq!(decoded.bit_errors, n_errors as u32, "{case}");
                }
                assert_eq!(decoded.total_bits, blocks as u32 * sent as u32, "{case}");
                assert_eq!(decoded.total_bits, sent_bits(number, n_bits_total));
                "block"
            }
        };
        *outcomes.entry(outcome).or_default() += 1;
    }
    let expected = [
        ("block", 154),
        ("cps", 6),
        ("data", 79),
        ("header", 81),
        ("length", 8),
    ];
    assert_eq!(outcomes, BTreeMap::from(expected));
}

#[test]
fn upstream_block_encodes_and_fails_the_uplink_decoder() {
    let records = records();
    let [
        Record::Encode {
            data, rc, bursts, ..
        },
        Record::Decode { input, .. },
    ] = &records[..2]
    else {
        panic!("the upstream replay comes first");
    };
    let block = EgprsDownlinkBlock::from_bytes(data).unwrap();
    assert_eq!((block.mcs(), block.usf()), (Mcs::Mcs1, 7));
    let encoded = pdtch_egprs_encode(&block);
    let len = usize::try_from(*rc).unwrap();
    // MCS-1 P1: C(71) and C(73) differ where the coded bits do (LB-048).
    let differing = (0..len)
        .filter(|index| encoded.as_slice()[*index] != bursts[*index])
        .count();
    assert!(differing <= 2, "{differing}");
    assert_eq!(pdtch_egprs_decode(input), Err(EgprsDecodeError::Header));
}

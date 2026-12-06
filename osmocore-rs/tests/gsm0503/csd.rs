//! Circuit switched data channels against C.
//!
//! C's encoders for the channels interleaved over 22 bursts OR a block into the bursts
//! they are given; Rust writes the block's positions (TD-005). Where the bursts already
//! held ones there, the expected bursts come from C's encode of the same data into
//! cleared bursts, recorded just before.

use crate::gsm0503_csd_fixture::{
    self, BURST_BITS, BURST_DATA_BITS, CODED_LEN, Channel, FILL, GUARD, Record,
};
use osmocore_rs::coding::gsm0503::*;

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0503/csd_vectors.ndjson");

fn records() -> Vec<Record> {
    gsm0503_csd_fixture::validate(FIXTURE)
}

fn rate(channel: &Channel) -> Option<CsdRate> {
    match channel.name {
        "tch_f144" => Some(CsdRate::TchF144),
        "tch_f96" => Some(CsdRate::TchF96),
        "tch_f48" => Some(CsdRate::TchF48),
        "tch_h48" => Some(CsdRate::TchH48),
        "tch_h24" => Some(CsdRate::TchH24),
        "tch_f24" => None,
        other => panic!("unexpected channel {other}"),
    }
}

/// Encodes a block into `bursts`, which start at the block's first burst.
fn encode(channel: &Channel, bursts: &mut [u8], data: &[u8]) {
    match rate(channel) {
        Some(rate) => tch_csd_encode(
            (&mut bursts[..TCH_CSD_BURSTS_BITS]).try_into().unwrap(),
            &CsdFrame::new(rate, data).unwrap(),
        ),
        None => tch_f24_encode(
            (&mut bursts[..TCH_FR_BURSTS_BITS]).try_into().unwrap(),
            data.try_into().unwrap(),
        )
        .unwrap(),
    }
}

/// Decodes a block: its bits and counts.
fn decode(channel: &Channel, input: &[i8]) -> (Vec<u8>, u32, u32) {
    match rate(channel) {
        Some(rate) => {
            let decoded = tch_csd_decode(input.try_into().unwrap(), rate);
            assert_eq!(decoded.frame.rate(), rate);
            let bits = decoded.frame.bits().to_vec();
            (bits, decoded.bit_errors, decoded.total_bits)
        }
        None => {
            let decoded = tch_f24_decode(input.try_into().unwrap());
            (
                decoded.data.to_vec(),
                decoded.bit_errors,
                decoded.total_bits,
            )
        }
    }
}

fn facch_encode(channel: &Channel, bursts: &mut [u8], l2: &[u8]) {
    let l2 = l2.try_into().unwrap();
    if channel.half_rate {
        tch_hr_facch_encode((&mut bursts[..TCH_HR_BURSTS_BITS]).try_into().unwrap(), l2);
    } else {
        tch_fr_facch_encode((&mut bursts[..TCH_FR_BURSTS_BITS]).try_into().unwrap(), l2);
    }
}

fn facch_decode(channel: &Channel, input: &[i8]) -> Option<XcchDecoded> {
    if channel.half_rate {
        tch_hr_facch_decode(input.try_into().unwrap())
    } else {
        tch_fr_facch_decode(input.try_into().unwrap())
    }
}

/// Where each coded bit goes in the 22 bursts and which flag guards it, from C's
/// interleaving of each coded bit's position and TS 45.003 3.1.4's burst mapping.
fn csd_positions(records: &[Record]) -> Vec<(usize, usize)> {
    let output = |name: &str| {
        records
            .iter()
            .find_map(|record| match record {
                Record::Interleave {
                    inverse: false,
                    case,
                    output,
                    ..
                } if case == name => Some(output.clone()),
                _ => None,
            })
            .unwrap()
    };
    let (low, high) = (output("position_low"), output("position_high"));
    let mut positions = vec![None; CODED_LEN];
    for index in 0..gsm0503_csd_fixture::INTERLEAVED_LEN {
        if high[index] == FILL {
            continue;
        }
        let k = usize::from(low[index]) | usize::from(high[index]) << 8;
        let (burst, j) = (index / BURST_DATA_BITS, index % BURST_DATA_BITS);
        let start = burst * BURST_BITS;
        let position = start + if j < 57 { j } else { j + 2 };
        let flag = start + if j % 2 == 0 { 58 } else { 57 };
        assert!(positions[k].replace((position, flag)).is_none());
    }
    positions.into_iter().map(Option::unwrap).collect()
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
            let rust = tch_f96_deinterleave(input.as_slice().try_into().unwrap());
            assert_eq!(&output[..CODED_LEN], rust, "{case}");
        } else {
            let mut rust = [FILL; TCH_CSD_INTERLEAVED_BITS];
            tch_f96_interleave(input.as_slice().try_into().unwrap(), &mut rust);
            assert_eq!(&output[..rust.len()], rust, "{case}");
        }
        assert!(output[output.len() - GUARD..].iter().all(|b| *b == FILL));
        compared += 1;
    }
    assert_eq!(compared, 6);
}

#[test]
fn every_data_bit_encodes_as_in_c() {
    let mut compared = 0;
    for record in records() {
        let Record::EncodeBit {
            channel, bit, ones, ..
        } = record
        else {
            continue;
        };
        let mut data = vec![0; channel.bits];
        data[bit] = 1;
        let mut bursts = vec![0; channel.window()];
        encode(&channel, &mut bursts, &data);
        let rust: Vec<usize> = (0..bursts.len()).filter(|i| bursts[*i] != 0).collect();
        assert_eq!(rust, ones, "{} bit {bit}", channel.name);
        compared += 1;
    }
    assert_eq!(compared, 1106);
}

#[test]
fn encode_into_held_bursts_matches_c() {
    let records = records();
    let positions = csd_positions(&records);
    let mut cleared: Option<Vec<u8>> = None;
    let (mut compared, mut corrected) = (0, 0);
    for record in &records {
        let Record::Encode {
            channel,
            case,
            data,
            before,
            bursts,
            ..
        } = record
        else {
            continue;
        };
        let window = channel.window();
        let c = &bursts[..window];
        assert!(bursts[window..].iter().all(|b| *b == FILL), "{case}");
        let mut rust = before.clone();
        encode(channel, &mut rust, data);
        if case == "zero" {
            cleared = Some(c.to_vec());
        }
        if channel.bursts == 22 && rust != c {
            // C ORs the block in; Rust writes it. Both leave stolen halves alone.
            let cleared = cleared.as_ref().unwrap();
            let mut expected = before.clone();
            let mut or = before.clone();
            for &(position, flag) in &positions {
                if before[flag] == 0 {
                    expected[position] = cleared[position];
                    or[position] |= cleared[position];
                }
            }
            assert_eq!(c, or, "{} {case}", channel.name);
            assert_eq!(rust, expected, "{} {case}", channel.name);
            corrected += 1;
        } else {
            assert_eq!(rust, c, "{} {case}", channel.name);
        }
        compared += 1;
    }
    assert_eq!((compared, corrected), (84, 30));
}

#[test]
fn streams_match_c() {
    let mut compared = 0;
    for record in records() {
        match record {
            Record::Stream {
                channel,
                case,
                facch_block,
                facch_first,
                l2,
                data,
                bursts,
            } => {
                let mut rust = vec![0; bursts.len()];
                for (n, block) in data.chunks(channel.bits).enumerate() {
                    let start = 4 * n * BURST_BITS;
                    let facch = facch_block == Some(n);
                    if facch && facch_first {
                        facch_encode(&channel, &mut rust[start..], &l2);
                    }
                    encode(&channel, &mut rust[start..], block);
                    if facch && !facch_first {
                        facch_encode(&channel, &mut rust[start..], &l2);
                    }
                }
                assert_eq!(rust, bursts, "{} {case}", channel.name);
            }
            Record::UpstreamStream {
                channel,
                facch,
                bursts,
            } => {
                // Upstream's test_csd: three patterns, then FACCH after the second.
                let mut rust = vec![0; bursts.len()];
                for (i, pattern) in [0x00u8, 0xaa, 0xff].into_iter().enumerate() {
                    let data: Vec<u8> = (0..channel.bits)
                        .map(|j| (pattern >> (j % 8)) & 1)
                        .collect();
                    encode(&channel, &mut rust[4 * i * BURST_BITS..], &data);
                    if facch && i == 1 {
                        facch_encode(&channel, &mut rust[4 * BURST_BITS..], &[0x2b; 23]);
                    }
                }
                assert_eq!(rust, bursts, "{} upstream", channel.name);
            }
            _ => continue,
        }
        compared += 1;
    }
    assert_eq!(compared, 30);
}

#[test]
fn decode_matches_c() {
    let mut compared = 0;
    for record in records() {
        let Record::Decode {
            channel,
            case,
            input,
            n_errors,
            n_bits_total,
            data,
            ..
        } = record
        else {
            continue;
        };
        let (bits, errors, total) = decode(&channel, &input);
        assert_eq!(bits, data[..channel.bits], "{} {case}", channel.name);
        assert_eq!(
            (errors as i32, total as i32),
            (n_errors, n_bits_total),
            "{} {case}",
            channel.name
        );
        compared += 1;
    }
    assert_eq!(compared, 309);
}

#[test]
fn facch_in_a_data_stream_decodes_as_in_c() {
    let mut compared = 0;
    for record in records() {
        let Record::FacchDecode {
            channel,
            case,
            input,
            rc,
            n_errors,
            n_bits_total,
            l2,
        } = record
        else {
            continue;
        };
        let rust = facch_decode(&channel, &input);
        let c = (rc == 23).then(|| <[u8; 23]>::try_from(&l2[..23]).unwrap());
        match rust {
            Some(decoded) => {
                assert_eq!(decoded.data, c, "{} {case}", channel.name);
                assert_eq!(
                    (decoded.bit_errors as i32, decoded.total_bits as i32),
                    (n_errors, n_bits_total),
                    "{} {case}",
                    channel.name
                );
            }
            None => assert_eq!((rc, n_bits_total), (-1, -1), "{} {case}", channel.name),
        }
        compared += 1;
    }
    assert_eq!(compared, 18);
}

/// TS 45.003 3.3.3 and 3.8.3 list the coded bits TCH/F9.6 and TCH/F14.4 don't send.
#[test]
fn puncturing_follows_the_specification() {
    let punctured = |code: Gsm0503Code| {
        let mut bits: Vec<i32> = code.code().spec().puncture.clone().unwrap();
        bits.retain(|bit| *bit >= 0);
        bits
    };
    let f96: Vec<i32> = (0..32).map(|j| 11 + 15 * j).collect();
    let mut f144: Vec<i32> = (0..32)
        .flat_map(|j| [1, 6, 11, 15].map(|offset| 18 * j + offset))
        .chain([577, 582, 584, 587])
        .collect();
    f144.sort_unstable();
    assert_eq!(punctured(Gsm0503Code::TchF96), f96);
    assert_eq!(punctured(Gsm0503Code::TchF144), f144);
}

#[test]
fn data_must_be_whole_blocks_of_bits() {
    for rate in CsdRate::ALL {
        let bits = vec![1; rate.data_bits()];
        assert_eq!(CsdFrame::new(rate, &bits).unwrap().bits(), bits);
        assert_eq!(
            CsdFrame::new(rate, &bits[1..]),
            Err(CsdDataError::Length {
                expected: rate.data_bits(),
                actual: rate.data_bits() - 1
            })
        );
        let mut wrong = bits.clone();
        wrong[7] = 2;
        assert_eq!(
            CsdFrame::new(rate, &wrong),
            Err(CsdDataError::NotABit { index: 7 })
        );
    }
    let mut data = [0; TCH_F24_DATA_BITS];
    data[71] = 0xff;
    let mut bursts = [FILL; TCH_FR_BURSTS_BITS];
    assert_eq!(
        tch_f24_encode(&mut bursts, &data),
        Err(CsdDataError::NotABit { index: 71 })
    );
    assert!(bursts.iter().all(|bit| *bit == FILL));
}

/// Rust writes a block's positions, so a window that held other bits needs no clearing,
/// and a FACCH's stolen halves stay as they were.
#[test]
fn encode_writes_the_block_whatever_the_bursts_held() {
    let bits: Vec<u8> = (0..240).map(|i| (i * 7 % 5 == 0) as u8).collect();
    let frame = CsdFrame::new(CsdRate::TchF96, &bits).unwrap();
    let mut clear = [0u8; TCH_CSD_BURSTS_BITS];
    tch_csd_encode(&mut clear, &frame);
    let mut held = [1u8; TCH_CSD_BURSTS_BITS];
    for burst in 0..TCH_CSD_BURSTS {
        held[burst * BURST_BITS + 57] = 0;
        held[burst * BURST_BITS + 58] = 0;
    }
    tch_csd_encode(&mut held, &frame);
    let soft = held.map(|bit| if bit == 0 { 127i8 } else { -127 });
    let soft_clear = clear.map(|bit| if bit == 0 { 127i8 } else { -127 });
    assert_eq!(
        tch_csd_decode(&soft, CsdRate::TchF96),
        tch_csd_decode(&soft_clear, CsdRate::TchF96)
    );
}

#[test]
fn fixture_rejects_corruption() {
    gsm0503_csd_fixture::check_corruptions(FIXTURE);
}

//! TCH/AHS (AMR half rate) coding and TCH/AHS DTX detection against C.
//!
//! Where C ignores the in-band data of DTX blocks (LB-042 and LB-043) or misses INH
//! blocks (LB-046), the expected values come from what the harness built into the block,
//! recorded as an input. Where C leaves out a FACCH/H stealing flag (LB-045), the
//! expected decision sums all eight.

use crate::gsm0503_tch_ahs_fixture::{
    self, BLOCK_LEN, BURST_BITS, FILL, GUARD, Record, UNKNOWN_MODE_BITS,
};
use osmocore_rs::coding::gsm0503::*;

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0503/tch_ahs_vectors.ndjson");
const HL: usize = 57;
const HU: usize = 58;

fn records() -> Vec<Record> {
    gsm0503_tch_ahs_fixture::validate(FIXTURE)
}

fn id(value: u8) -> AmrCodecId {
    AmrCodecId::new(value).unwrap()
}

/// The modes of a C `codec` array, or `None` if one isn't an AMR mode.
fn modes(codec: &[u8]) -> Option<Vec<AmrMode>> {
    codec
        .iter()
        .map(|mode| AmrMode::from_index(*mode))
        .collect()
}

/// What C's arguments ask Rust to encode, or `None` where Rust's types can't express
/// them: in-band data above 3, a frame type outside the codec set, a codec that isn't an
/// AMR mode or a length that isn't the mode's.
fn block(
    len: i32,
    data: &[u8],
    codec_mode_req: bool,
    codec: &[u8],
    ft: u8,
    cmr: u8,
) -> Option<(TchAhsBlock, AmrCodecId)> {
    if len == 23 {
        return Some((TchAhsBlock::Facch(data.try_into().unwrap()), id(0)));
    }
    let in_band = AmrCodecId::new(if codec_mode_req { cmr } else { ft })?;
    let mode = AmrMode::from_index(*codec.get(usize::from(ft))?)?;
    let block = if len == 0 {
        TchAhsBlock::BadFrame(mode)
    } else {
        TchAhsBlock::Speech(AmrFrame::new(mode, data)?)
    };
    Some((block, in_band))
}

#[test]
fn tables_match_c() {
    let mut compared = 0;
    for record in records() {
        let Record::Table { name, values } = record else {
            continue;
        };
        let expected: Vec<i16> = TCH_AHS_IN_BAND
            .iter()
            .flatten()
            .map(|bit| match (name.as_str(), bit) {
                ("gsm0503_ahs_ic_ubit", _) => i16::from(*bit),
                (_, 0) => 127,
                _ => -127,
            })
            .collect();
        assert_eq!(values, expected, "{name}");
        compared += 1;
    }
    assert_eq!(compared, 2);
}

#[test]
fn encode_matches_c() {
    let (mut compared, mut rejected, mut full_rate) = (0, 0, 0);
    for record in records() {
        let Record::Encode {
            case,
            len,
            data,
            codec_mode_req,
            codec,
            ft,
            cmr,
            rc,
            bursts,
        } = record
        else {
            continue;
        };
        let Some((block, in_band)) = block(len, &data, codec_mode_req, &codec, ft, cmr) else {
            assert_eq!(rc, -1, "{case}: Rust can't express a call C accepts");
            rejected += 1;
            continue;
        };
        let mut rust = [FILL; TCH_HR_BURSTS_BITS];
        match tch_ahs_encode(&mut rust, &block, in_band) {
            Ok(()) => assert_eq!(rc, 0, "{case}: C rejects a block Rust encodes"),
            Err(TchAhsModeError(mode)) => {
                // TCH/AHS has no 10.2 or 12.2 kbit/s mode; neither writes anything.
                assert!(mode > AmrMode::Mr795, "{case}");
                assert_eq!(rc, -1, "{case}: C encodes a block Rust rejects");
                full_rate += 1;
            }
        }
        assert_eq!(bursts[..TCH_HR_BURSTS_BITS], rust, "{case}");
        assert_eq!(bursts.len(), TCH_HR_BURSTS_BITS + GUARD);
        compared += 1;
    }
    assert_eq!((compared, rejected, full_rate), (844, 20, 4));
}

/// What the harness built into the DTX block a decode reads.
#[derive(Clone, Copy)]
struct Source {
    frame: AmrDtxFrame,
    id: AmrCodecId,
    request_id: Option<AmrCodecId>,
    comfort_noise: Option<[u8; 35]>,
}

const SPEECH_LENGTHS: [i32; 6] = [12, 13, 15, 17, 19, 20];

/// C's result as Rust reports it, before the corrections for C's bugs.
fn c_result(record: &Record) -> (Option<TchAhsFrame>, Option<AmrCodecId>, Option<AmrCodecId>) {
    let Record::Decode {
        codec,
        codec_mode_req,
        ft_in,
        rc,
        ft,
        cmr,
        dtx,
        data,
        ..
    } = record
    else {
        unreachable!("a decode record");
    };
    let (codec_mode_req, ft_in, rc, ft, cmr, dtx) = (*codec_mode_req, *ft_in, *rc, *ft, *cmr, *dtx);
    // C writes the in-band data only for speech that decodes, SID_FIRST_P2 and ONSET.
    let written = SPEECH_LENGTHS.contains(&rc)
        || dtx.is_some_and(|dtx| {
            [AmrDtxFrame::AhsSidFirstP2, AmrDtxFrame::AhsOnset]
                .map(AmrDtxFrame::value)
                .contains(&dtx)
        });
    let cmi = (written && !codec_mode_req).then(|| id(ft));
    let cmr = (written && codec_mode_req).then(|| id(cmr));
    let frame = match rc {
        23 => Some(TchAhsFrame::Facch(data[..23].try_into().unwrap())),
        5 => {
            let bytes: [u8; AMR_SID_BYTES] = data[..5].try_into().unwrap();
            let bit = |i: usize| (bytes[i / 8] >> (7 - i % 8)) & 1;
            let mode = AmrMode::from_index(bit(36) | bit(37) << 1 | bit(38) << 2).unwrap();
            let sid = if bytes[4] & 0x10 == 0 {
                AmrSidFrame::first(mode)
            } else {
                let bits: [u8; 35] = std::array::from_fn(|i| (bytes[i / 8] >> (7 - i % 8)) & 1);
                AmrSidFrame::update(&bits, mode).unwrap()
            };
            assert_eq!(sid.as_bytes(), &bytes);
            Some(TchAhsFrame::Sid(sid))
        }
        rc if SPEECH_LENGTHS.contains(&rc) => {
            let ft = if codec_mode_req { ft_in } else { ft };
            let mode = AmrMode::from_index(codec[usize::from(ft)]).unwrap();
            let frame = AmrFrame::new(mode, &data[..rc as usize]).unwrap();
            // C writes the spare bits as 0, as `AmrFrame` keeps them.
            assert_eq!(frame.as_bytes(), &data[..rc as usize]);
            Some(TchAhsFrame::Speech(frame))
        }
        _ => None,
    };
    (frame, cmi, cmr)
}

/// C's FACCH/H decision: `hu` of bursts 0 to 3 and `hl` of bursts 2 to 4 sum below 0.
fn c_stolen(input: &[i8]) -> bool {
    let sum: i32 = (0..4)
        .map(|burst| i32::from(input[burst * BURST_BITS + HU]))
        .chain((2..5).map(|burst| i32::from(input[burst * BURST_BITS + HL])))
        .sum();
    sum < 0
}

/// The decision with all eight flags, `hl` of burst 5 included.
fn stolen(input: &[i8]) -> bool {
    let sum: i32 = (0..4)
        .map(|burst| i32::from(input[burst * BURST_BITS + HU]))
        .chain((2..6).map(|burst| i32::from(input[burst * BURST_BITS + HL])))
        .sum();
    sum < 0
}

#[test]
fn decode_matches_c() {
    let mut source: Option<Source> = None;
    // The in-band id of the last block the harness encoded, an input.
    let mut encoded: Option<AmrCodecId> = None;
    // C's results for the same bursts decoded as speech, and for the clean FACCH/H block.
    let mut as_speech = None;
    let mut facch_clean = None;
    let (mut compared, mut skipped, mut corrected) = (0, 0, 0);
    for record in records() {
        match &record {
            Record::DtxSource {
                frame,
                id: built,
                request_id,
                comfort_noise,
            } => {
                source = Some(Source {
                    frame: AmrDtxFrame::from_value(*frame).unwrap(),
                    id: id(*built),
                    request_id: request_id.map(id),
                    comfort_noise: comfort_noise.as_slice().try_into().ok(),
                });
                continue;
            }
            Record::Encode {
                case,
                codec_mode_req,
                ft,
                cmr,
                ..
            } if case.ends_with("_source") => {
                encoded = AmrCodecId::new(if *codec_mode_req { *cmr } else { *ft });
                continue;
            }
            _ => {}
        }
        let Record::Decode {
            case,
            odd,
            codec_mode_req,
            codec,
            ft_in,
            dtx_in,
            input,
            rc,
            dtx,
            n_errors,
            n_bits_total,
            ..
        } = &record
        else {
            continue;
        };
        let (odd, codec_mode_req, ft_in, rc, dtx) = (*odd, *codec_mode_req, *ft_in, *rc, *dtx);
        let (mut n_errors, mut n_bits_total) = (*n_errors, *n_bits_total);
        let Some(acs) = modes(codec).and_then(|modes| AmrCodecSet::new(&modes)) else {
            // A codec number that isn't an AMR mode.
            assert_eq!(rc, -1, "{case}");
            skipped += 1;
            continue;
        };
        let phase = if codec_mode_req {
            AmrInBandPhase::Request
        } else {
            AmrInBandPhase::Indication
        };
        let last_cmi = AmrCodecId::new(ft_in).unwrap_or(AmrCodecId::ALL[0]);
        let input: &[i8; TCH_HR_BURSTS_BITS] = input.as_slice().try_into().unwrap();
        let rust = tch_ahs_decode(input, !odd, &acs, phase, last_cmi, dtx_in.is_some());

        let mut c_dtx = dtx.map(|value| AmrDtxFrame::from_value(value).unwrap());
        let (mut frame, mut cmi, mut request) = c_result(&record);
        let mut c_stolen_flag = n_bits_total == 456;

        // LB-045: C's FACCH/H decision leaves out `hl` of burst 5. The flags don't change
        // the data bits, so C's decode of the same bits on the other path is the expected
        // result: the clean FACCH/H block, or the same bursts where no FACCH/H starts.
        if !odd && c_stolen(input) != stolen(input) {
            assert_eq!(c_stolen(input), c_stolen_flag, "{case}");
            c_stolen_flag = stolen(input);
            let (result, counts) = if c_stolen_flag {
                assert!(case.starts_with("facch"), "{case}");
                facch_clean.unwrap()
            } else {
                let (speech_input, speech_dtx, result, counts) = as_speech.unwrap();
                assert_eq!((&speech_input, &speech_dtx), (input, dtx_in), "{case}");
                if dtx.is_some() {
                    c_dtx = Some(AmrDtxFrame::Other);
                }
                (result, counts)
            };
            ((frame, cmi, request), (n_errors, n_bits_total)) = (result, counts);
            corrected += 1;
        }

        // C leaves the counts alone when the in-band data is beyond the codec set; it
        // counts all 159 bits wrong for a mode TCH/AHS doesn't have.
        if (1..4).contains(&rc) && n_bits_total == -1 {
            (n_errors, n_bits_total) = (0, 0);
        }
        if rc == -1 && n_bits_total == UNKNOWN_MODE_BITS {
            let in_band = encoded.unwrap();
            let mode = match phase {
                AmrInBandPhase::Indication => acs.get(in_band),
                AmrInBandPhase::Request => acs.get(last_cmi),
            };
            assert!(mode.is_some_and(|mode| mode > AmrMode::Mr795), "{case}");
            (n_errors, n_bits_total) = (0, 0);
            match phase {
                AmrInBandPhase::Indication => cmi = Some(in_band),
                AmrInBandPhase::Request => request = Some(in_band),
            }
            corrected += 1;
        }
        // C returns in-band data beyond the codec set without writing it.
        if (0..4).contains(&rc)
            && n_bits_total == 0
            && c_dtx.is_none_or(|dtx| dtx == AmrDtxFrame::Other)
        {
            match phase {
                AmrInBandPhase::Indication => cmi = Some(id(rc as u8)),
                AmrInBandPhase::Request => request = Some(id(rc as u8)),
            }
        }

        // LB-042, LB-043, LB-044 and LB-046: the in-band data of SID frames and ONSET,
        // and the INH blocks.
        let built = source.filter(|_| case.starts_with("sid_") || case.starts_with("onset_"));
        let built = built.filter(|_| {
            dtx_in.is_some() && !case.contains("_after_") && !case.starts_with("onset_speech")
        });
        if let Some(built) = built {
            match built.frame {
                AmrDtxFrame::AhsSidUpdate => {
                    assert_eq!(c_dtx, Some(AmrDtxFrame::AhsSidUpdateCn), "{case}");
                    cmi = Some(built.id);
                    if rc == 5 {
                        let noise = built.comfort_noise.unwrap();
                        frame = acs.get(built.id).map(|mode| {
                            TchAhsFrame::Sid(AmrSidFrame::update(&noise, mode).unwrap())
                        });
                        request = built.request_id;
                    }
                }
                AmrDtxFrame::AhsSidFirstP1 => {
                    assert_eq!(c_dtx, Some(built.frame), "{case}");
                    (cmi, request) = (None, None);
                    match phase {
                        AmrInBandPhase::Indication => cmi = Some(built.id),
                        AmrInBandPhase::Request => request = Some(built.id),
                    }
                }
                AmrDtxFrame::AhsSidFirstP2 => {
                    assert_eq!(c_dtx, Some(built.frame), "{case}");
                    // C reads the mode beyond a codec set the id doesn't fit (LB-044).
                    let mode = match phase {
                        AmrInBandPhase::Indication => acs.get(built.id),
                        AmrInBandPhase::Request => acs.get(last_cmi),
                    };
                    frame = mode.map(|mode| TchAhsFrame::Sid(AmrSidFrame::first(mode)));
                }
                AmrDtxFrame::AhsOnset => {
                    assert_eq!(c_dtx, Some(built.frame), "{case}");
                    (cmi, request) = (Some(built.id), None);
                }
                AmrDtxFrame::AhsSidFirstInh | AmrDtxFrame::AhsSidUpdateInh => {
                    // C misses the block and decodes speech from it.
                    assert_eq!(c_dtx, Some(AmrDtxFrame::Other), "{case}");
                    c_dtx = Some(built.frame);
                    (frame, cmi, request) = (None, None, None);
                    match (built.frame, phase) {
                        (AmrDtxFrame::AhsSidFirstInh, AmrInBandPhase::Request) => {
                            request = Some(built.id)
                        }
                        _ => cmi = Some(built.id),
                    }
                    (n_errors, n_bits_total) = (0, 212);
                }
                other => unreachable!("{case}: {other:?}"),
            }
            corrected += 1;
        } else if case == "upstream" && c_dtx == Some(AmrDtxFrame::AhsSidUpdateCn) {
            // Upstream's captured SID_UPDATE: C reads no in-band data and gives the comfort
            // noise the first codec's mode either way.
            assert!(rust.cmi.is_some() && rust.cmr.is_some(), "{case}");
            (cmi, request) = (rust.cmi, rust.cmr);
            let Some(TchAhsFrame::Sid(sid)) = frame else {
                panic!("{case}: no SID frame");
            };
            let bits: [u8; 35] =
                std::array::from_fn(|i| (sid.as_bytes()[i / 8] >> (7 - i % 8)) & 1);
            frame = Some(TchAhsFrame::Sid(
                AmrSidFrame::update(&bits, acs.get(rust.cmi.unwrap()).unwrap()).unwrap(),
            ));
        }

        if odd {
            as_speech = Some((
                *input,
                *dtx_in,
                (frame, cmi, request),
                (n_errors, n_bits_total),
            ));
        }
        if !odd && rc == 23 && case.ends_with("_clean") && !codec_mode_req {
            facch_clean = Some(((frame, cmi, request), (n_errors, n_bits_total)));
        }

        assert_eq!(rust.dtx, c_dtx, "{case}");
        assert_eq!(rust.stolen, c_stolen_flag, "{case}");
        assert_eq!(
            (rust.bit_errors, rust.total_bits),
            (n_errors as u32, n_bits_total as u32),
            "{case}"
        );
        assert_eq!(rust.frame, frame, "{case}");
        assert_eq!((rust.cmi, rust.cmr), (cmi, request), "{case}");
        compared += 1;
    }
    assert_eq!((compared, skipped, corrected), (429, 2, 83));
}

#[test]
fn detection_matches_c() {
    let (mut compared, mut corrected) = (0, 0);
    for record in records() {
        let Record::Detect {
            case,
            in_band,
            input,
            frame,
            n_errors,
            n_bits_total,
            mode_id,
        } = record
        else {
            continue;
        };
        let rust = detect_ahs_dtx_frame(input[..BLOCK_LEN].try_into().unwrap());
        let (mut frame, mut counts) = (frame, (n_errors as u32, n_bits_total as u32));
        // LB-046: C misses INH blocks built as TS 45.003 3.10.2 and 3.10.5 specify, and
        // detects upstream's samples, which put the marker from c(33) to c(455).
        if case.starts_with("sid_first_inh") || case.starts_with("sid_update_inh") {
            assert_eq!(frame, AmrDtxFrame::Other.value(), "{case}");
            let built = if case.starts_with("sid_first") {
                AmrDtxFrame::AhsSidFirstInh
            } else {
                AmrDtxFrame::AhsSidUpdateInh
            };
            // Damaged blocks stay detected while fewer than 1 in 8 of 212 bits are wrong.
            let damage = case
                .rsplit_once("_errors_")
                .map_or(0, |(_, count)| count.parse::<u32>().unwrap());
            if damage < 212 / 8 {
                (frame, counts) = (built.value(), (damage, 212));
            }
            corrected += 1;
        } else if case == "upstream"
            && [AmrDtxFrame::AhsSidFirstInh, AmrDtxFrame::AhsSidUpdateInh]
                .map(AmrDtxFrame::value)
                .contains(&frame)
        {
            (frame, counts) = (AmrDtxFrame::Other.value(), (0, 0));
            corrected += 1;
        }
        assert_eq!(rust.frame.value(), frame, "{case}");
        assert_eq!((rust.bit_errors, rust.total_bits), counts, "{case}");
        match rust.frame {
            AmrDtxFrame::Other => assert_eq!(rust.in_band, None, "{case}"),
            AmrDtxFrame::AhsSidFirstP2 | AmrDtxFrame::AhsOnset => {
                assert_eq!(
                    rust.in_band.map(|id| i32::from(id.get())),
                    Some(mode_id),
                    "{case}"
                );
            }
            // C leaves mode_id alone for the other DTX blocks; Rust decodes their in-band data.
            _ if in_band.is_some() => {
                assert_eq!(rust.in_band.map(|id| id.get()), in_band, "{case}")
            }
            _ => assert!(rust.in_band.is_some(), "{case}"),
        }
        compared += 1;
    }
    assert_eq!((compared, corrected), (68, 15));
}

/// A FACCH/H block whose `hl` of burst 5 decides: the seven flags C reads lean to speech,
/// all eight to FACCH.
#[test]
fn facch_decision_uses_all_eight_flags() {
    let acs = AmrCodecSet::new(&[AmrMode::Mr475]).unwrap();
    let l2 = [0x2b; 23];
    let mut bursts = [0; TCH_HR_BURSTS_BITS];
    tch_ahs_encode(&mut bursts, &TchAhsBlock::Facch(l2), id(0)).unwrap();
    let mut soft = bursts.map(|bit| if bit == 0 { 127 } else { -127 });
    for burst in 0..4 {
        soft[burst * BURST_BITS + HU] = 1;
    }
    for burst in 2..5 {
        soft[burst * BURST_BITS + HL] = 1;
    }
    soft[5 * BURST_BITS + HL] = -127;
    assert!(!c_stolen(&soft) && stolen(&soft));
    let decoded = tch_ahs_decode(&soft, true, &acs, AmrInBandPhase::Indication, id(0), true);
    assert!(decoded.stolen);
    assert_eq!(decoded.frame, Some(TchAhsFrame::Facch(l2)));
    assert_eq!(decoded.dtx, Some(AmrDtxFrame::Other));
}

/// A codec set holding a mode TCH/AHS doesn't have decodes nothing in that mode.
#[test]
fn full_rate_modes_are_rejected() {
    let full = AmrCodecSet::new(&[AmrMode::Mr475, AmrMode::Mr102, AmrMode::Mr122]).unwrap();
    for mode in [AmrMode::Mr102, AmrMode::Mr122] {
        let frame = AmrFrame::new(mode, &vec![0x5a; mode.bytes()]).unwrap();
        let mut bursts = [FILL; TCH_HR_BURSTS_BITS];
        for block in [TchAhsBlock::Speech(frame), TchAhsBlock::BadFrame(mode)] {
            assert_eq!(
                tch_ahs_encode(&mut bursts, &block, id(1)),
                Err(TchAhsModeError(mode))
            );
            assert_eq!(bursts, [FILL; TCH_HR_BURSTS_BITS]);
        }
        assert_eq!(
            TchAhsModeError(mode).to_string(),
            format!("TCH/AHS can't carry AMR mode {}", mode.index())
        );
    }
    let frame = AmrFrame::new(AmrMode::Mr475, &[0x5a; 12]).unwrap();
    let mut bursts = [0; TCH_HR_BURSTS_BITS];
    tch_ahs_encode(&mut bursts, &TchAhsBlock::Speech(frame), id(1)).unwrap();
    let soft = bursts.map(|bit| if bit == 0 { 127 } else { -127 });
    let decoded = tch_ahs_decode(&soft, true, &full, AmrInBandPhase::Indication, id(0), false);
    assert_eq!((decoded.frame, decoded.cmi), (None, Some(id(1))));
    assert_eq!((decoded.bit_errors, decoded.total_bits), (0, 0));
}

/// Where no FACCH/H starts, the second half of one decodes as speech, which its flags
/// mark as stolen.
#[test]
fn second_half_of_facch_is_flagged() {
    let acs = AmrCodecSet::new(&[AmrMode::Mr475]).unwrap();
    let mut bursts = [0; TCH_HR_BURSTS_BITS];
    tch_ahs_encode(&mut bursts, &TchAhsBlock::Facch([0x11; 23]), id(0)).unwrap();
    let soft = bursts.map(|bit| if bit == 0 { 127 } else { -127 });
    let decoded = tch_ahs_decode(&soft, false, &acs, AmrInBandPhase::Indication, id(0), false);
    assert!(!decoded.stolen && decoded.flags_stolen);
}

#[test]
fn fixture_rejects_corruption() {
    gsm0503_tch_ahs_fixture::check_corruptions(FIXTURE);
}

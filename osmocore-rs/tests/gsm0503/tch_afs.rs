//! TCH/AFS (AMR full rate) coding and TCH/AFS DTX detection against C.
//!
//! Where C ignores the in-band data of DTX blocks (LB-042 and LB-043), the expected values
//! come from the in-band data the harness built into the block, recorded as an input.

use crate::gsm0503_tch_afs_fixture::{self, FILL, GUARD, Record};
use osmocore_rs::coding::gsm0503::*;

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0503/tch_afs_vectors.ndjson");

fn records() -> Vec<Record> {
    gsm0503_tch_afs_fixture::validate(FIXTURE)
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
) -> Option<(TchAfsBlock, AmrCodecId)> {
    if len == 23 {
        return Some((TchAfsBlock::Facch(data.try_into().unwrap()), id(0)));
    }
    let in_band = AmrCodecId::new(if codec_mode_req { cmr } else { ft })?;
    let mode = AmrMode::from_index(*codec.get(usize::from(ft))?)?;
    let block = if len == 0 {
        TchAfsBlock::BadFrame(mode)
    } else {
        TchAfsBlock::Speech(AmrFrame::new(mode, data)?)
    };
    Some((block, in_band))
}

#[test]
fn tables_match_c() {
    let mut compared = 0;
    for record in records() {
        match record {
            Record::Table { name, values } => {
                let expected: Vec<i16> = TCH_AFS_IN_BAND
                    .iter()
                    .flatten()
                    .map(|bit| match (name.as_str(), bit) {
                        ("gsm0503_afs_ic_ubit", _) => i16::from(*bit),
                        (_, 0) => 127,
                        _ => -127,
                    })
                    .collect();
                assert_eq!(values, expected, "{name}");
            }
            Record::DtxName { value, name } => {
                assert_eq!(AmrDtxFrame::from_value(value).unwrap().name(), name);
                assert_eq!(AmrDtxFrame::from_value(value).unwrap().value(), value);
            }
            _ => continue,
        }
        compared += 1;
    }
    assert_eq!(compared, 14);
    assert_eq!(AmrDtxFrame::from_value(12), None);
}

#[test]
fn encode_matches_c() {
    let (mut compared, mut rejected) = (0, 0);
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
        assert_eq!(rc, 0, "{case}: C rejects a block Rust can express");
        let mut rust = [FILL; TCH_FR_BURSTS_BITS];
        tch_afs_encode(&mut rust, &block, in_band);
        assert_eq!(bursts[..TCH_FR_BURSTS_BITS], rust, "{case}");
        assert_eq!(bursts.len(), TCH_FR_BURSTS_BITS + GUARD);
        compared += 1;
    }
    assert_eq!((compared, rejected), (1301, 24));
}

/// What the harness built into the DTX block a decode reads.
#[derive(Clone, Copy)]
struct Source {
    frame: AmrDtxFrame,
    id: AmrCodecId,
    request_id: Option<AmrCodecId>,
    comfort_noise: Option<[u8; 35]>,
}

/// C's result as Rust reports it, before the corrections for LB-042 and LB-043.
fn c_result(record: &Record) -> (Option<TchAfsFrame>, Option<AmrCodecId>, Option<AmrCodecId>) {
    let Record::Decode {
        codec,
        codec_mode_req,
        ft_in,
        rc,
        ft,
        cmr,
        dtx,
        n_bits_total,
        data,
        ..
    } = record
    else {
        unreachable!("a decode record");
    };
    let (codec_mode_req, ft_in, rc, ft, cmr, dtx) = (*codec_mode_req, *ft_in, *rc, *ft, *cmr, *dtx);
    // C writes the in-band data only for speech that decodes and for ONSET.
    let speech = matches!(rc, 12 | 13 | 15 | 17 | 19 | 20 | 26 | 31);
    let written = speech || dtx == Some(AmrDtxFrame::AfsOnset.value());
    let cmi = (written && !codec_mode_req).then(|| id(ft));
    let cmr = (written && codec_mode_req).then(|| id(cmr));
    let frame = match rc {
        23 => Some(TchAfsFrame::Facch(data[..23].try_into().unwrap())),
        5 => {
            // C gives a SID frame the mode of the first codec, or of `ft` for a CMR.
            let mode =
                AmrMode::from_index(codec[usize::from(if codec_mode_req { ft_in } else { 0 })]);
            let bytes: [u8; AMR_SID_BYTES] = data[..5].try_into().unwrap();
            let sid = if bytes[4] & 0x10 == 0 {
                AmrSidFrame::first(mode.unwrap())
            } else {
                let bits: [u8; 35] = std::array::from_fn(|i| (bytes[i / 8] >> (7 - i % 8)) & 1);
                AmrSidFrame::update(&bits, mode.unwrap()).unwrap()
            };
            assert_eq!(sid.as_bytes(), &bytes);
            Some(TchAfsFrame::Sid(sid))
        }
        12 | 13 | 15 | 17 | 19 | 20 | 26 | 31 => {
            let ft = if codec_mode_req { ft_in } else { ft };
            let mode = AmrMode::from_index(codec[usize::from(ft)]).unwrap();
            let frame = AmrFrame::new(mode, &data[..rc as usize]).unwrap();
            // C writes the spare bits as 0, as `AmrFrame` keeps them.
            assert_eq!(frame.as_bytes(), &data[..rc as usize]);
            Some(TchAfsFrame::Speech(frame))
        }
        _ => None,
    };
    // C returns in-band data beyond the codec set without writing it.
    if (0..4).contains(&rc) && *n_bits_total == 0 && dtx.is_none_or(|dtx| dtx == 0) {
        let rc = Some(id(rc as u8));
        return if codec_mode_req {
            (frame, None, rc)
        } else {
            (frame, rc, None)
        };
    }
    (frame, cmi, cmr)
}

#[test]
fn decode_matches_c() {
    let mut source: Option<Source> = None;
    let (mut compared, mut skipped, mut corrected) = (0, 0, 0);
    for record in records() {
        if let Record::DtxSource {
            frame,
            id: built,
            request_id,
            comfort_noise,
        } = &record
        {
            source = Some(Source {
                frame: AmrDtxFrame::from_value(*frame).unwrap(),
                id: id(*built),
                request_id: request_id.map(id),
                comfort_noise: comfort_noise.as_slice().try_into().ok(),
            });
            continue;
        }
        let Record::Decode {
            case,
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
        let (codec_mode_req, ft_in, dtx_in, rc, dtx, n_errors, n_bits_total) = (
            *codec_mode_req,
            *ft_in,
            *dtx_in,
            *rc,
            *dtx,
            *n_errors,
            *n_bits_total,
        );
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
        let previous = dtx_in.map(|value| AmrDtxFrame::from_value(value).unwrap());
        let rust = tch_afs_decode(
            input.as_slice().try_into().unwrap(),
            &acs,
            phase,
            last_cmi,
            previous,
        );

        let c_dtx = dtx.map(|value| AmrDtxFrame::from_value(value).unwrap());
        assert_eq!(rust.dtx, c_dtx, "{case}");
        assert_eq!(rust.stolen, n_bits_total == 456, "{case}");
        assert_eq!(
            (rust.bit_errors, rust.total_bits),
            (n_errors as u32, n_bits_total as u32),
            "{case}"
        );
        let (mut frame, mut cmi, mut request) = c_result(&record);

        // LB-042 and LB-043: the in-band data of SID frames and ONSET.
        let built = source.filter(|_| case.starts_with("sid_") || case.starts_with("onset"));
        match (c_dtx, built) {
            (Some(AmrDtxFrame::AfsSidFirst), Some(source)) => {
                assert_eq!(source.frame, AmrDtxFrame::AfsSidFirst);
                let mode = match phase {
                    AmrInBandPhase::Indication => acs.get(source.id),
                    AmrInBandPhase::Request => acs.get(last_cmi),
                };
                frame = mode.map(|mode| TchAfsFrame::Sid(AmrSidFrame::first(mode)));
                (cmi, request) = match phase {
                    AmrInBandPhase::Indication => (Some(source.id), None),
                    AmrInBandPhase::Request => (None, Some(source.id)),
                };
                corrected += 1;
            }
            (Some(AmrDtxFrame::AfsSidUpdate), Some(source)) => {
                assert_eq!(source.frame, AmrDtxFrame::AfsSidUpdate);
                cmi = Some(source.id);
                corrected += 1;
            }
            (Some(AmrDtxFrame::AfsSidUpdateCn), Some(source)) if rc == 5 => {
                assert_eq!(source.frame, AmrDtxFrame::AfsSidUpdate);
                let mode = acs.get(last_cmi).unwrap();
                let noise = source.comfort_noise.unwrap();
                frame = Some(TchAfsFrame::Sid(AmrSidFrame::update(&noise, mode).unwrap()));
                request = source.request_id;
                corrected += 1;
            }
            (Some(AmrDtxFrame::AfsOnset), Some(source)) => {
                assert_eq!(source.frame, AmrDtxFrame::AfsOnset);
                (cmi, request) = (Some(source.id), None);
                corrected += 1;
            }
            (Some(AmrDtxFrame::AfsSidUpdate), None) | (Some(AmrDtxFrame::AfsSidUpdateCn), None)
                if rc >= 0 =>
            {
                // Upstream's captured SID_UPDATE: C reads no in-band data, and the mode
                // indication of its comfort noise is the first codec either way.
                assert_eq!(case, "upstream");
                if c_dtx == Some(AmrDtxFrame::AfsSidUpdate) {
                    assert!(rust.cmi.is_some(), "{case}");
                    cmi = rust.cmi;
                } else {
                    assert!(rust.cmr.is_some(), "{case}");
                    request = rust.cmr;
                }
            }
            _ => {}
        }
        assert_eq!(rust.frame, frame, "{case}");
        assert_eq!((rust.cmi, rust.cmr), (cmi, request), "{case}");
        compared += 1;
    }
    assert_eq!((compared, skipped, corrected), (443, 2, 34));
}

#[test]
fn detection_matches_c() {
    let mut compared = 0;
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
        let rust = detect_afs_dtx_frame(input.as_slice().try_into().unwrap());
        assert_eq!(rust.frame.value(), frame, "{case}");
        assert_eq!(
            (rust.bit_errors, rust.total_bits),
            (n_errors as u32, n_bits_total as u32),
            "{case}"
        );
        match rust.frame {
            AmrDtxFrame::Other => assert_eq!(rust.in_band, None, "{case}"),
            AmrDtxFrame::AfsOnset => {
                assert_eq!(
                    rust.in_band.map(|id| i32::from(id.get())),
                    Some(mode_id),
                    "{case}"
                );
            }
            // C leaves mode_id alone for SID frames; Rust decodes their in-band data.
            _ if in_band.is_some() => {
                assert_eq!(rust.in_band.map(|id| id.get()), in_band, "{case}")
            }
            _ => assert!(rust.in_band.is_some(), "{case}"),
        }
        compared += 1;
    }
    assert_eq!(compared, 56);
}

#[test]
fn codec_types_reject_what_c_cannot_code() {
    assert_eq!(AmrMode::from_index(8), None);
    assert_eq!(AmrCodecId::new(4), None);
    assert_eq!(AmrCodecSet::new(&[]), None);
    assert_eq!(AmrCodecSet::new(&[AmrMode::Mr475; 5]), None);
    for mode in AmrMode::ALL {
        assert_eq!(AmrMode::from_index(mode.index()), Some(mode));
        assert_eq!(AmrFrame::new(mode, &vec![0; mode.bytes() + 1]), None);
        // Padding bits are dropped: the channel doesn't carry them.
        let frame = AmrFrame::new(mode, &vec![0xff; mode.bytes()]).unwrap();
        let padding = 8 * mode.bytes() - mode.bits();
        assert_eq!(frame.as_bytes()[mode.bytes() - 1], 0xffu8 << padding);
    }
    let sid = AmrSidFrame::first(AmrMode::Mr102);
    assert_eq!(
        (sid.is_update(), sid.mode_indication()),
        (false, AmrMode::Mr102)
    );
    assert_eq!(AmrSidFrame::update(&[2; 35], AmrMode::Mr475), None);
}

/// A codec mode id beyond the codec set, from an ONSET in C (LB-044's hazard), decodes
/// to nothing rather than reading past the set.
#[test]
fn last_cmi_beyond_the_codec_set_decodes_nothing() {
    let full = AmrCodecSet::new(&[
        AmrMode::Mr475,
        AmrMode::Mr59,
        AmrMode::Mr795,
        AmrMode::Mr122,
    ])
    .unwrap();
    let small = AmrCodecSet::new(&[AmrMode::Mr475, AmrMode::Mr59]).unwrap();
    let frame = AmrFrame::new(AmrMode::Mr122, &[0x5a; 31]).unwrap();
    let mut bursts = [0; TCH_FR_BURSTS_BITS];
    tch_afs_encode(&mut bursts, &TchAfsBlock::Speech(frame), id(1));
    let soft = bursts.map(|bit| if bit == 0 { 127 } else { -127 });
    let decoded = tch_afs_decode(&soft, &full, AmrInBandPhase::Request, id(3), None);
    assert_eq!(decoded.frame, Some(TchAfsFrame::Speech(frame)));
    assert_eq!(decoded.cmr, Some(id(1)));
    let decoded = tch_afs_decode(&soft, &small, AmrInBandPhase::Request, id(3), None);
    assert_eq!((decoded.frame, decoded.cmr), (None, Some(id(1))));
    assert_eq!((decoded.bit_errors, decoded.total_bits), (0, 0));
}

#[test]
fn fixture_rejects_corruption() {
    gsm0503_tch_afs_fixture::check_corruptions(FIXTURE);
}

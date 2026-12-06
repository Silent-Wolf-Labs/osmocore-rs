// SPDX-License-Identifier: GPL-3.0-or-later

//! xCCH, TCH/F, TCH/AFS, TCH/H, TCH/AHS, CSD, PDTCH, EGPRS, RACH and SCH coding, and the GSM 05.03 convolutional codes on their own.

use criterion::{Criterion, criterion_group, criterion_main};
use osmocore_rs::base::conv;
use osmocore_rs::coding::gsm0503::{
    AmrCodecId, AmrCodecSet, AmrFrame, AmrInBandPhase, AmrMode, Bsic, CodingScheme, CsdFrame,
    CsdRate, EgprsDownlinkBlock, FrBitOrder, Gsm0503Code, Mcs, PdtchBlock, RachFormat,
    TCH_CSD_BURSTS_BITS, TCH_FR_BURSTS_BITS, TCH_HR_BURSTS_BITS, TchAfsBlock, TchAfsFrame,
    TchAhsBlock, TchAhsFrame, TchFrCodec, TchFrFrame, TchHrFrame, XCCH_L2_BYTES, pdtch_decode,
    pdtch_egprs_decode, pdtch_egprs_encode, pdtch_encode, rach_decode, rach_encode, sch_decode,
    sch_encode, tch_afs_decode, tch_afs_encode, tch_ahs_decode, tch_ahs_encode, tch_csd_decode,
    tch_csd_encode, tch_fr_decode, tch_fr_encode, tch_hr_decode, tch_hr_encode, xcch_decode,
    xcch_encode,
};
use std::hint::black_box;

fn xcch(c: &mut Criterion) {
    let frame: [u8; XCCH_L2_BYTES] = std::array::from_fn(|index| (index * 37) as u8);
    let clean = xcch_encode(&frame).map(|bit| if bit == 0 { 127i8 } else { -127 });
    // Every 16th soft bit is wrong, and the frame still decodes.
    let mut noisy = clean;
    for soft in noisy.iter_mut().step_by(16) {
        *soft = -*soft;
    }
    assert_eq!(xcch_decode(&clean).data, Some(frame));
    assert_eq!(xcch_decode(&noisy).data, Some(frame));

    let mut group = c.benchmark_group("gsm0503/xcch");
    group.bench_function("encode", |b| b.iter(|| xcch_encode(black_box(&frame))));
    group.bench_function("decode_clean", |b| {
        b.iter(|| xcch_decode(black_box(&clean)))
    });
    group.bench_function("decode_noisy", |b| {
        b.iter(|| xcch_decode(black_box(&noisy)))
    });
    group.finish();
}

/// One code of each kind the channels add: punctured, recursive and punctured,
/// N > 4 on the generic decoder, and tail-biting.
fn codes(c: &mut Criterion) {
    for (name, code) in [
        ("cs3", Gsm0503Code::Cs3),
        ("tch_afs_12_2", Gsm0503Code::TchAfs12_2),
        ("tch_f24", Gsm0503Code::TchF24),
        ("mcs1_dl_hdr", Gsm0503Code::Mcs1DlHdr),
    ] {
        let code = code.code();
        let input: Vec<u8> = (0..code.spec().len)
            .map(|bit| ((bit * 7 % 5) & 1) as u8)
            .collect();
        let mut coded = vec![0; code.output_capacity().unwrap()];
        conv::encode(code, &input, &mut coded).unwrap();
        // Every 16th soft bit is wrong, and the frame still decodes.
        let noisy: Vec<i8> = coded
            .iter()
            .enumerate()
            .map(|(index, &bit)| {
                let soft = if bit == 0 { 127 } else { -127 };
                if index % 16 == 0 { -soft } else { soft }
            })
            .collect();
        let mut decoded = vec![0; input.len()];
        conv::decode(code, &noisy, &mut decoded).unwrap();
        assert_eq!(decoded, input, "{name}");

        let mut group = c.benchmark_group(format!("gsm0503/codes/{name}"));
        group.bench_function("encode", |b| {
            b.iter(|| conv::encode(code, black_box(&input), &mut coded))
        });
        group.bench_function("decode_noisy", |b| {
            b.iter(|| conv::decode(code, black_box(&noisy), &mut decoded))
        });
        group.finish();
    }
}

/// FR and EFR speech blocks. Encoding writes half of eight bursts.
fn tch_fr(c: &mut Criterion) {
    let mut fr = [0u8; 33];
    let mut efr = [0u8; 31];
    for (index, byte) in fr.iter_mut().chain(efr.iter_mut()).enumerate() {
        *byte = (index * 37) as u8;
    }
    fr[0] = 0xd0 | (fr[0] & 0x0f);
    efr[0] = 0xc0 | (efr[0] & 0x0f);
    let order = FrBitOrder::Network;
    for (name, frame, codec) in [
        ("fr", TchFrFrame::Fr(fr), TchFrCodec::Fr(order)),
        ("efr", TchFrFrame::Efr(efr), TchFrCodec::Efr),
    ] {
        let mut bursts = [0u8; TCH_FR_BURSTS_BITS];
        tch_fr_encode(&mut bursts, Some(&frame), order);
        let clean = bursts.map(|bit| if bit == 0 { 127i8 } else { -127 });
        // Every 16th soft bit is wrong. The protected bits still decode.
        let mut noisy = clean;
        for soft in noisy.iter_mut().step_by(16) {
            *soft = -*soft;
        }
        assert_eq!(tch_fr_decode(&clean, codec).frame, Some(frame), "{name}");
        assert!(tch_fr_decode(&noisy, codec).frame.is_some(), "{name}");

        let mut group = c.benchmark_group(format!("gsm0503/tch_fr/{name}"));
        group.bench_function("encode", |b| {
            b.iter(|| tch_fr_encode(&mut bursts, Some(black_box(&frame)), order))
        });
        group.bench_function("decode_clean", |b| {
            b.iter(|| tch_fr_decode(black_box(&clean), codec))
        });
        group.bench_function("decode_noisy", |b| {
            b.iter(|| tch_fr_decode(black_box(&noisy), codec))
        });
        group.finish();
    }
}

fn tch_hr(c: &mut Criterion) {
    let mut hr = [0u8; 14];
    for (index, byte) in hr.iter_mut().enumerate() {
        *byte = (index * 37) as u8;
    }
    // Mode 3, a voiced frame.
    hr[4] |= 0x30;
    let l2: [u8; XCCH_L2_BYTES] = std::array::from_fn(|index| (index * 53) as u8);
    for (name, frame) in [("hr", TchHrFrame::Hr(hr)), ("facch", TchHrFrame::Facch(l2))] {
        let mut bursts = [0u8; TCH_HR_BURSTS_BITS];
        tch_hr_encode(&mut bursts, Some(&frame));
        let clean = bursts.map(|bit| if bit == 0 { 127i8 } else { -127 });
        // Every 16th soft bit is wrong. The protected bits still decode.
        let mut noisy = clean;
        for soft in noisy.iter_mut().step_by(16) {
            *soft = -*soft;
        }
        assert_eq!(tch_hr_decode(&clean, true).frame, Some(frame), "{name}");
        assert!(tch_hr_decode(&noisy, true).frame.is_some(), "{name}");

        let mut group = c.benchmark_group(format!("gsm0503/tch_hr/{name}"));
        group.bench_function("encode", |b| {
            b.iter(|| tch_hr_encode(&mut bursts, Some(black_box(&frame))))
        });
        group.bench_function("decode_clean", |b| {
            b.iter(|| tch_hr_decode(black_box(&clean), true))
        });
        group.bench_function("decode_noisy", |b| {
            b.iter(|| tch_hr_decode(black_box(&noisy), true))
        });
        group.finish();
    }
}

/// The slowest and fastest AMR modes, each the only mode of its codec set.
fn tch_afs(c: &mut Criterion) {
    for mode in [AmrMode::Mr475, AmrMode::Mr122] {
        let data: Vec<u8> = (0..mode.bytes()).map(|index| (index * 29) as u8).collect();
        let frame = AmrFrame::new(mode, &data).unwrap();
        let acs = AmrCodecSet::new(&[mode]).unwrap();
        let cmi = AmrCodecId::ALL[0];
        let block = TchAfsBlock::Speech(frame);
        let mut bursts = [0u8; TCH_FR_BURSTS_BITS];
        tch_afs_encode(&mut bursts, &block, cmi);
        let clean = bursts.map(|bit| if bit == 0 { 127i8 } else { -127 });
        // Every 40th soft bit is wrong, and the frame still decodes.
        let mut noisy = clean;
        for soft in noisy.iter_mut().step_by(40) {
            *soft = -*soft;
        }
        let decode = |soft| tch_afs_decode(soft, &acs, AmrInBandPhase::Indication, cmi, None);
        assert_eq!(decode(&clean).frame, Some(TchAfsFrame::Speech(frame)));
        assert_eq!(decode(&noisy).frame, Some(TchAfsFrame::Speech(frame)));

        let name = format!("{mode:?}").to_lowercase();
        let mut group = c.benchmark_group(format!("gsm0503/tch_afs/{name}"));
        group.bench_function("encode", |b| {
            b.iter(|| tch_afs_encode(black_box(&mut bursts), black_box(&block), cmi))
        });
        group.bench_function("decode_clean", |b| b.iter(|| decode(black_box(&clean))));
        group.bench_function("decode_noisy", |b| b.iter(|| decode(black_box(&noisy))));
        group.finish();
    }
}

/// The slowest and fastest TCH/AHS modes, each the only mode of its codec set.
fn tch_ahs(c: &mut Criterion) {
    for mode in [AmrMode::Mr475, AmrMode::Mr795] {
        let data: Vec<u8> = (0..mode.bytes()).map(|index| (index * 29) as u8).collect();
        let frame = AmrFrame::new(mode, &data).unwrap();
        let acs = AmrCodecSet::new(&[mode]).unwrap();
        let cmi = AmrCodecId::ALL[0];
        let block = TchAhsBlock::Speech(frame);
        let mut bursts = [0u8; TCH_HR_BURSTS_BITS];
        tch_ahs_encode(&mut bursts, &block, cmi).unwrap();
        let clean = bursts.map(|bit| if bit == 0 { 127i8 } else { -127 });
        // Every 40th soft bit is wrong, and the frame still passes its CRC. Class 2 bits
        // aren't coded, so the wrong ones among them stay wrong.
        let mut noisy = clean;
        for soft in noisy.iter_mut().step_by(40) {
            *soft = -*soft;
        }
        let decode =
            |soft| tch_ahs_decode(soft, true, &acs, AmrInBandPhase::Indication, cmi, false);
        assert_eq!(decode(&clean).frame, Some(TchAhsFrame::Speech(frame)));
        assert!(matches!(
            decode(&noisy).frame,
            Some(TchAhsFrame::Speech(decoded)) if decoded.mode() == mode
        ));

        let name = format!("{mode:?}").to_lowercase();
        let mut group = c.benchmark_group(format!("gsm0503/tch_ahs/{name}"));
        group.bench_function("encode", |b| {
            b.iter(|| tch_ahs_encode(black_box(&mut bursts), black_box(&block), cmi))
        });
        group.bench_function("decode_clean", |b| b.iter(|| decode(black_box(&clean))));
        group.bench_function("decode_noisy", |b| b.iter(|| decode(black_box(&noisy))));
        group.finish();
    }
}

/// TCH/F9.6, the commonest data rate, and TCH/F14.4, the longest punctured code.
fn csd(c: &mut Criterion) {
    for rate in [CsdRate::TchF96, CsdRate::TchF144] {
        let bits: Vec<u8> = (0..rate.data_bits())
            .map(|i| (i * 29 % 7 > 3) as u8)
            .collect();
        let frame = CsdFrame::new(rate, &bits).unwrap();
        let mut bursts = [0u8; TCH_CSD_BURSTS_BITS];
        tch_csd_encode(&mut bursts, &frame);
        let clean = bursts.map(|bit| if bit == 0 { 127i8 } else { -127 });
        // Every 40th soft bit is wrong, and the block still decodes.
        let mut noisy = clean;
        for soft in noisy.iter_mut().step_by(40) {
            *soft = -*soft;
        }
        assert_eq!(tch_csd_decode(&clean, rate).frame, frame);
        assert_eq!(tch_csd_decode(&noisy, rate).frame, frame);

        let name = format!("{rate:?}").to_lowercase();
        let mut group = c.benchmark_group(format!("gsm0503/csd/{name}"));
        group.bench_function("encode", |b| {
            b.iter(|| tch_csd_encode(black_box(&mut bursts), black_box(&frame)))
        });
        group.bench_function("decode_clean", |b| {
            b.iter(|| tch_csd_decode(black_box(&clean), rate))
        });
        group.bench_function("decode_noisy", |b| {
            b.iter(|| tch_csd_decode(black_box(&noisy), rate))
        });
        group.finish();
    }
}

fn pdtch(c: &mut Criterion) {
    for scheme in CodingScheme::ALL {
        let len = scheme.block_bytes();
        let mut data: Vec<u8> = (0..len).map(|index| (index * 41) as u8).collect();
        data[len - 1] &= match scheme.block_bits() % 8 {
            0 => 0xff,
            bits => (1u8 << bits) - 1,
        };
        let block = PdtchBlock::from_bytes(&data).unwrap();
        let clean = pdtch_encode(&block).map(|bit| if bit == 0 { 127i8 } else { -127 });
        // Every 40th soft bit is wrong. CS-4 has no code, so its noisy block fails.
        let mut noisy = clean;
        for soft in noisy.iter_mut().step_by(40) {
            *soft = -*soft;
        }
        assert_eq!(pdtch_decode(&clean).block, Some(block), "{scheme:?}");

        let name = format!("{scheme:?}").to_lowercase();
        let mut group = c.benchmark_group(format!("gsm0503/pdtch/{name}"));
        group.bench_function("encode", |b| b.iter(|| pdtch_encode(black_box(&block))));
        group.bench_function("decode_clean", |b| {
            b.iter(|| pdtch_decode(black_box(&clean)))
        });
        group.bench_function("decode_noisy", |b| {
            b.iter(|| pdtch_decode(black_box(&noisy)))
        });
        group.finish();
    }
}

/// Soft bits for a burst, with every 9th one wrong.
fn soften<const N: usize>(burst: [u8; N]) -> ([i8; N], [i8; N]) {
    let clean = burst.map(|bit| if bit == 0 { 127i8 } else { -127 });
    let mut noisy = clean;
    for soft in noisy.iter_mut().step_by(9) {
        *soft = -*soft;
    }
    (clean, noisy)
}

fn rach_sch(c: &mut Criterion) {
    let bsic = Bsic::new(0x1a).unwrap();
    for (name, format, ra) in [
        ("rach8", RachFormat::Bits8, 0x5a),
        ("rach11", RachFormat::Bits11, 0x5a5),
    ] {
        let (clean, noisy) = soften(rach_encode(ra, format, bsic).unwrap());
        assert_eq!(rach_decode(&clean, format, bsic).ra, Some(ra));
        assert_eq!(rach_decode(&noisy, format, bsic).ra, Some(ra));

        let mut group = c.benchmark_group(format!("gsm0503/{name}"));
        group.bench_function("encode", |b| {
            b.iter(|| rach_encode(black_box(ra), format, bsic))
        });
        group.bench_function("decode_clean", |b| {
            b.iter(|| rach_decode(black_box(&clean), format, bsic))
        });
        group.bench_function("decode_noisy", |b| {
            b.iter(|| rach_decode(black_box(&noisy), format, bsic))
        });
        group.finish();
    }

    let info = [0xa3, 0xaf, 0x5f, 0x01];
    let (clean, noisy) = soften(sch_encode(&info));
    assert_eq!(sch_decode(&clean), Some(info));
    assert_eq!(sch_decode(&noisy), Some(info));
    let mut group = c.benchmark_group("gsm0503/sch");
    group.bench_function("encode", |b| b.iter(|| sch_encode(black_box(&info))));
    group.bench_function("decode_clean", |b| b.iter(|| sch_decode(black_box(&clean))));
    group.bench_function("decode_noisy", |b| b.iter(|| sch_decode(black_box(&noisy))));
    group.finish();
}

/// C's recorded uplink bursts for a decode case of the EGPRS fixture: C only decodes
/// the uplink, and only the harness codes it.
fn egprs_uplink(case: &str) -> Vec<i8> {
    const FIXTURE: &str =
        include_str!("../tests/compatibility/vectors/gsm0503/egprs_vectors.ndjson");
    let line = FIXTURE
        .lines()
        .find(|line| line.contains(&format!(r#""case":"{case}""#)))
        .expect("the case is recorded");
    let input = line.split(r#""input":""#).nth(1).unwrap();
    let input = &input[..input.find('"').unwrap()];
    (0..input.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&input[index..index + 2], 16).unwrap() as i8)
        .collect()
}

/// MCS-1 (GMSK), MCS-5 (the 8PSK interleaver table) and MCS-9 (two data blocks).
fn egprs(c: &mut Criterion) {
    for (number, cps_start, cps_width, cps) in [(1, 25, 4, 12), (5, 25, 3, 4), (9, 35, 5, 0)] {
        let len = Mcs::ALL[number - 1].downlink_bytes();
        let mut data: Vec<u8> = (0..len).map(|index| (index * 53) as u8).collect();
        for offset in 0..cps_width {
            let bit = cps_start + offset;
            data[bit / 8] = data[bit / 8] & !(1 << (bit % 8)) | (cps >> offset & 1) << (bit % 8);
        }
        let block = EgprsDownlinkBlock::from_bytes(&data).unwrap();
        let clean = egprs_uplink(&format!("mcs{number}_clean_127"));
        let noisy = egprs_uplink(&format!("mcs{number}_noise_32"));
        assert!(pdtch_egprs_decode(&clean).unwrap().block.is_some());
        assert!(pdtch_egprs_decode(&noisy).unwrap().block.is_some());

        let mut group = c.benchmark_group(format!("gsm0503/egprs/mcs{number}"));
        group.bench_function("encode", |b| {
            b.iter(|| pdtch_egprs_encode(black_box(&block)))
        });
        group.bench_function("decode_clean", |b| {
            b.iter(|| pdtch_egprs_decode(black_box(&clean)))
        });
        group.bench_function("decode_noisy", |b| {
            b.iter(|| pdtch_egprs_decode(black_box(&noisy)))
        });
        group.finish();
    }
}

criterion_group!(
    benches, xcch, tch_fr, tch_afs, tch_hr, tch_ahs, csd, pdtch, egprs, rach_sch, codes
);
criterion_main!(benches);

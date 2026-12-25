//! The elements that describe a channel, against C. Where C is wrong, the expected values
//! come from 3GPP TS 48.008 or TS 28.062, and each test counts the records that differ.

use crate::channel_fixture::{self as fixture, Body, Channel, Encoded, GUARD, Record};
use osmocore_rs::base::msgb::Msgb;
use osmocore_rs::compat::gsm0808::*;
use osmocore_rs::compat::gsm29205::OsmoGcrParsed;
use osmocore_rs::gsm::auth::Kc;
use osmocore_rs::gsm::gsm0808::{
    AllowedRates, AmrCodec, AmrConfigurations, AmrMode, AmrModes, AmrWbCodec, AoipTransportAddress,
    AsymmetryPreference, CallIdentifier, ChannelType, ChannelTypeError, ChosenEncryptionAlgorithm,
    Codec, DataService, ElementLengthError, EncryptionInformation, EncryptionInformationError,
    Lcls, LclsConfiguration, LclsConnectionStatusControl, NonTransparentRate, PermittedAlgorithms,
    PermittedSpeech, SpeechCodec, SpeechCodecList, TransparentRate,
};
use osmocore_rs::gsm::gsm29205::GlobalCallReference;
use osmocore_rs::gsm::tlv::TlvParsed;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0808/channel_vectors.ndjson");

const EINVAL: i32 = -22;

/// Runs `check` on every record it takes, and expects it to take the sections of these kinds.
fn replay(kinds: &[&str], mut check: impl FnMut(&Record) -> bool) {
    let count: usize = fixture::SECTIONS
        .iter()
        .filter(|(kind, _)| kinds.contains(kind))
        .map(|(_, count)| count)
        .sum();
    let records = fixture::validate(FIXTURE);
    assert_eq!(records.iter().filter(|r| check(r)).count(), count);
}

fn message() -> Msgb {
    Msgb::new(1024).unwrap()
}

/// The value of an element C encoded, or `None` if it failed.
fn value(encoded: &Encoded) -> Option<&[u8]> {
    (encoded.rc > 0).then(|| &encoded.out[2..])
}

/// Checks an encoder's status and output. On an error this crate writes nothing (TD-016).
fn assert_encoded(msg: &Msgb, rc: i32, c: &Encoded) {
    assert_eq!(rc, c.rc);
    let written = if c.rc < 0 { &[][..] } else { &c.out };
    assert_eq!(msg.data(), written);
}

fn socket(address: &fixture::Address) -> Option<SocketAddr> {
    let ip = match address.octets.len() {
        0 => return None,
        4 => IpAddr::from(<[u8; 4]>::try_from(address.octets.as_slice()).unwrap()),
        _ => IpAddr::from(<[u8; 16]>::try_from(address.octets.as_slice()).unwrap()),
    };
    Some(SocketAddr::new(ip, address.port))
}

#[test]
fn fixture_is_well_formed() {
    fixture::check_corruptions(FIXTURE);
}

#[test]
fn rate_codes_match_c_but_for_one() {
    let mut corrected = 0;
    replay(&["rate_code"], |record| {
        let Body::RateCode { table, rate, code } = &record.body else {
            return false;
        };
        let ours = match (table.as_str(), rate.as_str()) {
            ("transparent", "32k0") => TransparentRate::R32k.code(),
            ("transparent", "28k8") => TransparentRate::R28k8.code(),
            ("transparent", "14k4") => TransparentRate::R14k4.code(),
            ("transparent", "9k6") => TransparentRate::R9k6.code(),
            ("transparent", "4k8") => TransparentRate::R4k8.code(),
            ("transparent", "2k4") => TransparentRate::R2k4.code(),
            ("transparent", "1k2") => TransparentRate::R1k2.code(),
            ("transparent", "600") => TransparentRate::R600.code(),
            ("transparent", "1200_75") => TransparentRate::R1200And75.code(),
            ("non_transparent", "12000_6000") => NonTransparentRate::R12kOr6k.code(),
            ("non_transparent", "43k5") => NonTransparentRate::R43k5.code(),
            ("non_transparent", "29k0") => NonTransparentRate::R29k.code(),
            ("non_transparent", "14k5") => NonTransparentRate::R14k5.code(),
            ("non_transparent", "12k0") => NonTransparentRate::R12k.code(),
            ("non_transparent", "6k0") => NonTransparentRate::R6k.code(),
            ("allowed", "43k5") => AllowedRates::R43K5,
            ("allowed", "32k0") => AllowedRates::R32K,
            ("allowed", "29k0") => AllowedRates::R29K,
            ("allowed", "14k5") => AllowedRates::R14K5,
            ("allowed", "12k0") => AllowedRates::R12K,
            ("allowed", "6k0") => AllowedRates::R6K,
            other => panic!("unknown rate {other:?}"),
        };
        if (table.as_str(), rate.as_str()) == ("non_transparent", "14k5") {
            // LB-068: 01 1000 in TS 48.008 3.2.2.11.
            assert_eq!((*code, ours), (0x14, 0x18));
            corrected += 1;
        } else {
            assert_eq!(ours, *code, "{table} {rate}");
        }
        true
    });
    assert_eq!(corrected, 1);
}

#[test]
fn addresses_and_identifiers_match_c() {
    let kinds = [
        "addr_encode",
        "addr_decode",
        "osmux_decode",
        "call_id_decode",
        "kc128_encode",
        "kc128_decode",
    ];
    replay(&kinds, |record| {
        match &record.body {
            Body::AddrEncode {
                addr,
                room,
                encoded,
            } => {
                let address = socket(addr).unwrap();
                let mut msg = Msgb::new(*room).unwrap();
                let rc = gsm0808_enc_aoip_trasp_addr(&mut msg, &address);
                assert_encoded(&msg, i32::from(rc), encoded);
                if let Some(value) = value(encoded) {
                    assert_eq!(AoipTransportAddress(address).encode(), value);
                }
            }
            Body::AddrDecode {
                input,
                rc,
                kept,
                addr,
            } => {
                let before = Some("[::1]:7".parse().unwrap());
                let expected = socket(addr);
                let mut ss = before;
                assert_eq!(gsm0808_dec_aoip_trasp_addr(&mut ss, input), *rc);
                assert_eq!(ss, if *kept { before } else { expected });
                assert_eq!(
                    AoipTransportAddress::decode(input).map(|address| address.0),
                    expected.ok_or(ElementLengthError(input.len()))
                );
            }
            Body::OsmuxDecode { input, rc, cid } => {
                let mut ours = GUARD;
                assert_eq!(gsm0808_dec_osmux_cid(&mut ours, input), *rc);
                assert_eq!(ours, *cid);
            }
            Body::CallIdDecode { input, rc, call_id } => {
                let mut ours = 0x5555_5555;
                assert_eq!(gsm0808_dec_call_id(&mut ours, input), *rc);
                assert_eq!(ours, *call_id);
                if let Ok(value) = <[u8; 4]>::try_from(input.as_slice()) {
                    assert_eq!(CallIdentifier::decode(value), CallIdentifier(*call_id));
                    assert_eq!(CallIdentifier(*call_id).encode(), value);
                }
            }
            Body::Kc128Encode { key, encoded } => {
                let mut msg = message();
                let rc = gsm0808_enc_kc128(&mut msg, key).unwrap();
                assert_encoded(&msg, rc, encoded);
            }
            Body::Kc128Decode { input, rc, key } => {
                let mut ours = [GUARD; 16];
                assert_eq!(gsm0808_dec_kc128(&mut ours, input), *rc);
                assert_eq!(ours, *key);
            }
            _ => return false,
        }
        true
    });
}

fn c_codec(codec: &fixture::Codec) -> Gsm0808SpeechCodec {
    let [fi, pi, pt, tf] = codec.flags;
    Gsm0808SpeechCodec {
        fi,
        pi,
        pt,
        tf,
        codec_type: codec.codec_type,
        cfg: codec.cfg,
    }
}

/// The preferred type for a codec C can encode.
fn codec(codec: &fixture::Codec) -> SpeechCodec {
    let cfg = codec.cfg;
    let [full_ip, pcm_over_ip, pcm_over_tdm, tfo] = codec.flags;
    SpeechCodec {
        full_ip,
        pcm_over_ip,
        pcm_over_tdm,
        tfo,
        codec: match codec.codec_type {
            0x0 => Codec::Fr1,
            0x1 => Codec::Hr1,
            0x2 => Codec::Fr2,
            0x3 => Codec::Amr(AmrCodec::Fr, AmrConfigurations(cfg)),
            0x4 => Codec::Amr(AmrCodec::Hr, AmrConfigurations(cfg)),
            0xb => Codec::Amr(AmrCodec::Ohr, AmrConfigurations(cfg)),
            0x9 => Codec::AmrWb(AmrWbCodec::Fr, cfg as u8),
            0xc => Codec::AmrWb(AmrWbCodec::Ofr, cfg as u8),
            0xd => Codec::AmrWb(AmrWbCodec::Ohr, cfg as u8),
            0xfd => Codec::CsData {
                redundancy_2: cfg & 0x80 != 0,
                redundancy_3: cfg & 0x40 != 0,
            },
            other => panic!("codec type {other:#x}"),
        },
    }
}

/// What the preferred encoder drops from C's octets: the reserved configurations of TS 48.008
/// 3.2.2.103, and FI and TF of CSData.
fn without_reserved(codec: &fixture::Codec) -> fixture::Codec {
    let mut codec = *codec;
    codec.cfg &= match codec.codec_type {
        0x3 | 0xb => 0x57ff,
        0x4 => 0x073f,
        0x9 | 0xd => 0x01,
        0xc => 0x15,
        0xfd => 0xc0,
        _ => 0,
    };
    if codec.codec_type == 0xfd {
        codec.flags[0] = false;
        codec.flags[3] = false;
    }
    codec
}

fn c_codec_octets(sc: &fixture::Codec) -> Vec<u8> {
    let mut msg = message();
    assert!(gsm0808_enc_speech_codec2(&mut msg, &c_codec(sc)).unwrap() > 0);
    msg.data()[2..].to_vec()
}

#[test]
fn speech_codecs_match_c() {
    let kinds = [
        "codec_encode",
        "codec_decode",
        "codec_list_encode",
        "codec_list_decode",
    ];
    replay(&kinds, |record| {
        match &record.body {
            Body::CodecEncode { codec: c, encoded } => {
                let mut msg = message();
                let rc = gsm0808_enc_speech_codec2(&mut msg, &c_codec(c)).unwrap();
                assert_encoded(&msg, rc, encoded);
                if encoded.rc > 0 {
                    let expected = c_codec_octets(&without_reserved(c));
                    assert_eq!(codec(c).encode(), expected, "{c:?}");
                }
            }
            Body::CodecDecode {
                input,
                rc,
                codec: c,
            } => {
                let before = Gsm0808SpeechCodec {
                    codec_type: GUARD,
                    ..Gsm0808SpeechCodec::default()
                };
                let mut sc = before;
                assert_eq!(gsm0808_dec_speech_codec(&mut sc, input), *rc);
                assert_eq!(sc, c.as_ref().map_or(before, c_codec));
                let expected = c.as_ref().filter(|_| *rc > 0).map(codec);
                assert_eq!(SpeechCodec::decode(input).ok(), expected, "{input:02x?}");
            }
            Body::CodecListEncode { codecs, encoded } => {
                let scl: Vec<_> = codecs.iter().map(c_codec).collect();
                let mut msg = message();
                let rc = gsm0808_enc_speech_codec_list2(&mut msg, &scl).unwrap();
                assert_encoded(&msg, rc, encoded);
                // An unknown type has no counterpart in the preferred list.
                if encoded.rc != EINVAL {
                    let list = SpeechCodecList(codecs.iter().map(codec).collect());
                    let expected: Vec<_> = codecs
                        .iter()
                        .flat_map(|c| c_codec_octets(&without_reserved(c)))
                        .collect();
                    let expected = Some(expected).filter(|value| value.len() <= 255);
                    assert_eq!(list.encode().ok(), expected);
                    assert_eq!(expected.is_some(), encoded.rc > 0);
                }
            }
            Body::CodecListDecode { input, rc, codecs } => {
                let mut scl = vec![Gsm0808SpeechCodec::default()];
                assert_eq!(gsm0808_dec_speech_codec_list(&mut scl, input), *rc);
                assert_eq!(scl, codecs.iter().map(c_codec).collect::<Vec<_>>());
                let expected = SpeechCodecList(codecs.iter().map(codec).collect());
                let expected = (*rc >= 0).then_some(expected);
                assert_eq!(SpeechCodecList::decode(input).ok(), expected);
            }
            _ => return false,
        }
        true
    });
}

#[test]
fn permitted_speech_maps_to_codecs_as_in_c() {
    replay(&["speech_map"], |record| {
        let Body::SpeechMap {
            value,
            codec_type,
            rc,
            codec: c,
        } = &record.body
        else {
            return false;
        };
        assert_eq!(gsm0808_chan_type_to_speech_codec(*value), *codec_type);
        let mut sc = Gsm0808SpeechCodec {
            tf: true,
            ..Gsm0808SpeechCodec::default()
        };
        assert_eq!(gsm0808_speech_codec_from_chan_type(&mut sc, *value), *rc);
        assert_eq!(sc, c_codec(c));
        let ours = PermittedSpeech::from_code(*value).and_then(Codec::from_permitted_speech);
        assert_eq!(ours, (*rc == 0).then(|| codec(c).codec));
        true
    });
}

fn c_channel(channel: &Channel) -> Gsm0808ChannelType {
    Gsm0808ChannelType {
        ch_indctr: channel.indicator,
        ch_rate_type: channel.rate_type,
        perm_spch: channel.speech.clone(),
        data_transparent: channel.transparent,
        data_rate: channel.data_rate,
        data_rate_allowed: channel.allowed,
        data_asym_pref: channel.asymmetry.map(|value| value as u8),
    }
}

/// Whether TS 48.008 3.2.2.11 gives this channel rate and type a meaning.
fn is_rate(indicator: u8, rate: u8) -> bool {
    match indicator {
        1 | 4 => matches!(rate, 8..=0x0b | 0x0f | 0x1a | 0x1b | 0x1f),
        2 => matches!(rate, 8..=0x0b | 0x1a | 0x1b | 0x20..=0x27 | 0x30..=0x37),
        3 => matches!(rate, 0..=3 | 8..=0x0b | 0x1a | 0x1b),
        _ => false,
    }
}

/// Checks the preferred type against an element that the corrected C decoder reads as `ct`.
fn assert_channel(channel: &ChannelType, ct: &Gsm0808ChannelType) {
    let value = match channel {
        // `ch_rate_type` is checked by encoding.
        ChannelType::Speech { versions, ctm, .. } => {
            assert_eq!(ct.ch_indctr, if *ctm { 4 } else { 1 });
            let known: Vec<_> = ct
                .perm_spch
                .iter()
                .filter_map(|version| PermittedSpeech::from_code(*version))
                .collect();
            assert_eq!(*versions, known);
            channel.encode().unwrap()
        }
        ChannelType::Data { service, .. } => {
            assert_eq!(ct.ch_indctr, 2);
            match *service {
                DataService::Transparent { rate } => {
                    assert!(ct.data_transparent && ct.data_rate_allowed.is_none());
                    assert_eq!(rate, ct.data_rate);
                }
                DataService::NonTransparent { rate, allowed } => {
                    assert!(!ct.data_transparent);
                    assert_eq!(rate, ct.data_rate);
                    // Bit 3 of the rates is spare.
                    let rates = ct.data_rate_allowed.map(|rates| rates & 0x7b);
                    assert_eq!(allowed.map(|allowed| allowed.rates), rates);
                    let asymmetry = match ct.data_asym_pref {
                        Some(0) => Some(AsymmetryPreference::NotApplicable),
                        Some(1) => Some(AsymmetryPreference::Uplink),
                        Some(2) => Some(AsymmetryPreference::Downlink),
                        _ => None,
                    };
                    assert_eq!(allowed.and_then(|allowed| allowed.asymmetry), asymmetry);
                }
            }
            channel.encode().unwrap()
        }
        ChannelType::Signalling(_) => {
            assert_eq!(ct.ch_indctr, 3);
            channel.encode().unwrap()
        }
    };
    assert_eq!(value[..2], [ct.ch_indctr, ct.ch_rate_type]);
}

#[test]
fn channel_types_encode_as_in_c() {
    replay(&["channel_encode", "channel_name"], |record| {
        match &record.body {
            Body::ChannelEncode { channel, encoded } => {
                let ct = c_channel(channel);
                let mut msg = message();
                let rc = gsm0808_enc_channel_type(&mut msg, &ct).unwrap();
                assert_encoded(&msg, i32::from(rc), encoded);
                // The preferred type encodes what it can represent to the same octets.
                let value = value(encoded).unwrap();
                if let Ok(ours) = ChannelType::decode(value) {
                    let unknown = ct
                        .perm_spch
                        .iter()
                        .any(|version| PermittedSpeech::from_code(*version).is_none());
                    // Spare bits and a spare preference are left out.
                    let spare = ct.data_rate_allowed.is_some_and(|rates| rates & 4 != 0)
                        || ct.data_asym_pref == Some(3);
                    if !unknown && !spare {
                        assert_eq!(ours.encode().unwrap(), value);
                    }
                }
            }
            Body::ChannelName { channel, text } => {
                assert_eq!(gsm0808_channel_type_name(&c_channel(channel)), *text);
            }
            _ => return false,
        }
        true
    });
}

#[test]
fn channel_types_decode_as_in_c_but_for_three_bugs() {
    let records = fixture::validate(FIXTURE);
    let within_11: HashMap<&[u8], (i32, &Channel)> = records
        .iter()
        .filter_map(|record| match &record.body {
            Body::ChannelDecode {
                input, rc, channel, ..
            } if input.len() == 11 => Some((input.as_slice(), (*rc, channel))),
            _ => None,
        })
        .collect();
    let mut corrected = [0; 3];
    replay(&["channel_decode"], |record| {
        let Body::ChannelDecode {
            input,
            rc,
            kept,
            channel,
        } = &record.body
        else {
            return false;
        };
        let before = Gsm0808ChannelType {
            ch_rate_type: GUARD,
            ..Gsm0808ChannelType::default()
        };
        let mut expected = if *kept {
            before.clone()
        } else {
            c_channel(channel)
        };
        let mut expected_rc = *rc;
        let mut channel = channel;
        let recorded = input.len() <= 11;
        if !recorded {
            // LB-071: additional octets aren't an error (TS 48.008 3.1.19.3), so C's result
            // for the octets that count is the right one.
            assert_eq!((*rc, *kept), (EINVAL, true));
            (expected_rc, channel) = within_11[&input[..11]];
            expected = c_channel(channel);
            corrected[2] += 1;
        }
        if let Some(asymmetry) = channel.asymmetry {
            // LB-069: the preference is in bits 7 and 6 of octet 5b.
            assert_eq!(asymmetry, u32::from(input[4] & 3));
            let spec = input[4] >> 5 & 3;
            expected.data_asym_pref = Some(spec);
            corrected[0] += usize::from(recorded && u32::from(spec) != asymmetry);
        }
        // LB-070: there's room for nine versions, and the recording has no more.
        corrected[1] += usize::from(recorded && channel.speech_len == 10);

        let mut ct = before;
        assert_eq!(gsm0808_dec_channel_type(&mut ct, input), expected_rc);
        assert_eq!(ct, expected, "{input:02x?}");

        let known = ct
            .perm_spch
            .iter()
            .any(|version| PermittedSpeech::from_code(*version).is_some());
        let speech = matches!(ct.ch_indctr, 1 | 4);
        let representable =
            expected_rc > 0 && is_rate(ct.ch_indctr, ct.ch_rate_type) && (!speech || known);
        match ChannelType::decode(input) {
            Ok(ours) => {
                assert!(representable, "{input:02x?}");
                assert_channel(&ours, &ct);
            }
            Err(error) => {
                assert!(!representable, "{input:02x?}: {error}");
                match expected_rc {
                    -75 if is_rate(ct.ch_indctr, ct.ch_rate_type) => {
                        assert_eq!(error, ChannelTypeError::Truncated);
                    }
                    -95 => assert_eq!(error, ChannelTypeError::Indicator(ct.ch_indctr)),
                    _ => {}
                }
            }
        }
        true
    });
    assert_eq!(corrected, [398, 8, 260]);
}

fn modes(rates: &[AmrMode]) -> AmrModes {
    rates.iter().copied().collect()
}

/// The configurations of TS 28.062 table 7.11.3.1.3-2 that aren't reserved.
fn configurations(codec: AmrCodec) -> Vec<(u8, AmrModes)> {
    use AmrMode::*;
    let mut table = vec![
        (0, modes(&[Mr475])),
        (1, modes(&[Mr475, Mr590, Mr740, Mr122])),
        (2, modes(&[Mr590])),
        (3, modes(&[Mr670])),
        (4, modes(&[Mr740])),
        (5, modes(&[Mr795])),
        (6, modes(&[Mr102])),
        (7, modes(&[Mr122])),
        (8, modes(&[Mr475, Mr590])),
        (9, modes(&[Mr475, Mr590, Mr670])),
        (10, modes(&[Mr475, Mr590, Mr670, Mr740])),
        (12, modes(&[Mr475, Mr590, Mr670, Mr102])),
        (14, modes(&[Mr475, Mr590, Mr795, Mr122])),
    ];
    if codec == AmrCodec::Hr {
        table[1].1 = modes(&[Mr475, Mr590, Mr740]);
        table.retain(|(number, _)| !matches!(number, 6 | 7 | 12 | 14));
    }
    table
}

const fn rate(full_rate: bool) -> AmrCodec {
    if full_rate {
        AmrCodec::Fr
    } else {
        AmrCodec::Hr
    }
}

#[test]
fn amr_tables_match_c() {
    for codec in [AmrCodec::Fr, AmrCodec::Hr, AmrCodec::Ohr] {
        let table = configurations(codec);
        for number in 0..=255 {
            let expected = table.iter().find(|entry| entry.0 == number);
            assert_eq!(
                AmrConfigurations::modes_of(number, codec),
                expected.map(|entry| entry.1)
            );
        }
    }
    replay(&["amr_modes", "amr_mode_name"], |record| {
        match &record.body {
            Body::AmrModes {
                full_rate,
                number,
                modes,
            } => {
                assert_eq!(gsm0808_amr_modes_from_cfg(*full_rate, *number), *modes);
                let ours = AmrConfigurations::modes_of(*number, rate(*full_rate));
                assert_eq!(ours.unwrap_or_default(), AmrModes(*modes));
            }
            Body::AmrModeName { value, text } => {
                assert_eq!(gsm0808_amr_mode_name(*value), *text);
            }
            _ => return false,
        }
        true
    });
}

#[test]
fn amr_modes_give_the_configurations_they_cover() {
    let mut corrected = 0;
    replay(&["amr_to_cfg"], |record| {
        let Body::AmrToCfg {
            modes,
            full_rate,
            cfg,
        } = &record.body
        else {
            return false;
        };
        // LB-075: C adds S8 to S14 for any of their modes. The single modes and S1 are right.
        let expected = configurations(rate(*full_rate))
            .iter()
            .filter(|(_, needed)| needed.0 & !modes == 0)
            .fold(0_u16, |set, (number, _)| set | 1 << number);
        assert_eq!(expected & 0xff, cfg & 0xff);
        assert_eq!(expected & !cfg, 0);
        corrected += usize::from(expected != *cfg);

        let conf = Gsm48MultiRateConf {
            modes: AmrModes(*modes),
            ..Gsm48MultiRateConf::default()
        };
        assert_eq!(
            gsm0808_sc_cfg_from_gsm48_mr_cfg(&conf, *full_rate),
            expected
        );
        true
    });
    assert_eq!(corrected, 476);
}

#[test]
fn amr_configurations_give_their_modes() {
    let mut corrected = 0;
    replay(&["amr_from_cfg"], |record| {
        let Body::AmrFromCfg { cfg, rc, octets } = &record.body else {
            return false;
        };
        let mut conf = Gsm48MultiRateConf::default();
        let ours = gsm48_mr_cfg_from_gsm0808_sc_cfg(&mut conf, *cfg);
        let active = AmrConfigurations(*cfg).active_set(AmrCodec::Fr);
        if cfg & 0xff == 0 && cfg & 0x5700 != 0 {
            // LB-076: C has no mode for S8 to S14 alone. One of them has its own modes.
            assert_eq!((*rc, octets), (EINVAL, &[0x28, 0]));
            let union = configurations(AmrCodec::Fr)
                .iter()
                .filter(|(number, _)| cfg >> number & 1 == 1)
                .fold(0, |set, (_, modes)| set | modes.0);
            if union.count_ones() <= 4 {
                assert_eq!((ours, conf.to_octets()), (0, [0x28, union]));
                assert_eq!(active, Some(AmrModes(union)));
            } else {
                assert_eq!((ours, conf.modes.len()), (EINVAL, 4));
                assert_eq!(active, None);
            }
            corrected += 1;
        } else {
            assert_eq!((ours, &conf.to_octets()), (*rc, octets), "{cfg:#x}");
            assert_eq!(active, (*rc == 0).then_some(AmrModes(octets[1])));
        }
        true
    });
    assert_eq!(corrected, 248);
}

#[test]
fn encryption_information_matches_c() {
    replay(&["encrypt_encode", "encrypt_decode"], |record| {
        match &record.body {
            Body::EncryptEncode {
                algorithms,
                key,
                encoded,
            } => {
                let ei = Gsm0808EncryptInfo {
                    perm_algo: algorithms.clone(),
                    key: key.clone(),
                };
                let mut msg = message();
                let rc = gsm0808_enc_encrypt_info(&mut msg, &ei).unwrap();
                assert_encoded(&msg, i32::from(rc), encoded);

                let permitted: PermittedAlgorithms = algorithms
                    .iter()
                    .map(|code| ChosenEncryptionAlgorithm::from_code(*code).unwrap())
                    .collect();
                let key = match <[u8; 8]>::try_from(key.as_slice()) {
                    Ok(key) => Some(Kc::new(key)),
                    Err(_) if key.is_empty() => None,
                    Err(_) => return true,
                };
                let ours = EncryptionInformation { permitted, key }.encode();
                if algorithms.is_empty() {
                    assert_eq!(ours, Err(EncryptionInformationError::NoAlgorithm));
                } else {
                    assert_eq!(ours.as_deref().ok(), value(encoded));
                }
            }
            Body::EncryptDecode {
                input,
                rc,
                kept,
                algorithms,
                key_len,
                key,
            } => {
                let before = Gsm0808EncryptInfo {
                    perm_algo: vec![GUARD],
                    key: Vec::new(),
                };
                let mut ei = before.clone();
                assert_eq!(gsm0808_dec_encrypt_info(&mut ei, input), *rc);
                if *kept {
                    assert_eq!(ei, before);
                } else {
                    assert_eq!((&ei.perm_algo, ei.key.len()), (algorithms, *key_len));
                    let mut first = ei.key.clone();
                    first.resize(8, 0);
                    assert_eq!(first, key);
                }
                let expected = (*rc > 0).then(|| EncryptionInformation {
                    permitted: PermittedAlgorithms(input[0]),
                    key: (*key_len == 8).then(|| Kc::new(*key)),
                });
                assert_eq!(EncryptionInformation::decode(input).ok(), expected);
            }
            _ => return false,
        }
        true
    });
}

fn c_lcls(lcls: &fixture::Lcls) -> OsmoLcls {
    OsmoLcls {
        config: lcls.config as u8,
        control: lcls.control as u8,
        gcr: OsmoGcrParsed {
            net_len: lcls.net_len,
            net: lcls.net,
            node: lcls.node,
            cr: lcls.call_reference,
        },
        gcr_available: lcls.gcr_available,
        corr_needed: lcls.correlation_needed,
    }
}

/// The preferred type, or `None` for a reserved value or a broken reference.
fn lcls(lcls: &OsmoLcls) -> Option<Lcls> {
    let gcr = &lcls.gcr;
    Some(Lcls {
        global_call_reference: if lcls.gcr_available {
            let net = gcr.net.get(..usize::from(gcr.net_len))?;
            Some(GlobalCallReference::new(net, gcr.node, gcr.cr).ok()?)
        } else {
            None
        },
        configuration: match lcls.config {
            0xff => None,
            code => Some(LclsConfiguration::from_code(code)?),
        },
        control: match lcls.control {
            0xff => None,
            code => Some(LclsConnectionStatusControl::from_code(code)?),
        },
        correlation_not_needed: !lcls.corr_needed,
    })
}

#[test]
fn lcls_elements_encode_as_in_c_but_for_a_broken_reference() {
    let mut corrected = 0;
    replay(&["lcls_encode"], |record| {
        let Body::LclsEncode { lcls: c, encoded } = &record.body else {
            return false;
        };
        let ours = c_lcls(c);
        let mut msg = message();
        let rc = gsm0808_enc_lcls(&mut msg, &ours).unwrap();
        if c.gcr_available && !(3..=5).contains(&c.net_len) {
            // LB-073: C writes the tag and no length, and goes on.
            assert_eq!(encoded.out[0], 0x89);
            assert_eq!((rc, msg.data()), (0, &[][..]));
            corrected += 1;
        } else {
            assert_encoded(&msg, i32::from(rc), encoded);
            if let Some(preferred) = lcls(&ours) {
                assert_eq!(preferred.encode(), encoded.out);
            }
        }
        true
    });
    assert_eq!(corrected, 24);
}

#[test]
fn lcls_elements_decode_as_in_c_but_for_spare_bits() {
    let mut corrected = 0;
    replay(&["lcls_decode"], |record| {
        let Body::LclsDecode {
            gcr,
            config,
            control,
            not_needed,
            rc,
            lcls: c,
        } = &record.body
        else {
            return false;
        };
        let mut elements = TlvParsed::new();
        for (tag, value) in [
            (0x89, gcr),
            (0x8a, config),
            (0x8b, control),
            (0x8c, not_needed),
        ] {
            elements.set(tag, value.as_deref());
        }
        // LB-072: bits 8 to 5 are spare in both.
        let mut expected = c_lcls(c);
        for (code, value) in [
            (&mut expected.config, config),
            (&mut expected.control, control),
        ] {
            if let Some(&[octet, ..]) = value.as_deref() {
                assert_eq!(*code, octet);
                *code = octet & 0x0f;
            }
        }
        corrected += usize::from(expected != c_lcls(c));

        let mut ours = OsmoLcls {
            config: GUARD,
            control: GUARD,
            gcr: OsmoGcrParsed::default(),
            gcr_available: false,
            corr_needed: false,
        };
        assert_eq!(gsm0808_dec_lcls(&mut ours, &elements), *rc);
        assert_eq!(ours, expected);

        // The preferred type takes a reserved value for a missing element.
        for (code, known) in [(&mut expected.config, 5), (&mut expected.control, 4)] {
            if *code > known {
                *code = 0xff;
            }
        }
        assert_eq!(Some(Lcls::from_elements(&elements)), lcls(&expected));
        true
    });
    assert_eq!(corrected, 480);
}

#[test]
fn lcls_dumps_have_the_text_c_writes() {
    replay(&["lcls_dump", "gcr_dump"], |record| {
        match &record.body {
            // LB-074: what C returns from the other variants is another call's text.
            Body::LclsDump { lcls, buf, .. } => assert_eq!(osmo_lcls_dump(&c_lcls(lcls)), *buf),
            Body::GcrDump { lcls, buf, .. } => assert_eq!(osmo_gcr_dump(&c_lcls(lcls)), *buf),
            _ => return false,
        }
        true
    });
}

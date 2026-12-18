//! Behavior of the elements that describe a channel that C has no observations of.

use osmocore_rs::base::msgb::Msgb;
use osmocore_rs::compat::gsm0808::*;
use osmocore_rs::gsm::auth::Kc;
use osmocore_rs::gsm::gsm0808::*;

const FULL: DataChannelRate = DataChannelRate::Full;

fn data(rate: DataChannelRate, service: DataService) -> ChannelType {
    ChannelType::Data { rate, service }
}

#[test]
fn channel_types_round_trip() {
    let mut channels = Vec::new();
    for ctm in [false, true] {
        for rate in SpeechChannelRate::ALL {
            for count in 1..=9 {
                channels.push(ChannelType::Speech {
                    rate: *rate,
                    versions: PermittedSpeech::ALL[..count].to_vec(),
                    ctm,
                });
            }
        }
    }
    channels.extend(
        SignallingChannelRate::ALL
            .iter()
            .map(|rate| ChannelType::Signalling(*rate)),
    );
    let mut rates = vec![
        FULL,
        DataChannelRate::Half,
        DataChannelRate::FullPreferred,
        DataChannelRate::HalfPreferred,
        DataChannelRate::FullPreferredNoChange,
        DataChannelRate::HalfPreferredNoChange,
    ];
    for max_channels in 1..=8 {
        for changes_allowed in [false, true] {
            rates.push(DataChannelRate::Multislot {
                max_channels,
                changes_allowed,
            });
        }
    }
    for rate in rates {
        channels.push(data(rate, DataService::Transparent { rate: 0x10 }));
        channels.push(data(
            rate,
            DataService::NonTransparent {
                rate: 0x18,
                allowed: None,
            },
        ));
        for asymmetry in [None]
            .into_iter()
            .chain(AsymmetryPreference::ALL.iter().copied().map(Some))
        {
            let allowed = Some(AllowedRates {
                rates: AllowedRates::R12K | AllowedRates::R43K5,
                asymmetry,
            });
            channels.push(data(
                rate,
                DataService::NonTransparent {
                    rate: 0x3f,
                    allowed,
                },
            ));
        }
    }
    for channel in channels {
        let value = channel.encode().unwrap();
        assert!((3..=11).contains(&value.len()));
        assert_eq!(ChannelType::decode(&value), Ok(channel.clone()));
        // Neither additional octets nor the spare bits of octet 3 matter.
        let mut longer = value;
        longer[0] |= 0xf0;
        longer.extend([0xff; 20]);
        assert_eq!(ChannelType::decode(&longer), Ok(channel));
    }
}

#[test]
fn channel_types_that_cannot_be_encoded_are_refused() {
    let speech = |count| {
        ChannelType::Speech {
            rate: SpeechChannelRate::Full,
            versions: vec![PermittedSpeech::Fr1; count],
            ctm: false,
        }
        .encode()
    };
    assert_eq!(speech(0), Err(ChannelTypeError::SpeechVersions(0)));
    assert_eq!(speech(10), Err(ChannelTypeError::SpeechVersions(10)));
    let service = DataService::Transparent { rate: 0x40 };
    assert_eq!(
        data(FULL, service).encode(),
        Err(ChannelTypeError::DataRate(0x40))
    );
    for max_channels in [0, 9] {
        let rate = DataChannelRate::Multislot {
            max_channels,
            changes_allowed: true,
        };
        let error = Err(ChannelTypeError::TrafficChannels(max_channels));
        assert_eq!(
            data(rate, DataService::Transparent { rate: 0 }).encode(),
            error
        );
    }
}

#[test]
fn unknown_speech_versions_are_left_out() {
    let decoded = ChannelType::decode(&[1, 8, 0x82, 0xa1, 0x7f]).unwrap();
    let ChannelType::Speech { versions, .. } = decoded else {
        panic!("{decoded:?}");
    };
    assert_eq!(versions, [PermittedSpeech::Fr3]);
    assert_eq!(
        ChannelType::decode(&[1, 8, 0x82, 0x7f]),
        Err(ChannelTypeError::SpeechVersion(2))
    );
}

#[test]
fn compat_returns_an_error_where_c_aborts() {
    let mut msg = Msgb::new(64).unwrap();
    let speech = |count| Gsm0808ChannelType {
        ch_indctr: GSM0808_CHAN_SPEECH,
        perm_spch: vec![1; count],
        ..Gsm0808ChannelType::default()
    };
    let transparent = Gsm0808ChannelType {
        ch_indctr: GSM0808_CHAN_DATA,
        data_transparent: true,
        data_rate_allowed: Some(1),
        ..Gsm0808ChannelType::default()
    };
    for ct in [speech(10), transparent, Gsm0808ChannelType::default()] {
        assert_eq!(
            gsm0808_enc_channel_type(&mut msg, &ct),
            Err(ChannelEncodeError::Invalid)
        );
    }
    for (perm_algo, key) in [(vec![0], 8), (vec![9], 8), (vec![1; 9], 8), (vec![1], 253)] {
        let ei = Gsm0808EncryptInfo {
            perm_algo,
            key: vec![0; key],
        };
        assert_eq!(
            gsm0808_enc_encrypt_info(&mut msg, &ei),
            Err(ChannelEncodeError::Invalid)
        );
    }
    assert!(msg.data().is_empty());

    let mut full = Msgb::new(4).unwrap();
    assert!(matches!(
        gsm0808_enc_channel_type(&mut full, &speech(9)),
        Err(ChannelEncodeError::Tlv(_))
    ));
    assert!(gsm0808_enc_kc128(&mut full, &[0; 16]).is_err());
    assert!(
        gsm0808_enc_speech_codec_list2(&mut full, &[Gsm0808SpeechCodec::default(); 3]).is_err()
    );
    assert!(full.data().is_empty());
}

#[test]
fn speech_codecs_without_an_interface_type_are_invalid() {
    for flags in 0..16_u8 {
        let codec = SpeechCodec::decode(&[flags << 4]).unwrap();
        assert_eq!(codec.is_valid(), flags & 0b1110 != 0);
    }
    assert_eq!(SpeechCodec::decode(&[]), Err(SpeechCodecError::Truncated));
    assert_eq!(
        SpeechCodec::decode(&[0x8f]),
        Err(SpeechCodecError::Truncated)
    );
    assert_eq!(
        SpeechCodec::decode(&[0x85]),
        Err(SpeechCodecError::UnknownType(5))
    );
}

#[test]
fn half_rate_amr_has_no_12_2_mode() {
    let s1 = AmrConfigurations(1 << 1);
    assert_eq!(s1.active_set(AmrCodec::Fr).unwrap().len(), 4);
    let half = s1.active_set(AmrCodec::Hr).unwrap();
    assert_eq!(
        half.iter().collect::<Vec<_>>(),
        [AmrMode::Mr475, AmrMode::Mr590, AmrMode::Mr740]
    );
    // S7 is reserved for half rate.
    assert_eq!(AmrConfigurations(1 << 7).active_set(AmrCodec::Hr), None);
}

#[test]
fn every_configuration_selects_its_own_modes() {
    for codec in [AmrCodec::Fr, AmrCodec::Hr, AmrCodec::Ohr] {
        for number in codec.configurations().numbers() {
            let modes = AmrConfigurations::modes_of(number, codec).unwrap();
            assert_eq!(
                AmrConfigurations(1 << number).active_set(codec),
                Some(modes)
            );
            assert_eq!(AmrConfigurations::within(modes, codec).0 >> number & 1, 1);
        }
    }
}

#[test]
fn channels_have_their_codes() {
    assert_eq!(
        ChosenChannel::new(ChosenChannelMode::Signalling, AllocatedChannel::Sdcch),
        ChosenChannel(0x81)
    );
    let unknown = ChosenChannel(0x92);
    assert_eq!(
        (unknown.mode(), unknown.channel()),
        (Some(ChosenChannelMode::Speech), None)
    );
    assert_eq!(ChosenChannel(0x00).channel(), Some(AllocatedChannel::None));

    let speech = CurrentChannelType1::new(CurrentChannelMode::Speech, AllocatedChannel::Full1);
    assert_eq!(speech, CurrentChannelType1(0x18));
    let reserved = CurrentChannelType1(0xf0);
    assert_eq!((reserved.mode(), reserved.channel()), (None, None));

    let speech = CurrentChannelType2::new(CurrentChannelMode::Speech, AllocatedChannel::Full1);
    assert_eq!(speech, CurrentChannelType2([0x01, 0x08]));
    // The upper halves are spare, and modes over 14.5 kbit/s say nothing.
    let spare = CurrentChannelType2([0xf1, 0xf8]);
    assert_eq!(
        (spare.mode(), spare.channel()),
        (speech.mode(), speech.channel())
    );
    for code in [2, 7, 8, 0x0f] {
        assert_eq!(CurrentChannelType2([code, 0]).mode(), None);
    }
}

#[test]
fn debug_output_does_not_show_keys() {
    let encryption = EncryptionInformation {
        permitted: PermittedAlgorithms(2),
        key: Some(Kc::new([0xab; 8])),
    };
    let ei = Gsm0808EncryptInfo {
        perm_algo: vec![2],
        key: vec![0xab; 8],
    };
    for text in [format!("{encryption:?}"), format!("{ei:?}")] {
        assert!(
            !text.contains("171") && !text.to_lowercase().contains("ab,"),
            "{text}"
        );
    }
}

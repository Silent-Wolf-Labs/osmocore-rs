//! The builders of handover messages, against C. Where C is wrong, the expected message has
//! the elements of 3GPP TS 48.008 in place of C's, and each test counts the records that
//! differ.

use crate::message_fixture::{HANDOVER, Message, Record};
use crate::message_vectors::{
    address, built, c_cells, c_plmn, codecs, kc128, numbers, octets, plmn, replay_from,
};
use osmocore_rs::compat::gsm48::OsmoGsm48Classmark;
use osmocore_rs::compat::gsm0808::*;
use osmocore_rs::gsm::auth::Kc128;
use osmocore_rs::gsm::gsm0808::*;
use osmocore_rs::gsm::gsm29205::GlobalCallReference;

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0808/handover_vectors.ndjson");

fn replay(kind: &str, check: impl FnMut(&Record)) {
    replay_from(&HANDOVER, FIXTURE, &[kind], check);
}

/// C's message with these octets after its header, or `None`, which adds one to `too_long`,
/// if a length octet can't count them (LB-078).
pub fn with_elements(elements: Vec<u8>, too_long: &mut usize) -> Option<Message> {
    let Ok(len) = u8::try_from(elements.len()) else {
        *too_long += 1;
        return None;
    };
    Some(Message {
        l3: Some(0),
        l4: None,
        octets: [&[0, len], elements.as_slice()].concat(),
    })
}

/// The octets after the header of C's message, or `None` for a null pointer.
pub fn elements(record: &Record) -> Option<Vec<u8>> {
    Some(record.message.as_ref()?.octets[2..].to_vec())
}

/// C's message, or `None` if it's too long.
pub fn fitting(record: &Record, too_long: &mut usize) -> Option<Message> {
    with_elements(elements(record)?, too_long)
}

pub fn octet(record: &Record, key: &str) -> Option<u8> {
    Some(record.hex(key)?[0])
}

/// A cause for the preferred API, which has none of one octet with the extension bit (TD-018).
pub fn cause(code: u16) -> Option<Cause> {
    match code.to_be_bytes() {
        [0, octet] => Cause::from_octet(octet),
        octets => Some(Cause::decode(&octets).unwrap()),
    }
}

/// A codec argument for both APIs. One of unknown type has none in the preferred API.
pub fn codec(record: &Record) -> (Option<Gsm0808SpeechCodec>, Option<SpeechCodec>) {
    match record.get("codec") {
        None => (None, None),
        Some("!") => {
            let unknown = Gsm0808SpeechCodec {
                fi: true,
                codec_type: 5,
                ..Gsm0808SpeechCodec::default()
            };
            (Some(unknown), None)
        }
        Some(_) => {
            let value = record.hex("codec").unwrap();
            let mut sc = Gsm0808SpeechCodec::default();
            assert!(gsm0808_dec_speech_codec(&mut sc, &value) > 0);
            (Some(sc), Some(SpeechCodec::decode(&value).unwrap()))
        }
    }
}

/// Whether the preferred API has the codecs of a record.
pub fn known_codecs(record: &Record, keys: &[&str]) -> bool {
    keys.iter().all(|key| record.get(key) != Some("!"))
}

/// A cell argument for both APIs.
pub fn cell(record: &Record, key: &str) -> (Gsm0808CellId, CellIdentifier) {
    let value = record.hex(key).unwrap();
    let mut cell = Gsm0808CellId::default();
    assert!(gsm0808_dec_cell_id(&mut cell, &value) >= 0);
    (cell, CellIdentifier::decode(&value).unwrap())
}

/// The Old BSS to New BSS Information for both APIs.
fn information(
    record: &Record,
) -> (
    Option<Gsm0808OldBssToNewBssInfo>,
    Option<OldBssToNewBssInformation>,
) {
    if record.get("info") == Some("0") {
        return (None, None);
    }
    let flags = record.get("extra").map(|flags| {
        let flags: Vec<_> = flags.bytes().map(|flag| flag == b'1').collect();
        Gsm0808ExtraInformation {
            prec: flags[0],
            lcs: flags[1],
            ue_prob: flags[2],
        }
    });
    let channel = record.hex("channel2");
    let eutran = record.get("eutran").map(|text| {
        let [mcc, mnc, three_digits] = numbers(text);
        c_plmn(mcc, mnc, three_digits)
    });
    let c = Gsm0808OldBssToNewBssInfo {
        extra_information: flags,
        current_channel_type_2: channel.as_ref().map(|channel| Gsm0808CurrentChannelType2 {
            mode: channel[0],
            field: channel[1],
        }),
        last_eutran_plmn_id: eutran,
    };
    let ours = OldBssToNewBssInformation {
        extra: flags.map(|flags| ExtraInformation {
            preemption: flags.prec,
            location: flags.lcs,
            no_umts_handover: flags.ue_prob,
        }),
        current_channel: channel.map(|channel| CurrentChannelType2([channel[0], channel[1]])),
        last_used_eutran_plmn: eutran.as_ref().map(plmn),
    };
    assert_eq!(OldBssToNewBssInformation::decode(&ours.encode()), Ok(ours));
    (Some(c), Some(ours))
}

#[test]
fn fixture_is_well_formed() {
    HANDOVER.check_corruptions(FIXTURE);
}

#[test]
fn handover_required_matches_c_unless_it_is_too_long() {
    let [mut too_long, mut empty] = [0; 2];
    replay("handover_required", |record| {
        let expected = fitting(record, &mut too_long);
        let code = record.number("cause").unwrap();
        let cells = record.hex("cells").unwrap();
        let channel = octet(record, "current_channel");
        let speech = octet(record, "speech_version");
        let (info, information) = information(record);
        let msg = gsm0808_create_handover_required(&Gsm0808HandoverRequired {
            cause: code,
            cil: c_cells(&cells),
            current_channel_type_1: channel,
            speech_version_used: speech,
            old_bss_to_new_bss_info: info,
        });
        assert_eq!(built(msg), expected);
        let Some(cause) = cause(code) else { return };
        let cells = match CellIdentifierList::decode(&cells) {
            Ok(cells) => cells,
            Err(error) => {
                // A list without cells, which C sends.
                assert_eq!((error, cells.len()), (CellIdentifierError::Truncated, 1));
                empty += 1;
                return;
            }
        };
        let ours = HandoverRequired {
            cause,
            cells,
            current_channel: channel.map(CurrentChannelType1),
            speech_version: speech.map(|code| PermittedSpeech::from_code(code).unwrap()),
            old_bss_to_new_bss: information,
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&expected));
    });
    // Lists of 125 to 127 LACs, and an empty list of each of five kinds.
    assert_eq!((too_long, empty), (3, 5));
}

#[test]
fn messages_with_a_cause_or_nothing_match_c() {
    replay("handover_required_reject", |record| {
        let code = record.number("cause").unwrap();
        let params = Gsm0808HandoverRequiredReject { cause: code };
        let msg = gsm0808_create_handover_required_reject(&params);
        assert_eq!(built(msg), record.message);
        if let Some(cause) = cause(code) {
            let ours = HandoverRequiredReject { cause }.encode().unwrap();
            assert_eq!(Some(ours.as_slice()), octets(&record.message));
        } else {
            assert!((0x80..=0xff).contains(&code));
        }
    });
    replay("handover_detect", |record| {
        assert_eq!(built(gsm0808_create_handover_detect()), record.message);
        let ours = HandoverDetect.encode().unwrap();
        assert_eq!(Some(ours.as_slice()), octets(&record.message));
    });
    replay("handover_succeeded", |record| {
        assert_eq!(built(gsm0808_create_handover_succeeded()), record.message);
        let ours = HandoverSucceeded.encode().unwrap();
        assert_eq!(Some(ours.as_slice()), octets(&record.message));
    });
}

#[test]
fn handover_request_matches_c_but_for_classmark_1() {
    let [mut too_long, mut corrected, mut missing_key] = [0; 3];
    let [mut classmark, mut unchecked] = [0; 2];
    replay("handover_request", |record| {
        let hex = |key: &str| record.hex(key).unwrap_or_default();
        let channel = hex("channel_type");
        let encryption = hex("encryption");
        let classmark1 = octet(record, "classmark1");
        let classmark2 = hex("classmark2");
        let mut body = elements(record);
        if let (Some(octet), true, Some(body)) = (classmark1, classmark2.is_empty(), &mut body) {
            // LB-083: 3.2.2.30 has no length octet.
            let at = 1 + 2 + channel.len() + 2 + encryption.len();
            assert_eq!(body[at..at + 3], [0x1d, 1, octet]);
            body.remove(at + 1);
            corrected += 1;
        }
        let expected = body.and_then(|body| with_elements(body, &mut too_long));

        let mut ct = Gsm0808ChannelType::default();
        assert!(gsm0808_dec_channel_type(&mut ct, &channel) > 0);
        let (serving, our_serving) = cell(record, "serving");
        let (target, our_target) = cell(record, "target");
        let (info, information) = information(record);
        let (scl, our_codecs) = codecs(record);
        let code = record.number("cause").unwrap();
        let params = Gsm0808HandoverRequest {
            channel_type: ct,
            encryption_information: Gsm0808EncryptInfo {
                perm_algo: (1..=8)
                    .filter(|algo| encryption[0] >> (algo - 1) & 1 == 1)
                    .collect(),
                key: encryption[1..].to_vec(),
            },
            classmark_information: OsmoGsm48Classmark {
                classmark1,
                classmark2: classmark2.clone(),
                classmark3: hex("classmark3"),
            },
            cell_identifier_serving: serving,
            cell_identifier_target: target,
            cause: code,
            current_channel_type_1: octet(record, "current_channel"),
            speech_version_used: octet(record, "speech_version").unwrap(),
            chosen_encryption_algorithm_serving: octet(record, "chosen_algorithm").unwrap(),
            old_bss_to_new_bss_info: info,
            old_bss_to_new_bss_info_raw: hex("raw"),
            imsi: record.get("imsi").map(|imsi| imsi.as_bytes().to_vec()),
            aoip_transport_layer: address(record),
            codec_list_msc_preferred: scl,
            call_id: record.number("call_id"),
            global_call_reference: hex("gcr"),
            kc128: kc128(record),
        };
        assert_eq!(built(gsm0808_create_handover_request(&params)), expected);

        if !known_codecs(record, &["codecs"]) {
            return;
        }
        let imsi = match record.get("imsi").map(str::parse) {
            None => None,
            Some(Ok(imsi)) => Some(imsi),
            Some(Err(_)) => {
                // TD-019: C names another subscriber.
                unchecked += 1;
                return;
            }
        };
        // What the MSC passes on is there if it isn't empty, as in C.
        let raw = record.hex("raw").filter(|raw| !raw.is_empty());
        let ours = HandoverRequest {
            cause: cause(code),
            classmark3: record.hex("classmark3"),
            current_channel: octet(record, "current_channel").map(CurrentChannelType1),
            speech_version: PermittedSpeech::from_code(params.speech_version_used),
            algorithm: ChosenEncryptionAlgorithm::from_code(
                params.chosen_encryption_algorithm_serving,
            ),
            old_bss_to_new_bss: raw.or(information.map(|value| value.encode())),
            imsi,
            address: address(record).map(AoipTransportAddress),
            codecs: our_codecs,
            call_identifier: params.call_id.map(CallIdentifier),
            kc128: params.kc128.map(Kc128::new),
            global_call_reference: record
                .hex("gcr")
                .map(|value| GlobalCallReference::decode(&value).unwrap()),
            ..HandoverRequest::new(
                ChannelType::decode(&channel).unwrap(),
                EncryptionInformation::decode(&encryption).unwrap(),
                match classmark1 {
                    Some(octet) if classmark2.is_empty() => HandoverClassmark::One(octet),
                    _ => HandoverClassmark::Two(classmark2.clone()),
                },
                our_serving,
                our_target,
            )
        };
        let result = ours.encode();
        if encryption[0] & 0x10 != 0 && params.kc128.is_none() {
            // TD-018, as for the classmarks below.
            assert_eq!(result, Err(MessageError::MissingKc128));
            missing_key += 1;
        } else if classmark2.len() == 1 || classmark2.is_empty() && classmark1.is_none() {
            let len = classmark2.len();
            assert_eq!(result, Err(MessageError::Classmark2Length(len)));
            classmark += 1;
        } else {
            assert_eq!(result.ok().as_deref(), octets(&expected));
        }
    });
    // 219 and 220 octets of raw information or codecs.
    assert_eq!((too_long, corrected, missing_key), (4, 3, 2));
    // With each of 3 lengths of Classmark 3: one octet with and without Classmark 1, or none.
    assert_eq!(classmark, 9);
    // All but the 5 IMSIs of 6 to 15 digits.
    assert_eq!(unchecked, 9);
}

#[test]
fn handover_request_acknowledge_matches_c_but_for_the_channel() {
    let mut too_long = 0;
    replay("handover_request_ack", |record| {
        let expected = fitting(record, &mut too_long);
        let (scl, codecs) = codecs(record);
        let (sc, codec) = codec(record);
        let params = Gsm0808HandoverRequestAck {
            l3_info: record.hex("message").unwrap_or_default(),
            chosen_channel: octet(record, "chosen_channel"),
            chosen_encr_alg: octet(record, "chosen_algorithm").unwrap(),
            chosen_speech_version: octet(record, "speech_version").unwrap(),
            speech_codec_chosen: sc,
            aoip_transport_layer: address(record),
            codec_list_bss_supported: scl.unwrap_or_default(),
        };
        let msg = gsm0808_create_handover_request_ack2(&params);
        assert_eq!(built(msg), expected);
        if !known_codecs(record, &["codec", "codecs"]) {
            return;
        }
        let message = params.l3_info;
        let no_message = message.is_empty();
        let ours = HandoverRequestAcknowledge {
            message,
            channel: params.chosen_channel.map(ChosenChannel),
            algorithm: ChosenEncryptionAlgorithm::from_code(params.chosen_encr_alg),
            speech_version: PermittedSpeech::from_code(params.chosen_speech_version),
            address: params.aoip_transport_layer.map(AoipTransportAddress),
            codecs,
            codec,
        }
        .encode();
        if no_message {
            // C leaves out the element, though 3.2.1.10 has it as mandatory.
            assert_eq!(ours.unwrap(), [0, 5, 0x12, 0x17, 0, 0x21, 0]);
            assert_eq!(octets(&expected), Some(&[0, 3, 0x12, 0x21, 0][..]));
        } else {
            assert_eq!(ours.ok().as_deref(), octets(&expected));
        }
    });
    // 253 to 255 octets of layer 3 message, and 239 codecs.
    assert_eq!(too_long, 4);

    let mut too_long = 0;
    replay("handover_request_ack_old", |record| {
        let message = record.hex("message").unwrap();
        let channel = octet(record, "chosen_channel").unwrap();
        let algorithm = octet(record, "chosen_algorithm").unwrap();
        let speech = octet(record, "speech_version").unwrap();
        let mut body = elements(record).unwrap();
        // LB-084: C's own argument, the channel, isn't there.
        let at = match message.len() {
            0 => 1,
            len => 1 + 2 + len,
        };
        assert_ne!(body.get(at), Some(&0x21));
        body.splice(at..at, [0x21, channel]);
        let expected = with_elements(body, &mut too_long);
        let msg = gsm0808_create_handover_request_ack(&message, channel, algorithm, speech);
        assert_eq!(built(msg), expected);
    });
    // 251 to 255 octets of layer 3 message.
    assert_eq!(too_long, 5);
}

#[test]
fn handover_command_matches_c_unless_it_is_too_long() {
    let mut too_long = 0;
    replay("handover_command", |record| {
        let message = record.hex("message").unwrap();
        let (c_cell, cell) = cell(record, "cell_id");
        let raw = record.hex("raw").filter(|raw| !raw.is_empty());
        let expected = if raw.as_ref().is_some_and(|raw| raw.len() > 255) {
            // LB-078: C cuts this to what its wrapped length octet says.
            let kept = record.message.as_ref().unwrap().octets.len() - 9;
            assert_eq!(kept, raw.as_ref().unwrap().len() - 256);
            too_long += 1;
            None
        } else {
            fitting(record, &mut too_long)
        };
        let msg = gsm0808_create_handover_command(&Gsm0808HandoverCommand {
            l3_info: message.clone(),
            cell_identifier: c_cell,
            new_bss_to_old_bss_info_raw: raw.clone().unwrap_or_default(),
        });
        assert_eq!(built(msg), expected);
        let ours = HandoverCommand {
            message,
            cell: (c_cell.id_discr != CELL_IDENT_NO_CELL).then_some(cell),
            new_bss_to_old_bss: raw,
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&expected));
    });
    // 253 to 255 octets of layer 3 message, and 249 to 260 of information.
    assert_eq!(too_long, 15);
}

#[test]
fn handover_complete_has_the_rr_cause_and_channel_of_the_specification() {
    let [mut too_long, mut causes, mut channels] = [0; 3];
    replay("handover_complete", |record| {
        let rr_cause = octet(record, "rr_cause");
        let channel = octet(record, "chosen_channel");
        let status = octet(record, "lcls_status");
        let mut body = elements(record);
        if let Some(body) = &mut body {
            if let Some(cause) = rr_cause {
                // LB-082: 3.2.2.22 has no length octet.
                assert_eq!(body[1..4], [0x15, 1, cause]);
                body.remove(2);
                causes += 1;
            }
            if let Some(channel) = channel {
                // LB-085: 3.2.1.12 has it before the LCLS-BSS-Status.
                let at = body.len() - if status.is_some() { 2 } else { 0 };
                body.splice(at..at, [0x21, channel]);
                channels += 1;
            }
        }
        let expected = body.and_then(|body| with_elements(body, &mut too_long));
        let (scl, codecs) = codecs(record);
        let (sc, codec) = codec(record);
        let algorithm = octet(record, "chosen_algorithm");
        let msg = gsm0808_create_handover_complete(&Gsm0808HandoverComplete {
            rr_cause,
            speech_codec_chosen: sc,
            codec_list_bss_supported: scl.unwrap_or_default(),
            chosen_encr_alg: algorithm,
            chosen_channel: channel,
            lcls_bss_status: status,
        });
        assert_eq!(built(msg), expected);
        // The preferred API can't send a status of 0xff (TD-018).
        if !known_codecs(record, &["codec", "codecs"]) || status == Some(0xff) {
            return;
        }
        let ours = HandoverComplete {
            rr_cause,
            codec,
            codecs,
            algorithm: algorithm.and_then(ChosenEncryptionAlgorithm::from_code),
            channel: channel.map(ChosenChannel),
            lcls_status: status.map(|code| LclsBssStatus::from_code(code).unwrap()),
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&expected));
    });
    // 3 + n octets, and 2 more each with an RR cause and a channel, for n from 245 to 252.
    assert_eq!((too_long, causes, channels), (2 + 2 + 4, 48, 48));
}

#[test]
fn handover_failure_has_the_rr_cause_of_the_specification() {
    let [mut too_long, mut causes] = [0; 2];
    replay("handover_failure", |record| {
        let code = record.number("cause").unwrap();
        let rr_cause = octet(record, "rr_cause");
        let mut body = elements(record);
        if let (Some(body), Some(cause)) = (&mut body, rr_cause) {
            // LB-082, after a cause of one octet.
            assert_eq!(body[4..7], [0x15, 1, cause]);
            body.remove(5);
            causes += 1;
        }
        let expected = body.and_then(|body| with_elements(body, &mut too_long));
        let (scl, codecs) = codecs(record);
        let msg = gsm0808_create_handover_failure(&Gsm0808HandoverFailure {
            cause: code,
            rr_cause,
            codec_list_bss_supported: scl.unwrap_or_default(),
        });
        assert_eq!(built(msg), expected);
        let Some(cause) = cause(code) else { return };
        if known_codecs(record, &["codecs"]) {
            let ours = HandoverFailure {
                cause,
                rr_cause,
                codecs,
            };
            assert_eq!(ours.encode().ok().as_deref(), octets(&expected));
        }
    });
    // 6 + n octets, and 2 more with an RR cause, for n from 244 to 250.
    assert_eq!((too_long, causes), (4, 13));
}

#[test]
fn handover_performed_matches_c() {
    replay("handover_performed", |record| {
        let code = record.number("cause").unwrap();
        let (c_cell, cell) = cell(record, "cell_id");
        let [channel, algorithm, speech, status] = [
            "chosen_channel",
            "chosen_algorithm",
            "speech_version",
            "lcls_status",
        ]
        .map(|key| octet(record, key));
        let (sc, codec) = codec(record);
        let msg = gsm0808_create_handover_performed(&Gsm0808HandoverPerformed {
            cause: code,
            cell_id: c_cell,
            chosen_channel: channel,
            chosen_encr_alg: algorithm,
            speech_version_chosen: speech,
            speech_codec_chosen: sc,
            lcls_bss_status: status,
        });
        assert_eq!(built(msg), record.message);
        let Some(cause) = cause(code) else { return };
        if !known_codecs(record, &["codec"]) || status == Some(0xff) {
            return;
        }
        let ours = HandoverPerformed {
            cause,
            cell,
            channel: channel.map(ChosenChannel),
            algorithm: algorithm.and_then(ChosenEncryptionAlgorithm::from_code),
            speech_version: speech.map(|code| PermittedSpeech::from_code(code).unwrap()),
            codec,
            lcls_status: status.map(|code| LclsBssStatus::from_code(code).unwrap()),
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&record.message));
    });
}

/// The corrected messages parse into the elements that went in. C's definition table reads
/// the octets C sends as other elements.
#[test]
fn corrected_messages_parse_back() {
    use osmocore_rs::gsm::tlv::parse;

    let complete = HandoverComplete {
        rr_cause: Some(0x65),
        channel: Some(ChosenChannel(0x98)),
        ..HandoverComplete::default()
    };
    let encoded = complete.encode().unwrap();
    let (elements, count) = parse(&BSSMAP_ELEMENTS, &encoded[3..], [None, None]).unwrap();
    assert_eq!(count, 2);
    let get = |id: ElementId| elements.get(id.code());
    assert_eq!(get(ElementId::RrCause), Some(&[0x65][..]));
    assert_eq!(get(ElementId::ChosenChannel), Some(&[0x98][..]));
    // LB-082 and LB-083: a receiver takes C's length octet for the value.
    for id in [ElementId::RrCause, ElementId::ClassmarkInformationType1] {
        let c = [id.code(), 1, ElementId::ChosenChannel.code()];
        let parsed = parse(&BSSMAP_ELEMENTS, &c[..2], [None, None]).unwrap();
        assert_eq!(parsed.0.get(id.code()), Some(&[1][..]));
        assert!(parse(&BSSMAP_ELEMENTS, &c, [None, None]).is_err());
    }
}

#[test]
fn old_bss_to_new_bss_information_ignores_what_it_does_not_know() {
    type Information = OldBssToNewBssInformation;
    assert_eq!(Information::decode(&[]), Ok(Information::default()));
    // A spare flag, an unknown field element, and a channel type that's too short.
    let value = [0x01, 0x02, 0xf9, 0xff, 0x0d, 0x01, 0x00, 0x02, 0x01, 0x01];
    let extra = ExtraInformation {
        preemption: true,
        location: false,
        no_umts_handover: false,
    };
    let expected = Information {
        extra: Some(extra),
        ..Information::default()
    };
    assert_eq!(Information::decode(&value), Ok(expected));
    // An MCC that isn't decimal, then a field element that's cut off.
    let plmn = [0x95, 0xff, 0xff, 0xff];
    assert_eq!(Information::decode(&plmn), Ok(Information::default()));
    assert!(Information::decode(&[0x01, 0x02, 0x00]).is_err());
}

#[test]
fn handover_request_takes_classmarks_that_c_has_room_for() {
    let mut params = Gsm0808HandoverRequest {
        channel_type: Gsm0808ChannelType {
            ch_indctr: GSM0808_CHAN_SIGN,
            ..Gsm0808ChannelType::default()
        },
        encryption_information: Gsm0808EncryptInfo {
            perm_algo: vec![5],
            key: vec![0xab; 8],
        },
        cell_identifier_serving: cell_of_lac(1),
        cell_identifier_target: cell_of_lac(2),
        kc128: Some([0xab; 16]),
        ..Gsm0808HandoverRequest::default()
    };
    params.classmark_information.classmark2 = vec![0; 3];
    params.classmark_information.classmark3 = vec![0; 14];
    assert!(gsm0808_create_handover_request(&params).is_some());
    let text = format!("{params:?}");
    assert!(!text.contains("171") && !text.contains("ab, "), "{text}");
    params.classmark_information.classmark3.push(0);
    assert!(gsm0808_create_handover_request(&params).is_none());
    params.classmark_information.classmark3.clear();
    params.classmark_information.classmark2.push(0);
    assert!(gsm0808_create_handover_request(&params).is_none());
    params.classmark_information.classmark2.clear();
    // C aborts for over 32 characters.
    params.imsi = Some(vec![b'1'; 33]);
    assert!(gsm0808_create_handover_request(&params).is_none());
}

fn cell_of_lac(lac: u8) -> Gsm0808CellId {
    let mut cell = Gsm0808CellId::default();
    assert!(gsm0808_dec_cell_id(&mut cell, &[5, 0, lac]) > 0);
    cell
}

//! The builders of messages, against C. Where C is wrong, the expected message comes from 3GPP
//! TS 48.008 or C's documentation, and each test counts the records that differ.

use crate::message_fixture::{Fixture, MESSAGES, Message, Record};
use osmocore_rs::base::msgb::Msgb;
use osmocore_rs::compat::gsm0808::*;
use osmocore_rs::compat::gsm23003::{OsmoCellGlobalId, OsmoLocationAreaId, OsmoPlmnId};
use osmocore_rs::compat::gsm29205::OsmoGcrParsed;
use osmocore_rs::gsm::auth::Kc128;
use osmocore_rs::gsm::gsm0808::*;
use osmocore_rs::gsm::gsm23003::{Cgi, Lai, Mcc, Mnc, Plmn};
use osmocore_rs::gsm::tlv::parse;
use std::net::SocketAddr;

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0808/message_vectors.ndjson");

/// Runs `check` on every record of these kinds.
pub fn replay_from(fixture: &Fixture, text: &str, kinds: &[&str], mut check: impl FnMut(&Record)) {
    for kind in kinds {
        assert!(fixture.sections.iter().any(|(name, ..)| name == kind));
    }
    fixture
        .validate(text)
        .iter()
        .filter(|record| kinds.contains(&record.kind))
        .for_each(&mut check);
}

fn replay(kinds: &[&str], check: impl FnMut(&Record)) {
    replay_from(&MESSAGES, FIXTURE, kinds, check);
}

/// A message of this crate as the fixture has them.
pub fn built(msg: Option<Msgb>) -> Option<Message> {
    let msg = msg?;
    let [_, _, l3, l4] = msg.layer_offsets();
    let start = msg.data_offset();
    Some(Message {
        l3: l3.map(|offset| offset - start),
        l4: l4.map(|offset| offset - start),
        octets: msg.data().to_vec(),
    })
}

/// C's message, or `None` for one that its length octet can't count (LB-078), which adds one
/// to `corrected`.
fn fitting(record: &Record, corrected: &mut usize) -> Option<Message> {
    let message = record.message.clone()?;
    // C also cuts a layer 3 message whose own length octet wraps.
    let cut = ["complete_layer3", "dtap"].contains(&record.kind)
        && record.hex("message").unwrap().len() > 255;
    if cut || message.octets.len() > 2 + 255 && !record.kind.starts_with("dtap") {
        *corrected += 1;
        return None;
    }
    Some(message)
}

/// The octets of a message.
pub fn octets(message: &Option<Message>) -> Option<&[u8]> {
    message.as_ref().map(|message| message.octets.as_slice())
}

/// The `N` numbers of an argument with dots between them.
pub fn numbers<const N: usize>(text: &str) -> [u16; N] {
    let numbers: Vec<_> = text.split('.').map(|n| n.parse().unwrap()).collect();
    numbers.try_into().unwrap()
}

pub fn c_plmn(mcc: u16, mnc: u16, three_digits: u16) -> OsmoPlmnId {
    OsmoPlmnId {
        mcc,
        mnc,
        mnc_3_digits: three_digits == 1,
    }
}

pub fn plmn(c: &OsmoPlmnId) -> Plmn {
    let mnc = Mnc::new(c.mnc, c.mnc_3_digits).unwrap();
    Plmn::new(Mcc::new(c.mcc).unwrap(), mnc)
}

/// A codec list argument for both APIs. A codec of unknown type has none in the preferred one.
pub fn codecs(record: &Record) -> (Option<Vec<Gsm0808SpeechCodec>>, Option<SpeechCodecList>) {
    match record.get("codecs") {
        None => (None, None),
        Some("!") => {
            let unknown = Gsm0808SpeechCodec {
                fi: true,
                codec_type: 5,
                ..Gsm0808SpeechCodec::default()
            };
            (Some(vec![unknown]), None)
        }
        Some(_) => {
            let value = record.hex("codecs").unwrap();
            let mut scl = Vec::new();
            assert!(gsm0808_dec_speech_codec_list(&mut scl, &value) >= 0);
            (Some(scl), Some(SpeechCodecList::decode(&value).unwrap()))
        }
    }
}

pub fn address(record: &Record) -> Option<SocketAddr> {
    let value = record.hex("address")?;
    Some(AoipTransportAddress::decode(&value).unwrap().0)
}

pub fn kc128(record: &Record) -> Option<[u8; 16]> {
    Some(record.hex("kc128")?.try_into().unwrap())
}

#[test]
fn fixture_is_well_formed() {
    MESSAGES.check_corruptions(FIXTURE);
}

#[test]
fn complete_layer_3_matches_c_unless_it_is_too_long() {
    let mut corrected = 0;
    replay(&["complete_layer3"], |record| {
        let expected = fitting(record, &mut corrected);
        let message = record.hex("message").unwrap();
        let [mcc, mnc, three_digits, lac, cell_identity] = numbers(record.get("cell").unwrap());
        let cell = OsmoCellGlobalId {
            lai: OsmoLocationAreaId {
                plmn: c_plmn(mcc, mnc, three_digits),
                lac,
            },
            cell_identity,
        };
        let (scl, codecs) = codecs(record);
        let msg = gsm0808_create_layer3_2(&message, &cell, scl.as_deref());
        assert_eq!(built(msg), expected);
        if scl.is_some() && codecs.is_none() {
            return;
        }
        let ours = CompleteLayer3Information {
            cell: CellIdentifier::Cgi(Cgi {
                lai: Lai {
                    plmn: plmn(&cell.lai.plmn),
                    lac,
                },
                ci: cell_identity,
            }),
            message,
            codecs,
        };
        match ours.encode() {
            Ok(ours) => assert_eq!(Some(ours.as_slice()), octets(&expected)),
            Err(error) => {
                assert!(matches!(error, MessageError::TooLong(256..)), "{error}");
                assert_eq!(expected, None);
            }
        }
    });
    // L3 messages of 243 to 300 octets, and one of 239 with codecs.
    assert_eq!(corrected, 59);
}

#[test]
fn messages_without_elements_match_c() {
    let kinds = ["reset", "reset_ack", "clear_complete", "classmark_request"];
    replay(&kinds, |record| {
        let (msg, ours) = match record.kind {
            "reset" => {
                let cause = CauseCode::EquipmentFailure.into();
                (gsm0808_create_reset(), Reset { cause }.encode())
            }
            "reset_ack" => (gsm0808_create_reset_ack(), ResetAcknowledge.encode()),
            "clear_complete" => (gsm0808_create_clear_complete(), ClearComplete.encode()),
            _ => (
                gsm0808_create_classmark_request(),
                ClassmarkRequest.encode(),
            ),
        };
        assert_eq!(built(msg), record.message);
        assert_eq!(Some(ours.unwrap().as_slice()), octets(&record.message));
    });
}

#[test]
fn messages_with_a_cause_match_c() {
    let kinds = [
        "clear_request",
        "clear_command_old",
        "clear_command",
        "cipher_reject",
        "cipher_reject_ext",
        "sapi_reject",
    ];
    replay(&kinds, |record| {
        let cause = || record.number::<u16>("cause").unwrap();
        let octet = || cause() as u8;
        // One-octet causes that aren't (TD-018) can't be built.
        let preferred = || Cause::from_octet(octet());
        let (msg, ours) = match record.kind {
            "clear_request" => (
                gsm0808_create_clear_rqst(octet()),
                preferred().map(|cause| ClearRequest { cause }.encode()),
            ),
            "clear_command_old" => (
                gsm0808_create_clear_command(octet()),
                preferred().map(|cause| ClearCommand { cause, csfb: false }.encode()),
            ),
            "clear_command" => {
                let csfb = record.get("csfb") == Some("1");
                (
                    gsm0808_create_clear_command2(octet(), csfb),
                    preferred().map(|cause| ClearCommand { cause, csfb }.encode()),
                )
            }
            "cipher_reject" => (
                gsm0808_create_cipher_reject(octet()),
                preferred().map(|cause| CipherModeReject { cause }.encode()),
            ),
            "cipher_reject_ext" => {
                let class = CauseClass::from_code(record.number("class").unwrap()).unwrap();
                let extension = record.number("extension").unwrap();
                let cause = Cause::national(class, extension);
                (
                    gsm0808_create_cipher_reject_ext(class, extension),
                    Some(CipherModeReject { cause }.encode()),
                )
            }
            _ => {
                let link_id = record.number("link_id").unwrap();
                let value = cause().to_be_bytes();
                let value = if value[0] == 0 { &value[1..] } else { &value };
                let reject = SapiNReject {
                    dlci: Dlci(link_id),
                    cause: Cause::decode(value).unwrap(),
                };
                (
                    gsm0808_create_sapi_reject_cause(link_id, cause()),
                    Some(reject.encode()),
                )
            }
        };
        assert_eq!(built(msg), record.message);
        if let Some(ours) = ours {
            assert_eq!(Some(ours.unwrap().as_slice()), octets(&record.message));
        } else {
            assert!(octet() >= 0x80);
        }
    });
}

#[test]
fn cipher_mode_command_matches_c_unless_it_is_too_long() {
    let mut corrected = 0;
    let mut missing_key = 0;
    replay(&["cipher_command"], |record| {
        let expected = fitting(record, &mut corrected);
        let value = record.hex("encryption").unwrap();
        let mode = record.hex("mode").map(|mode| mode[0]);
        let command = Gsm0808CipherModeCommand {
            ei: Gsm0808EncryptInfo {
                perm_algo: (1..=8)
                    .filter(|algo| value[0] >> (algo - 1) & 1 == 1)
                    .collect(),
                key: value[1..].to_vec(),
            },
            cipher_response_mode: mode,
            kc128: kc128(record),
        };
        assert_eq!(built(gsm0808_create_cipher2(&command)), expected);
        if command.kc128.is_none() {
            assert_eq!(built(gsm0808_create_cipher(&command.ei, mode)), expected);
        }
        // The preferred API has neither spare bits in the mode nor the elements of TD-015.
        let Ok(encryption) = EncryptionInformation::decode(&value) else {
            return;
        };
        if mode.is_some_and(|mode| mode > 1) {
            return;
        }
        let a5_4 = value[0] & 0x10 != 0;
        let ours = CipherModeCommand {
            encryption,
            imeisv: mode.map(|mode| mode == 1),
            kc128: command.kc128.map(Kc128::new),
        }
        .encode();
        if a5_4 && command.kc128.is_none() {
            assert_eq!(ours, Err(MessageError::MissingKc128));
            missing_key += 1;
        } else {
            assert_eq!(Some(ours.unwrap().as_slice()), octets(&expected));
        }
    });
    assert_eq!((corrected, missing_key), (1, 3));
}

#[test]
fn cipher_mode_complete_has_the_contents_of_the_specification() {
    let mut corrected = 0;
    replay(&["cipher_complete"], |record| {
        let layer3 = record.hex("message");
        let algorithm: u8 = record.number("algorithm").unwrap();
        let c = record.message.clone().unwrap();
        let contents = match &layer3 {
            Some(layer3) if layer3.len() > 2 => {
                // LB-077: C has the whole message, or its start if the length octet wraps.
                let len = usize::from(layer3.len() as u8);
                assert_eq!(c.octets[5..][..len], layer3[..len]);
                corrected += 1;
                Some(&layer3[2..])
            }
            _ => None,
        };
        // TS 48.008 3.1.14.1 and 3.2.1.31: octets 3 up to n.
        let mut elements = vec![0x55];
        let mut l4 = None;
        if let Some(contents) = contents {
            elements.extend([0x20, contents.len() as u8]);
            elements.extend(contents);
            l4 = Some(2 + elements.len());
        }
        if algorithm > 0 {
            elements.extend([0x2c, algorithm]);
        }
        let expected = (elements.len() <= 255).then(|| Message {
            l3: Some(0),
            l4,
            octets: [&[0, elements.len() as u8], elements.as_slice()].concat(),
        });
        if contents.is_none() {
            assert_eq!(expected.as_ref(), Some(&c));
        }
        let msg = gsm0808_create_cipher_complete(layer3.as_deref(), algorithm);
        assert_eq!(built(msg), expected);

        let chosen = ChosenEncryptionAlgorithm::from_code(algorithm);
        if chosen.is_none() && algorithm != 0 {
            return;
        }
        let ours = CipherModeComplete {
            layer3_contents: layer3.as_deref().and_then(CipherModeComplete::contents_of),
            algorithm: chosen,
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&expected));
        // With the whole message in place of its contents, it's what C sends.
        if let Some(layer3) = layer3.filter(|layer3| (3..=250).contains(&layer3.len())) {
            let ours = CipherModeComplete {
                layer3_contents: Some(layer3),
                ..ours
            };
            assert_eq!(ours.encode().unwrap(), c.octets);
        }
    });
    assert_eq!(corrected, 35);
}

#[test]
fn classmark_update_matches_c_unless_it_is_too_long() {
    let mut corrected = 0;
    let mut valid = 0;
    replay(&["classmark_update"], |record| {
        let expected = fitting(record, &mut corrected);
        let classmark2 = record.hex("classmark2").unwrap();
        let classmark3 = record.hex("classmark3");
        let msg = gsm0808_create_classmark_update(&classmark2, classmark3.as_deref());
        assert_eq!(built(msg), expected);
        let [len2, len3] = [classmark2.len(), classmark3.as_ref().map_or(1, Vec::len)];
        let ours = ClassmarkUpdate {
            classmark2,
            classmark3,
        }
        .encode();
        // TS 48.008 3.2.1.29 and 3.2.2.20. C takes any length (TD-018).
        if !(2..=3).contains(&len2) {
            assert_eq!(ours, Err(MessageError::Classmark2Length(len2)));
        } else if !(1..=32).contains(&len3) {
            assert_eq!(ours, Err(MessageError::Classmark3Length(len3)));
        } else {
            assert_eq!(Some(ours.unwrap().as_slice()), octets(&expected));
            valid += 1;
        }
    });
    assert_eq!((corrected, valid), (11, 10));
}

#[test]
fn lcls_messages_match_c_but_for_a_break_request() {
    let mut corrected = 0;
    let kinds = ["lcls_control", "lcls_control_ack", "lcls_notification"];
    replay(&kinds, |record| {
        let number = |key: &str| record.number::<u8>(key).unwrap();
        let mut expected = record.message.clone();
        let (msg, ours) = match record.kind {
            "lcls_control" => {
                let (config, control) = (number("config"), number("control"));
                let ours = LclsConnectControl {
                    configuration: LclsConfiguration::from_code(config),
                    control: LclsConnectionStatusControl::from_code(control),
                };
                let known = (config == 0xff || ours.configuration.is_some())
                    && (control == 0xff || ours.control.is_some());
                (
                    gsm0808_create_lcls_conn_ctrl(config, control),
                    known.then(|| ours.encode()),
                )
            }
            "lcls_control_ack" => (
                gsm0808_create_lcls_conn_ctrl_ack(number("status")),
                LclsBssStatus::from_code(number("status"))
                    .map(|status| LclsConnectControlAck { status }.encode()),
            ),
            _ => {
                let break_request = number("break") == 1;
                let status = number("status");
                let ours = if break_request {
                    // LB-080: C has both elements, TS 48.008 3.2.1.93 allows one.
                    let c = expected.as_mut().unwrap();
                    assert_eq!(c.octets, [0, 4, 0x76, 0x8d, status, 0x8e]);
                    c.octets = vec![0, 2, 0x76, 0x8e];
                    corrected += 1;
                    Some(LclsNotification::BreakRequest)
                } else {
                    LclsBssStatus::from_code(status).map(LclsNotification::Status)
                };
                (
                    gsm0808_create_lcls_notification(status, break_request),
                    ours.map(|ours| ours.encode()),
                )
            }
        };
        assert_eq!(built(msg), expected);
        match ours {
            Some(Err(error)) => {
                assert_eq!(error, MessageError::NoElement);
                assert_eq!(expected, None);
            }
            Some(Ok(ours)) => assert_eq!(Some(ours.as_slice()), octets(&expected)),
            None => {}
        }
    });
    assert_eq!(corrected, 9);
}

/// The LCLS argument for both APIs.
fn lcls(record: &Record) -> (Option<OsmoLcls>, Option<Lcls>) {
    let Some(text) = record.get("lcls") else {
        return (None, Some(Lcls::default()));
    };
    if text == "!" {
        let gcr = OsmoGcrParsed {
            net_len: 2,
            net: [1, 2, 3, 4, 0],
            node: 0xfeed,
            cr: [5, 6, 7, 8, 9],
        };
        let broken = OsmoLcls {
            config: 1,
            control: 0,
            gcr,
            gcr_available: true,
            corr_needed: false,
        };
        return (Some(broken), None);
    }
    let value = record.hex("lcls").unwrap();
    let (elements, _) = parse(&BSSMAP_ELEMENTS, &value, [None, None]).unwrap();
    let mut lcls = OsmoLcls {
        config: 0xff,
        control: 0xff,
        gcr: OsmoGcrParsed::default(),
        gcr_available: false,
        corr_needed: true,
    };
    assert!(gsm0808_dec_lcls(&mut lcls, &elements) > 0);
    (Some(lcls), Some(Lcls::from_elements(&elements)))
}

#[test]
fn assignment_request_matches_c_unless_it_is_broken() {
    let mut corrected = 0;
    let mut broken = 0;
    replay(&["assignment_request"], |record| {
        let mut expected = fitting(record, &mut corrected);
        let channel = record.hex("channel_type").unwrap();
        let mut ct = Gsm0808ChannelType::default();
        assert!(gsm0808_dec_channel_type(&mut ct, &channel) > 0);
        let (circuit, call) = (record.number("cic"), record.number("call_id"));
        let (address, key) = (address(record), kc128(record));
        let (scl, codecs) = codecs(record);
        let (c_lcls, lcls) = lcls(record);
        if lcls.is_none() {
            // LB-073: the element's tag and an unset length octet.
            assert_eq!(expected.unwrap().octets[9..11], [0x89, 0x00]);
            expected = None;
            broken += 1;
        }
        let msg = gsm0808_create_ass2(
            &ct,
            circuit,
            address.as_ref(),
            scl.as_deref(),
            call,
            key.as_ref(),
            c_lcls.as_ref(),
        );
        assert_eq!(built(msg), expected);
        if key.is_none() && c_lcls.is_none() {
            let msg = gsm0808_create_ass(&ct, circuit, address.as_ref(), scl.as_deref(), call);
            assert_eq!(built(msg), expected);
        }
        let Some(lcls) = lcls else { return };
        if scl.is_some() && codecs.is_none() {
            return;
        }
        let ours = AssignmentRequest {
            channel_type: ChannelType::decode(&channel).unwrap(),
            circuit: circuit.map(CircuitIdentityCode),
            address: address.map(AoipTransportAddress),
            codecs,
            call_identifier: call.map(CallIdentifier),
            kc128: key.map(Kc128::new),
            lcls,
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&expected));
    });
    assert_eq!((corrected, broken), (4, 1));
}

#[test]
fn assignment_results_match_c_unless_they_are_too_long() {
    let mut corrected = 0;
    replay(&["assignment_complete", "assignment_failure"], |record| {
        let expected = fitting(record, &mut corrected);
        let (scl, codecs) = codecs(record);
        let rr_cause = record.hex("rr_cause").map(|cause| cause[0]);
        let mut known = scl.is_none() || codecs.is_some();
        let ours = if record.kind == "assignment_failure" {
            let cause = record.number("cause").unwrap();
            let msg = gsm0808_create_ass_fail(cause, rr_cause, scl.as_deref());
            assert_eq!(built(msg), expected);
            if scl.is_none() {
                let msg = gsm0808_create_assignment_failure(cause, rr_cause);
                assert_eq!(built(msg), expected);
            }
            let Some(cause) = Cause::from_octet(cause) else {
                return;
            };
            AssignmentFailure {
                cause,
                rr_cause,
                codecs,
            }
            .encode()
        } else {
            let number = |key: &str| record.number::<u8>(key).unwrap();
            let [channel, algorithm, speech, status] =
                ["channel", "algorithm", "speech", "status"].map(number);
            let address = address(record);
            let codec = match record.get("codec") {
                None => None,
                Some("!") => {
                    known = false;
                    Some(Gsm0808SpeechCodec {
                        fi: true,
                        codec_type: 5,
                        ..Gsm0808SpeechCodec::default()
                    })
                }
                Some(_) => {
                    let mut sc = Gsm0808SpeechCodec::default();
                    let value = record.hex("codec").unwrap();
                    assert!(gsm0808_dec_speech_codec(&mut sc, &value) > 0);
                    Some(sc)
                }
            };
            let (ss, sc, scl) = (address.as_ref(), codec.as_ref(), scl.as_deref());
            let cause = rr_cause.unwrap();
            let msg =
                gsm0808_create_ass_compl2(cause, channel, algorithm, speech, ss, sc, scl, status);
            assert_eq!(built(msg), expected);
            if status == 0xff {
                let msg = gsm0808_create_ass_compl(cause, channel, algorithm, speech, ss, sc, scl);
                assert_eq!(built(msg), expected);
                if ss.is_none() && sc.is_none() && scl.is_none() {
                    let msg =
                        gsm0808_create_assignment_completed(cause, channel, algorithm, speech);
                    assert_eq!(built(msg), expected);
                }
            }
            AssignmentComplete {
                rr_cause,
                channel: Some(ChosenChannel(channel)),
                algorithm: ChosenEncryptionAlgorithm::from_code(algorithm),
                speech_version: PermittedSpeech::from_code(speech),
                address: address.map(AoipTransportAddress),
                codec: known
                    .then(|| record.hex("codec"))
                    .flatten()
                    .map(|value| SpeechCodec::decode(&value).unwrap()),
                codecs,
                lcls_status: LclsBssStatus::from_code(status),
            }
            .encode()
        };
        if known {
            assert_eq!(ours.ok().as_deref(), octets(&expected));
        }
    });
    assert_eq!(corrected, 5);
}

/// A Cell Identifier List argument in C's struct.
pub fn c_cells(value: &[u8]) -> Gsm0808CellIdList2 {
    let mut list = Gsm0808CellIdList2::default();
    gsm0808_dec_cell_id_list2(&mut list, value);
    list.id_discr = value[0].into();
    list
}

#[test]
fn paging_matches_c_unless_it_is_too_long() {
    let mut corrected = 0;
    let mut unchecked = 0;
    let mut empty = 0;
    replay(&["paging"], |record| {
        let expected = fitting(record, &mut corrected);
        let imsi = record.get("imsi").unwrap();
        let tmsi = record.number("tmsi");
        let cells = record.hex("cells").unwrap();
        let needed = record.hex("needed").map(|needed| needed[0]);
        let msg = gsm0808_create_paging2(imsi.as_bytes(), tmsi, &c_cells(&cells), needed);
        assert_eq!(built(msg), expected);
        let Ok(imsi) = imsi.parse() else {
            // TD-019: C pages another subscriber.
            unchecked += 1;
            return;
        };
        if cells.len() == 1 && cells != [CellIdentifierKind::Bss.code()] {
            // A list without cells, which C sends.
            let error = CellIdentifierList::decode(&cells);
            assert_eq!(error, Err(CellIdentifierError::Truncated));
            empty += 1;
            return;
        }
        let cells = CellIdentifierList::decode(&cells).unwrap();
        let ours = Paging {
            imsi,
            tmsi,
            cells,
            channel_needed: needed.map(|needed| ChannelNeeded::from_code(needed & 3).unwrap()),
        }
        .encode();
        assert_eq!(ours.ok().as_deref(), octets(&expected));
    });
    assert_eq!((corrected, unchecked, empty), (7, 9, 5));
}

#[test]
fn common_id_matches_c_unless_the_imsi_is_too_long() {
    let mut corrected = 0;
    replay(&["common_id"], |record| {
        let imsi = record.get("imsi").unwrap();
        let mut expected = record.message.clone();
        if imsi.len() > 15 {
            // LB-081: C sends the first 15 digits, and documents NULL for an error.
            assert_eq!(expected.unwrap().octets[2..5], [0x2f, 0x08, 0x08]);
            expected = None;
            corrected += 1;
        }
        let [selected, last] = ["selected", "last_eutran"].map(|key| {
            let [mcc, mnc, three_digits] = numbers(record.get(key)?);
            Some(c_plmn(mcc, mnc, three_digits))
        });
        let msg = gsm0808_create_common_id(imsi.as_bytes(), selected.as_ref(), last.as_ref());
        assert_eq!(built(msg), expected);
        let ours = imsi.parse().ok().map(|imsi| {
            CommonId {
                imsi,
                selected_plmn: selected.as_ref().map(plmn),
                last_used_eutran_plmn: last.as_ref().map(plmn),
            }
            .encode()
            .unwrap()
        });
        assert_eq!(ours.as_deref(), octets(&expected));
    });
    assert_eq!(corrected, 3);
}

#[test]
fn dtap_matches_c_unless_it_is_too_long() {
    let mut corrected = 0;
    replay(&["dtap", "dtap_prepend"], |record| {
        let message = record.hex("message").unwrap();
        let link_id = record.number("link_id").unwrap();
        let mut expected = fitting(record, &mut corrected);
        if record.kind == "dtap" {
            assert_eq!(built(gsm0808_create_dtap(&message, link_id)), expected);
        } else {
            let mut msg = Msgb::with_headroom(1024, 128).unwrap();
            msg.put_slice(&message).unwrap();
            let result = gsm0808_prepend_dtap_header(&mut msg, link_id);
            if message.len() > 255 {
                assert!(result.is_err());
                assert_eq!(msg.data(), message);
                expected = None;
                corrected += 1;
            } else {
                result.unwrap();
                assert_eq!(built(Some(msg)), expected);
            }
        }
        let dtap = Dtap {
            dlci: Dlci(link_id),
            message,
        };
        assert_eq!(dtap.encode().ok().as_deref(), octets(&expected));
    });
    assert_eq!(corrected, 8);
}

/// LB-079. The deprecated builder isn't here, as `gsm0808_create_paging2` replaces it.
#[test]
fn the_deprecated_paging_builder_of_c_sends_other_location_areas() {
    replay(&["paging_old"], |record| {
        let lacs = record.hex("lacs").unwrap();
        let imsi = b"001010123456789";
        let list = c_cells(&[&[5], lacs.as_slice()].concat());
        let expected = built(gsm0808_create_paging2(imsi, None, &list, None));
        // C copies only the first to where its encoder looks for them.
        assert_eq!(record.message == expected, lacs.len() <= 2);
        let c = &record.message.as_ref().unwrap().octets;
        assert_eq!(c.len(), expected.unwrap().octets.len());
    });
}

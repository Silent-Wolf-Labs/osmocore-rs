//! BSSMAP-LE against C. Where C is wrong, the expected values follow the element formats of 3GPP
//! TS 49.031 clause 10, which this file has on its own, and each test counts the records that
//! differ.

use crate::bssmap_le_fixture::{self, Fields, Record};
use osmocore_rs::base::msgb::Msgb;
use osmocore_rs::compat::bsslap::{BsslapPdu, osmo_bsslap_dec, osmo_bsslap_enc};
use osmocore_rs::compat::bssmap_le::*;
use osmocore_rs::compat::gad::{GAD_RAW_SIZE, GadRaw, osmo_gad_raw_read};
use osmocore_rs::compat::gsm48::{OsmoMobileIdentity, osmo_mobile_identity_decode};
use osmocore_rs::compat::gsm0808::{Gsm0808CellId, gsm0808_dec_cell_id, gsm0808_enc_cell_id};
use osmocore_rs::compat::gsm23003::{OsmoLocationAreaId, OsmoPlmnId};
use osmocore_rs::gsm::bsslap;
use osmocore_rs::gsm::bssmap_le::*;
use osmocore_rs::gsm::gsm0808::{Cause, LcsCause, LocationType, QualityOfService};
use std::collections::BTreeMap;
use std::str::FromStr;

const FIXTURE: &str = include_str!("../compatibility/vectors/bssmap_le/bssmap_le_vectors.ndjson");

const RESET: u8 = 0x30;
const RESET_ACK: u8 = 0x31;
const REQUEST: u8 = 0x2b;
const RESPONSE: u8 = 0x2d;
const ABORT: u8 = 0x2e;
const INFORMATION: u8 = 0x2a;

const IMSI: u8 = 0x00;
const CAUSE: u8 = 0x04;
const CELL: u8 = 0x05;
const QOS: u8 = 0x3e;
const PRIORITY: u8 = 0x43;
const LOCATION_TYPE: u8 = 0x44;
const ESTIMATE: u8 = 0x45;
const LCS_CAUSE: u8 = 0x47;
const CLIENT: u8 = 0x48;
const APDU: u8 = 0x49;
const IMEI: u8 = 0x80;

fn replay(mut check: impl FnMut(&Record)) {
    bssmap_le_fixture::validate(FIXTURE)
        .iter()
        .for_each(&mut check);
}

fn number<T: FromStr>(text: &str) -> T {
    text.parse().unwrap_or_else(|_| panic!("bad number {text}"))
}

fn hex(text: &str) -> Vec<u8> {
    let digits = text.as_bytes().chunks(2);
    digits
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

// ---- C's structs from a record ----

fn cell(parts: &[String]) -> Gsm0808CellId {
    let discr = number(&parts[0]);
    let lai = OsmoLocationAreaId {
        plmn: OsmoPlmnId {
            mcc: number(&parts[1]),
            mnc: number(&parts[2]),
            mnc_3_digits: parts[3] == "1",
        },
        lac: number(&parts[4]),
    };
    let mut cell = Gsm0808CellId {
        id_discr: discr,
        ..Gsm0808CellId::default()
    };
    let ci = number(&parts[5]);
    match discr {
        0 => (cell.id.lai, cell.id.ci) = (lai, ci),
        1 => (cell.id.lai.lac, cell.id.ci) = (lai.lac, ci),
        2 => cell.id.ci = ci,
        4 => cell.id.lai = lai,
        5 => cell.id.lai.lac = lai.lac,
        11 => (cell.id.lai, cell.id.sac) = (lai, number(&parts[6])),
        128 => (cell.id.lai, cell.id.ci) = (lai, ci),
        _ => {}
    }
    cell
}

fn apdu(parts: &[String]) -> BsslapPdu {
    BsslapPdu {
        msg_type: number(&parts[0]),
        cell_id: number(&parts[1]),
        ta: number(&parts[2]),
        chan_desc: hex(&parts[3]).try_into().unwrap(),
        cause: number(&parts[4]),
    }
}

fn identity(parts: Option<&[String]>) -> OsmoMobileIdentity {
    match parts {
        None => OsmoMobileIdentity::default(),
        Some([kind, tmsi]) if kind == "4" => OsmoMobileIdentity::with_tmsi(number(tmsi)),
        Some([kind, digits]) => OsmoMobileIdentity::with_digits(number(kind), digits.as_bytes()),
        Some(parts) => panic!("{parts:?}"),
    }
}

fn lcs_cause(parts: Option<&[String]>) -> LcsCauseIe {
    parts.map_or_else(LcsCauseIe::default, |parts| LcsCauseIe {
        present: parts[0] == "1",
        cause_val: number(&parts[1]),
        diag_val: (parts[2] != "-").then(|| number(&parts[2])),
    })
}

fn raw_area(octets: &[u8]) -> GadRaw {
    let mut raw = [0; GAD_RAW_SIZE];
    raw[..octets.len()].copy_from_slice(octets);
    raw
}

fn pdu(fields: &Fields) -> BssmapLePdu {
    let mut pdu = BssmapLePdu {
        msg_type: fields.message_type,
        ..BssmapLePdu::default()
    };
    match fields.message_type {
        RESET => {
            // A negative one is C's status code.
            let cause: i32 = number(&fields.get("cause").unwrap()[0]);
            pdu.reset = cause as u16;
        }
        REQUEST => {
            let location = fields.get("location").unwrap();
            let octet = |key| fields.get(key).map(|parts| number(&parts[0]));
            pdu.perform_loc_req = BssmapLePerformLocReq {
                location_type: BssmapLeLocationType {
                    location_information: number(&location[0]),
                    positioning_method: number(&location[1]),
                },
                cell_id: cell(fields.get("cell").unwrap()),
                lcs_client_type: octet("client"),
                imsi: identity(fields.get("imsi")),
                imei: identity(fields.get("imei")),
                apdu: fields.get("apdu").map(apdu),
                lcs_priority: octet("priority"),
                lcs_qos: fields
                    .get("qos")
                    .map(|parts| hex(&parts[0]).try_into().unwrap()),
            };
        }
        RESPONSE => {
            pdu.perform_loc_resp = BssmapLePerformLocResp {
                location_estimate: fields
                    .get("estimate")
                    .map(|parts| raw_area(&hex(&parts[0]))),
                lcs_cause: lcs_cause(fields.get("lcs")),
            };
        }
        ABORT => pdu.perform_loc_abort = lcs_cause(fields.get("lcs")),
        INFORMATION => pdu.conn_oriented_info = apdu(fields.get("apdu").unwrap()),
        _ => {}
    }
    pdu
}

// ---- The preferred API's messages ----

fn is_apdu(ours: Option<&bsslap::Message>, c: Option<&BsslapPdu>) {
    let c = c.map(|c| {
        let mut msg = Msgb::new(16).unwrap();
        osmo_bsslap_enc(&mut msg, c).unwrap();
        bsslap::Message::decode(msg.data()).unwrap()
    });
    assert_eq!(ours, c.as_ref());
}

fn is_cause(ours: LcsCause, c: &LcsCauseIe) {
    // Only a position method failure has a diagnostic.
    let diagnostic = c.diag_val.filter(|_| c.cause_val == 5);
    assert_eq!((ours.octet(), ours.diagnostic()), (c.cause_val, diagnostic));
}

/// Checks that the message is the one in C's struct.
fn is_message(message: &Message, c: &BssmapLePdu) {
    assert_eq!(message.message_type().code(), c.msg_type);
    match message {
        Message::Reset(cause) => {
            let national = cause.national_octet().map(u16::from);
            // C's decoder has only the second octet, and its callers encode both.
            assert_eq!(
                national.or(cause.octet().map(u16::from)),
                Some(c.reset & 0xff)
            );
        }
        Message::ResetAcknowledge => {}
        Message::PerformLocationRequest(request) => {
            let c = &c.perform_loc_req;
            let location = [
                c.location_type.location_information,
                c.location_type.positioning_method,
            ];
            assert_eq!(LocationType::decode(&location), Ok(request.location_type));
            let mut msg = Msgb::new(64).unwrap();
            gsm0808_enc_cell_id(&mut msg, &c.cell_id).unwrap();
            assert_eq!(request.cell.encode(), msg.data()[2..]);
            let client = request.client_type.map(|client| client.octet());
            assert_eq!(client, c.lcs_client_type);
            assert_eq!(request.priority, c.lcs_priority.map(LcsPriority::from_code));
            let quality = c.lcs_qos.map(|q| QualityOfService::decode(&q).unwrap());
            assert_eq!(request.quality_of_service, quality);
            is_apdu(request.apdu.as_ref(), c.apdu.as_ref());
            let imsi = request.imsi.as_ref().map_or("", |imsi| imsi.as_str());
            assert_eq!(imsi.as_bytes(), c.imsi.digits());
            let imei = request.imei.as_ref().map_or("", |imei| imei.as_str());
            assert_eq!(imei.as_bytes(), c.imei.digits());
        }
        Message::PerformLocationResponse(Err(cause)) => {
            is_cause(*cause, &c.perform_loc_resp.lcs_cause);
        }
        Message::PerformLocationResponse(Ok(area)) => {
            assert!(!c.perform_loc_resp.lcs_cause.present);
            // C's struct has room for the longest area.
            let estimate = &c.perform_loc_resp.location_estimate;
            assert_eq!(area.is_some(), estimate.is_some());
            if let (Some(area), Some(estimate)) = (area, estimate) {
                assert!(estimate.starts_with(area.as_bytes()));
            }
        }
        Message::PerformLocationAbort(cause) => is_cause(*cause, &c.perform_loc_abort),
        Message::ConnectionOrientedInformation(apdu) => {
            is_apdu(Some(apdu), Some(&c.conn_oriented_info));
        }
    }
}

// ---- Tests ----

#[test]
fn fixture_is_well_formed() {
    bssmap_le_fixture::check_corruptions(FIXTURE);
}

#[test]
fn names_and_message_types_match_c() {
    let (mut names, mut types) = (0, 0);
    replay(|record| match record {
        Record::Name { message_type, text } => {
            names += 1;
            assert_eq!(osmo_bssmap_le_msgt_name(*message_type), *text);
            let name = MessageType::from_code(*message_type).map(MessageType::name);
            assert_eq!(name.is_none(), text.starts_with("unknown"));
            // TD-028: the preferred names are those of TS 49.031 table 10.1.
            match message_type {
                0x2a => assert_eq!(name, Some("CONNECTION ORIENTED INFORMATION")),
                0x2f => assert_eq!(name, Some("PERFORM LOCATION INFORMATION")),
                _ => assert!(name.is_none_or(|name| name == text)),
            }
        }
        Record::MessageType { octets, rc } => {
            types += 1;
            assert_eq!(osmo_bssmap_le_msgt(octets), *rc);
        }
        _ => {}
    });
    assert_eq!((names, types), (256, 518));
}

#[test]
fn messages_encode_as_in_c() {
    let (mut refused, mut normalized, mut incomplete, mut both) = (0, 0, 0, 0);
    let mut high_accuracy = 0;
    replay(|record| {
        let Record::Encode {
            discriminator,
            fields,
            text,
            out,
        } = record
        else {
            return;
        };
        let c = BssapLePdu {
            discr: *discriminator,
            bssmap_le: pdu(fields),
        };
        assert_eq!(osmo_bssap_le_pdu_to_str(&c), *text);
        let mut out = out.clone();
        if let Some(octets) = &mut out
            && octets.starts_with(&[0, 19, RESPONSE, ESTIMATE, 16])
            && octets[5] >> 4 == 11
        {
            // LB-094: C writes three octets too many.
            high_accuracy += 1;
            octets.truncate(octets.len() - 3);
            (octets[1], octets[4]) = (16, 13);
        }
        let msg = osmo_bssap_le_enc(&c);
        assert_eq!(msg.as_ref().map(Msgb::data), out.as_deref(), "{fields:?}");
        let (Some(msg), Some(out)) = (msg, out) else {
            refused += 1;
            return;
        };
        assert_eq!(msg.l2(), Some(msg.data_offset()));
        assert_eq!(msg.data_offset(), 510);

        let message = match Message::decode(&out) {
            Ok(message) => message,
            Err(error) => {
                // C sends reserved location types, and causes that say a second octet follows.
                let expected = match fields.message_type {
                    REQUEST => {
                        c.bssmap_le
                            .perform_loc_req
                            .location_type
                            .location_information
                            > 0
                    }
                    RESET => c.bssmap_le.reset & 0x80 != 0,
                    _ => false,
                };
                assert!(expected, "{error} {fields:?}");
                return;
            }
        };
        let mut sent = c.bssmap_le.clone();
        // C leaves out an identity of another type.
        for (mi, kind) in [
            (&mut sent.perform_loc_req.imsi, 1),
            (&mut sent.perform_loc_req.imei, 2),
        ] {
            if mi.mi_type != kind {
                *mi = OsmoMobileIdentity::default();
            }
        }
        is_message(&message, &sent);
        // The description has the preferred names.
        let ours = message.to_string();
        assert_eq!(ours, text.replace("INFORMATON", "INFORMATION"));

        let ours = match message.encode() {
            Ok(ours) => ours,
            Err(RequestError::MissingClientType) => {
                assert_eq!(sent.perform_loc_req.lcs_client_type, None);
                incomplete += 1;
                return;
            }
            Err(error) => panic!("{error}"),
        };
        if ours != out {
            // Spare bits, priorities other than 0 and 1, and a cause with an estimate.
            let response = &sent.perform_loc_resp;
            if response.location_estimate.is_some() && response.lcs_cause.present {
                both += 1;
            } else {
                assert!([REQUEST, INFORMATION].contains(&fields.message_type));
                normalized += 1;
            }
            is_message(&Message::decode(&ours).unwrap(), &sent);
        }
    });
    assert_eq!(high_accuracy, 16);
    assert_eq!((refused, normalized, incomplete, both), (1141, 1015, 65, 1));
}

/// The octets of an element without its identifier, from its figure in TS 49.031 clause 10:
/// those before the value, and those of the value.
fn format(iei: u8, rest: &[u8]) -> Option<(usize, usize)> {
    let octet = |i: usize| rest.get(i).copied().map(usize::from);
    Some(match iei {
        0x84 | 0x86 | 0x87 | 0x89 | 0x8c | 0x8e | 0x8f => (0, 1),
        0x88 | 0x8d => (0, 2),
        0x8b => (0, 18),
        APDU => (2, octet(0)? << 8 | octet(1)?),
        0x00 | 0x04 | 0x05 | 0x13 | 0x21 | 0x3e | 0x41 | 0x43..=0x48 | 0x4a..=0x52 | 0x55 => {
            (1, octet(0)?)
        }
        0x80 | 0x82 | 0x83 | 0x85 | 0x8a | 0x90 => (1, octet(0)?),
        _ => return None,
    })
}

/// An element's identifier and value.
type Element<'a> = (u8, &'a [u8]);

/// The elements of a message, or `None` if they can't be told apart, and the identifiers seen.
fn split(mut octets: &[u8]) -> (Option<Vec<Element<'_>>>, Vec<u8>) {
    let (mut elements, mut seen) = (Vec::new(), Vec::new());
    while let Some((&iei, rest)) = octets.split_first() {
        seen.push(iei);
        let value = format(iei, rest).and_then(|(skip, len)| {
            let value = rest.get(skip..skip + len)?;
            octets = &rest[skip + len..];
            Some(value)
        });
        let Some(value) = value else {
            return (None, seen);
        };
        elements.push((iei, value));
    }
    (Some(elements), seen)
}

/// The message type, element and cause of an error, or `None` for one in the header.
type Failure = Option<(i32, i32, u8)>;

/// The element that a message can have, whether it must, and what reads it.
type Rule = (u8, bool, fn(&mut BssmapLePdu, &[u8]) -> bool);

/// The values the specification gives the elements of a message, without additional octets.
/// The functions for cells, identities, areas and BSSLAP have their own tests against C.
fn rules(msg_type: u8) -> Option<&'static [Rule]> {
    fn cause(value: &[u8]) -> Option<LcsCauseIe> {
        Some(LcsCauseIe {
            present: true,
            cause_val: *value.first()?,
            diag_val: value.get(1).copied(),
        })
    }
    fn read_apdu(value: &[u8]) -> (BsslapPdu, bool) {
        let mut apdu = BsslapPdu::default();
        let ok = value.first().is_some_and(|octet| octet & 0x7f == 1)
            && osmo_bsslap_dec(&mut apdu, &value[1..]).is_ok();
        (apdu, ok)
    }
    fn read_identity(identity: &mut OsmoMobileIdentity, value: &[u8], kind: u8) -> bool {
        let mut value = value.to_vec();
        if let Some(first) = value.first_mut() {
            *first = *first & 0xf8 | kind;
        }
        osmo_mobile_identity_decode(identity, Some(&value), false) == 0
    }
    const RULES: &[(u8, &[Rule])] = &[
        (RESET_ACK, &[]),
        (
            RESET,
            &[(CAUSE, true, |pdu, value| {
                match *value {
                    [octet @ 0..0x80, ..] => pdu.reset = octet.into(),
                    [first, second, ..] if first & 0x0f == 0 => pdu.reset = second.into(),
                    _ => return false,
                }
                true
            })],
        ),
        (
            ABORT,
            &[(LCS_CAUSE, true, |pdu, value| {
                pdu.perform_loc_abort = cause(value).unwrap_or_default();
                pdu.perform_loc_abort.present
            })],
        ),
        (
            INFORMATION,
            &[(APDU, true, |pdu, value| {
                let (apdu, ok) = read_apdu(value);
                pdu.conn_oriented_info = apdu;
                ok
            })],
        ),
        (
            RESPONSE,
            &[
                (ESTIMATE, false, |pdu, value| {
                    // The longest start of the element that is an area.
                    let read = (1..=value.len()).rev().find_map(|len| {
                        let mut raw = [0; GAD_RAW_SIZE];
                        let read = osmo_gad_raw_read(&mut raw, &value[..len]);
                        read.is_ok().then_some(raw)
                    });
                    pdu.perform_loc_resp.location_estimate = read;
                    read.is_some()
                }),
                (LCS_CAUSE, false, |pdu, value| {
                    pdu.perform_loc_resp.lcs_cause = cause(value).unwrap_or_default();
                    pdu.perform_loc_resp.lcs_cause.present
                }),
            ],
        ),
        (
            REQUEST,
            &[
                (LOCATION_TYPE, true, |pdu, value| {
                    let (location_information, positioning_method) = match *value {
                        [0, ..] => (0, 0),
                        [kind @ (1 | 2), method @ 1..=5, ..] => (kind, method),
                        _ => return false,
                    };
                    pdu.perform_loc_req.location_type = BssmapLeLocationType {
                        location_information,
                        positioning_method,
                    };
                    true
                }),
                (CELL, true, |pdu, value| {
                    gsm0808_dec_cell_id(&mut pdu.perform_loc_req.cell_id, value) > 0
                }),
                (CLIENT, false, |pdu, value| {
                    // TD-027: C refuses the reserved ones.
                    let client = value.first().copied();
                    pdu.perform_loc_req.lcs_client_type =
                        client.filter(|c| matches!(c, 0 | 0x20..=0x24 | 0x30 | 0x40));
                    pdu.perform_loc_req.lcs_client_type.is_some()
                }),
                (PRIORITY, false, |pdu, value| {
                    pdu.perform_loc_req.lcs_priority = value.first().copied();
                    !value.is_empty()
                }),
                (QOS, false, |pdu, value| {
                    pdu.perform_loc_req.lcs_qos = value.first_chunk().copied();
                    value.len() >= 4
                }),
                (APDU, false, |pdu, value| {
                    let (apdu, ok) = read_apdu(value);
                    pdu.perform_loc_req.apdu = ok.then_some(apdu);
                    ok
                }),
                (IMSI, false, |pdu, value| {
                    read_identity(&mut pdu.perform_loc_req.imsi, value, 1)
                }),
                (IMEI, false, |pdu, value| {
                    read_identity(&mut pdu.perform_loc_req.imei, value, 2)
                }),
            ],
        ),
    ];
    let found = RULES.iter().find(|(code, _)| *code == msg_type);
    found.map(|(_, rules)| *rules)
}

/// What the specification makes of a message: its fields as far as they were read, and what is
/// wrong with it.
fn expected(octets: &[u8]) -> (BssmapLePdu, Result<(), Failure>) {
    let mut pdu = BssmapLePdu::default();
    let message = match octets {
        [0, length, rest @ ..] => rest.get(..usize::from(*length)),
        _ => None,
    };
    let Some(message) = message else {
        return (pdu, Err(None));
    };
    let Some((&msg_type, rest)) = message.split_first() else {
        return (pdu, Err(Some((-1, -1, 0))));
    };
    pdu.msg_type = msg_type;
    let (Some(elements), Some(rules)) = (split(rest).0, rules(msg_type)) else {
        return (pdu, Err(Some((msg_type.into(), -1, 0))));
    };
    for (iei, mandatory, read) in rules {
        let failure = |cause| Err(Some((msg_type.into(), (*iei).into(), cause)));
        match elements.iter().find(|(found, _)| found == iei) {
            Some((_, value)) if !read(&mut pdu, value) => return (pdu, failure(0)),
            None if *mandatory => return (pdu, failure(3)),
            _ => {}
        }
    }
    (pdu, Ok(()))
}

/// The error of C's records, whose text has the names of the message and the element.
fn failure(octets: &[u8], log: &str) -> Failure {
    const ELEMENTS: [(u8, &str); 11] = [
        (CAUSE, "CAUSE"),
        (LOCATION_TYPE, "LOCATION_TYPE"),
        (CELL, "CELL_ID"),
        (CLIENT, "LCS_CLIENT_TYPE"),
        (PRIORITY, "LCS_PRIORITY"),
        (QOS, "LCS_QoS"),
        (APDU, "APDU"),
        (IMSI, "IMSI"),
        (IMEI, "IMEI"),
        (ESTIMATE, "GEO_LOCATION"),
        (LCS_CAUSE, "LCS_CAUSE"),
    ];
    let log = log.strip_prefix("Error decoding BSSAP-LE: ").unwrap();
    let log = log.strip_prefix("Error decoding BSSMAP-LE")?;
    if log == ": zero length" {
        return Some((-1, -1, 0));
    }
    let msg_type = octets[2];
    let name = format!(" {}: ", osmo_bssmap_le_msgt_name(msg_type));
    let log = log.strip_prefix(&name).unwrap();
    let element = ELEMENTS
        .iter()
        .find(|(_, name)| log.starts_with(&format!("{name} IE: ")));
    let cause = if log.ends_with("missing mandatory IE") {
        3
    } else {
        0
    };
    let iei = element.map_or(-1, |(iei, _)| (*iei).into());
    Some((msg_type.into(), iei, cause))
}

/// The C bug because of which a record differs from the specification.
fn bug(octets: &[u8], fields: &Fields) -> &'static str {
    let (elements, seen) = split(&octets[3..]);
    let no_length = |iei: &u8| matches!(iei, 0x84 | 0x86..=0x89 | 0x8b..=0x8f);
    if seen.iter().any(no_length) {
        return "LB-106";
    }
    if octets[2] == RESET {
        // C's status code, taken for a cause, unless C reads the cause itself wrong.
        let cause: i32 = number(&fields.get("cause").unwrap()[0]);
        let one_octet = matches!(octets[5..], [0..0x80, ..]);
        return if cause < 0 && !one_octet {
            "LB-103"
        } else {
            "LB-058"
        };
    }
    let elements = elements.unwrap();
    let value = |iei| elements.iter().find(|(found, _)| *found == iei);
    if value(APDU).is_some_and(|(_, value)| value[0] & 0x80 != 0) {
        return "LB-107";
    }
    for (iei, kind) in [(IMSI, 1), (IMEI, 2)] {
        if value(iei).is_some_and(|(_, value)| value[0] & 7 != kind) {
            return "LB-105";
        }
    }
    if let Some((_, value)) = value(ESTIMATE)
        && value[0] >> 4 == 11
    {
        return "LB-094";
    }
    match value(LOCATION_TYPE) {
        Some((_, [1 | 2, 4 | 5])) => return "LB-098",
        // Not a Location Type at all.
        Some((_, value)) if !matches!(value, [0, ..] | [1 | 2, 1..=5, ..]) => return "LB-096",
        _ => {}
    }
    "LB-097"
}

#[test]
fn messages_decode_as_in_c_except_for_its_bugs() {
    let mut bugs = BTreeMap::new();
    let mut preferred = BTreeMap::new();
    replay(|record| {
        let Record::Decode {
            octets,
            rc,
            fields,
            log,
        } = record
        else {
            return;
        };
        let c = log.as_ref().map_or(Ok(()), |log| Err(failure(octets, log)));
        let (expected_pdu, expected) = expected(octets);
        if (pdu(fields), c) != (expected_pdu.clone(), expected) {
            *bugs.entry(bug(octets, fields)).or_insert(0) += 1;
        }

        // It clears what was there, and has nothing to do with what is before the L2 header.
        let mut read = BssapLePdu {
            discr: 0x55,
            bssmap_le: BssmapLePdu {
                reset: 0x5555,
                ..BssmapLePdu::default()
            },
        };
        let mut msg = Msgb::new(1024).unwrap();
        msg.put_slice(&[0x5a; 3]).unwrap();
        msg.put_slice(octets).unwrap();
        msg.set_layer_offset(2, Some(msg.data_offset() + 3))
            .unwrap();
        let result = osmo_bssap_le_dec(&mut read, &msg);
        assert_eq!(read.discr, 0);
        assert_eq!(read.bssmap_le, expected_pdu, "{octets:02x?}");
        assert!(expected.is_ok() || result.as_ref().is_err_and(|error| error.rc == -22));
        assert!([0, -22].contains(rc));
        let result = result.map_err(|error| {
            let error = error.bssmap_le_err?;
            assert_eq!(error.rc, -22);
            // The error of the area or the BSSLAP message is there, too.
            let apdu = i32::from(APDU);
            assert!(error.bsslap_err.is_none() || error.iei == apdu);
            assert_eq!(error.gad_err.is_some(), error.iei == i32::from(ESTIMATE));
            Some((error.msg_type, error.iei, error.cause))
        });
        assert_eq!(result, expected, "{octets:02x?}");

        match (Message::decode(octets), expected) {
            (Ok(message), Ok(())) => is_message(&message, &expected_pdu),
            (Err(ours), Err(theirs)) => {
                let ours_at = match ours {
                    BssmapLeError::Truncated | BssmapLeError::Discriminator(_) => None,
                    BssmapLeError::Empty => Some((-1, -1)),
                    BssmapLeError::UnsupportedMessage(code) => Some((code.into(), -1)),
                    BssmapLeError::Elements(message, _) => Some((message.code().into(), -1)),
                    BssmapLeError::Missing(message, element)
                    | BssmapLeError::Element(message, element, _) => {
                        Some((message.code().into(), element.code().into()))
                    }
                    other => panic!("{octets:02x?}: {other}"),
                };
                let cause = ours.lcs_cause().code();
                assert_eq!(ours_at.map(|(message, iei)| (message, iei, cause)), theirs);
            }
            (Ok(message), Err(failure)) => {
                let kind = match (message, failure) {
                    (Message::PerformLocationRequest(request), Some((_, iei, _))) => {
                        // TD-027: the preferred API keeps a reserved client type.
                        assert_eq!(iei, i32::from(CLIENT));
                        assert_eq!(request.client_type.unwrap().code(), None);
                        "reserved client"
                    }
                    (Message::PerformLocationResponse(Ok(Some(area))), _) => {
                        // C doesn't know the scalable shapes.
                        assert!(area.shape().code() > 12);
                        "shape"
                    }
                    (message, _) => panic!("{octets:02x?} {message:?}"),
                };
                *preferred.entry(kind).or_insert(0) += 1;
            }
            (Err(ours), Ok(())) => panic!("{octets:02x?}: {ours}"),
        }
    });
    let expected_bugs = [
        ("LB-058", 384),
        ("LB-094", 8),
        ("LB-096", 759),
        ("LB-097", 620),
        ("LB-098", 2),
        ("LB-103", 241),
        ("LB-105", 95),
        ("LB-106", 2557),
        ("LB-107", 1),
    ];
    assert_eq!(bugs, BTreeMap::from(expected_bugs));
    assert_eq!(
        preferred,
        BTreeMap::from([("reserved client", 248), ("shape", 11)])
    );
}

#[test]
fn national_causes_of_a_reset_keep_their_class() {
    replay(|record| {
        let Record::Encode { fields, out, .. } = record else {
            return;
        };
        if fields.message_type != RESET {
            return;
        }
        let out = out.as_ref().unwrap();
        if let Ok(Message::Reset(cause)) = Message::decode(out) {
            assert_eq!(Cause::decode(&out[5..]), Ok(cause));
            assert_eq!(Message::Reset(cause).encode().as_deref(), Ok(&out[..]));
        }
    });
}

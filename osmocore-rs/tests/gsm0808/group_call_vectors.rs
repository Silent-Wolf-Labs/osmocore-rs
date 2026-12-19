//! The elements and messages of voice group and broadcast calls, against C. Where C is wrong,
//! the expected octets have the elements of 3GPP TS 48.008 in place of C's, and each test
//! counts the records that differ.

use crate::handover_vectors::{
    cause, cell, codec, elements, fitting, known_codecs, octet, with_elements,
};
use crate::message_fixture::{GROUP_CALL, Message, Record};
use crate::message_vectors::{address, built, c_cells, codecs, octets, replay_from};
use osmocore_rs::base::msgb::Msgb;
use osmocore_rs::compat::gsm48::OsmoMobileIdentity;
use osmocore_rs::compat::gsm0808::*;
use osmocore_rs::gsm::auth::Vstk;
use osmocore_rs::gsm::gsm48::MobileIdentity;
use osmocore_rs::gsm::gsm48_ie::BcdNumber;
use osmocore_rs::gsm::gsm0808::*;
use osmocore_rs::gsm::tlv::TlvError;
use std::collections::HashMap;

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0808/group_call_vectors.ndjson");

fn replay(kind: &str, check: impl FnMut(&Record)) {
    replay_from(&GROUP_CALL, FIXTURE, &[kind], check);
}

#[test]
fn fixture_is_well_formed() {
    GROUP_CALL.check_corruptions(FIXTURE);
}

// ---- Elements ----

/// The members of a C struct in the order of the fixture.
fn members<const N: usize>(record: &Record) -> Option<[u8; N]> {
    let members: Vec<_> = record
        .get("fields")?
        .split('.')
        .map(|n| n.parse().unwrap())
        .collect();
    Some(members.try_into().unwrap())
}

/// What an encoder returned and appended, as the fixture has them.
fn encoded(encode: impl FnOnce(&mut Msgb) -> Result<u8, TlvError>) -> (i32, Vec<u8>) {
    let mut msg = Msgb::new(64).unwrap();
    let rc = encode(&mut msg).unwrap();
    (rc.into(), msg.data().to_vec())
}

fn recorded(record: &Record) -> (i32, Vec<u8>) {
    let message = record.message.as_ref().unwrap();
    (record.number("rc").unwrap(), message.octets.clone())
}

/// Replays the decoder of a packed struct of `size` octets. LB-091: C refuses additional
/// octets, and the expected members are then those C reads from the element without them.
fn replay_packed<const N: usize>(
    kind: &str,
    size: usize,
    mut check: impl FnMut(&[u8], Option<[u8; N]>),
) -> usize {
    let mut known = HashMap::new();
    let mut corrected = 0;
    replay(kind, |record| {
        let value = record.hex("in").unwrap();
        let rc: i32 = record.number("rc").unwrap();
        let mut expected = members::<N>(record);
        if rc >= 0 {
            assert_eq!(rc, value.len() as i32);
            known.insert(value.clone(), expected);
        } else if value.len() > size {
            expected = known[&value[..size]];
            corrected += 1;
        } else {
            assert!(value.len() < size);
        }
        check(&value, expected);
    });
    corrected
}

fn c_callref(m: [u8; 9]) -> Gsm0808GroupCallref {
    Gsm0808GroupCallref {
        call_ref_hi: [m[0], m[1], m[2]],
        call_priority: m[3],
        af: m[4],
        sf: m[5],
        call_ref_lo: m[6],
        ciphering_info: m[7],
        spare: m[8],
    }
}

fn our_callref(m: [u8; 9]) -> GroupCallReference {
    let high = u32::from_be_bytes([0, m[0], m[1], m[2]]);
    GroupCallReference {
        reference: high * 8 + u32::from(m[6]),
        service: if m[5] == 1 {
            GroupCallService::Group
        } else {
            GroupCallService::Broadcast
        },
        acknowledgement: m[4] == 1,
        priority: CallPriority::from_code(m[3]).unwrap(),
        cipher_key: m[7],
    }
}

#[test]
fn group_call_references_match_c() {
    replay("callref_encode", |record| {
        let m = members(record).unwrap();
        let c = recorded(record);
        assert_eq!(
            encoded(|msg| gsm0808_enc_group_callref(msg, &c_callref(m))),
            c
        );
        let mut value = c.1[2..].to_vec();
        value[4] &= 0xf0;
        assert_eq!(our_callref(m).encode().unwrap(), *value);
    });
    let corrected = replay_packed("callref_decode", 5, |value, expected| {
        let mut gc = Gsm0808GroupCallref::default();
        let rc = gsm0808_dec_group_callref(&mut gc, value);
        assert_eq!(rc, expected.map_or(-22, |_| value.len() as i32));
        assert_eq!(gc, expected.map(c_callref).unwrap_or_default());
        assert_eq!(
            GroupCallReference::decode(value).ok(),
            expected.map(our_callref)
        );
    });
    // 6 to 8 octets, in both sweeps.
    assert_eq!(corrected, 6);
}

fn c_priority(m: [u8; 5]) -> Gsm0808Priority {
    Gsm0808Priority {
        pvi: m[0],
        qa: m[1],
        priority_level: m[2],
        pci: m[3],
        spare: m[4],
    }
}

fn our_priority(m: [u8; 5]) -> RequestPriority {
    RequestPriority {
        preemptible: m[0] == 1,
        queuing: m[1] == 1,
        level: m[2],
        preempts: m[3] == 1,
    }
}

#[test]
fn priorities_match_c() {
    replay("priority_encode", |record| {
        let m = members(record).unwrap();
        let c = recorded(record);
        assert_eq!(encoded(|msg| gsm0808_enc_priority(msg, &c_priority(m))), c);
        let ours = our_priority(m).encode();
        if m[2] == 0 {
            assert_eq!(ours, Err(GroupCallError::PriorityLevel(0)));
        } else {
            assert_eq!(ours, Ok(c.1[2] & 0x7f));
        }
    });
    let corrected = replay_packed("priority_decode", 1, |value, expected| {
        let mut pri = Gsm0808Priority::default();
        let rc = gsm0808_dec_priority(&mut pri, value);
        assert_eq!(rc, expected.map_or(-22, |_| value.len() as i32));
        assert_eq!(pri, expected.map(c_priority).unwrap_or_default());
        assert_eq!(
            RequestPriority::decode(value).ok(),
            expected.map(our_priority)
        );
    });
    // 2 to 4 octets.
    assert_eq!(corrected, 3);
}

fn c_flags(m: [u8; 6]) -> Gsm0808VgcsFeatureFlags {
    Gsm0808VgcsFeatureFlags {
        tp_ind: m[0],
        as_ind_circuit: m[1],
        as_ind_link: m[2],
        bss_res: m[3],
        tcp: m[4],
        spare: m[5],
    }
}

fn our_flags(m: [u8; 6]) -> VgcsFeatureFlags {
    VgcsFeatureFlags {
        talker_priority: m[0] == 1,
        circuit_sharing: m[1] == 1,
        link_sharing: m[2] == 1,
        reestablishment: m[3] == 1,
        talker_channel: m[4] == 1,
    }
}

#[test]
fn feature_flags_match_c() {
    replay("flags_encode", |record| {
        let m = members(record).unwrap();
        let c = recorded(record);
        assert_eq!(
            encoded(|msg| gsm0808_enc_vgcs_feature_flags(msg, &c_flags(m))),
            c
        );
        assert_eq!(our_flags(m).encode(), c.1[2] & 0x1f);
    });
    let corrected = replay_packed("flags_decode", 1, |value, expected| {
        let mut ff = Gsm0808VgcsFeatureFlags::default();
        let rc = gsm0808_dec_vgcs_feature_flags(&mut ff, value);
        assert_eq!(rc, expected.map_or(-22, |_| value.len() as i32));
        assert_eq!(ff, expected.map(c_flags).unwrap_or_default());
        assert_eq!(
            VgcsFeatureFlags::decode(value).ok(),
            expected.map(our_flags)
        );
    });
    assert_eq!(corrected, 3);
}

fn c_data_identity(m: [u8; 3]) -> Gsm0808DataIdentity {
    Gsm0808DataIdentity {
        ai: m[0],
        di: m[1],
        dp: m[2],
    }
}

fn our_data_identity(m: [u8; 3]) -> DataIdentity {
    // The masks of C's header: 1 for the application, 2 for dispatchers, 4 for the others.
    DataIdentity {
        confirmation: m[0] == 1,
        identifier: m[1],
        to_talkers_and_listeners: m[2] & 4 != 0,
        to_dispatchers: m[2] & 2 != 0,
        to_network_application: m[2] & 1 != 0,
    }
}

#[test]
fn data_identities_match_c() {
    replay("data_identity_encode", |record| {
        let m = members(record).unwrap();
        let c = recorded(record);
        assert_eq!(
            encoded(|msg| gsm0808_enc_data_identity(msg, &c_data_identity(m))),
            c
        );
        assert_eq!(our_data_identity(m).encode(), Ok(c.1[2]));
    });
    let corrected = replay_packed("data_identity_decode", 1, |value, expected| {
        let mut di = Gsm0808DataIdentity::default();
        let rc = gsm0808_dec_data_identity(&mut di, value);
        assert_eq!(rc, expected.map_or(-22, |_| value.len() as i32));
        assert_eq!(di, expected.map(c_data_identity).unwrap_or_default());
        assert_eq!(
            DataIdentity::decode(value).ok(),
            expected.map(our_data_identity)
        );
    });
    // C ignores additional octets of this element.
    assert_eq!(corrected, 0);
}

/// A talker identity for both APIs. The preferred one has none of 0 bits (TD-020).
fn talker(record: &Record) -> (Option<Gsm0808TalkerIdentity>, Option<TalkerIdentity>) {
    let Some(value) = record.hex("talker") else {
        return (None, None);
    };
    let bits = record.number("bits").unwrap();
    let mut c = Gsm0808TalkerIdentity {
        id_bits: bits,
        ..Gsm0808TalkerIdentity::default()
    };
    c.talker_id[..value.len()].copy_from_slice(&value);
    (Some(c), TalkerIdentity::new(&value, bits as usize).ok())
}

#[test]
fn talker_identities_match_c() {
    let mut empty = 0;
    replay("talker_encode", |record| {
        let c = recorded(record);
        let (ti, ours) = talker(record);
        assert_eq!(
            encoded(|msg| gsm0808_enc_talker_identity(msg, &ti.unwrap())),
            c
        );
        match ours {
            Some(ours) => assert_eq!(ours.encode(), c.1[2..]),
            None => {
                assert_eq!(c.1[2..], [0]);
                empty += 1;
            }
        }
    });
    assert_eq!(empty, 1);

    let mut longest = HashMap::new();
    let mut corrected = 0;
    replay("talker_decode", |record| {
        let value = record.hex("in").unwrap();
        let (mut expected, mut ours) = talker(record);
        let filler = value.first().copied();
        if value.len() == 18 {
            longest.insert(filler, (expected, ours.clone()));
        } else if value.len() > 18 {
            // LB-091, as for the packed structs.
            assert_eq!(record.number::<i32>("rc"), Some(-22));
            (expected, ours) = longest[&filler].clone();
            corrected += 1;
        }
        let mut ti = Gsm0808TalkerIdentity::default();
        let rc = gsm0808_dec_talker_identity(&mut ti, &value);
        assert_eq!(rc, expected.map_or(-22, |_| value.len() as i32));
        assert_eq!(ti, expected.unwrap_or_default());
        assert_eq!(TalkerIdentity::decode(&value).ok(), ours);
    });
    // 19 to 21 octets with two first octets each.
    assert_eq!((longest.len(), corrected), (2, 6));
}

#[test]
fn assignment_requirements_match_c() {
    replay("requirement_encode", |record| {
        let [code] = members(record).unwrap();
        assert_eq!(
            encoded(|msg| gsm0808_enc_assign_req(msg, code)),
            recorded(record)
        );
    });
    replay("requirement_decode", |record| {
        let value = record.hex("in").unwrap();
        let mut code = 0;
        let rc = gsm0808_dec_assign_req(&mut code, &value);
        assert_eq!(Some(rc), record.number("rc"));
        assert_eq!(code, members(record).map_or(0, |[code]| code));
    });
}

#[test]
fn msisdns_match_c_but_for_their_length() {
    let mut refused = 0;
    replay("msisdn_encode", |record| {
        let digits = record.get("msisdn").unwrap();
        let c = recorded(record);
        assert_eq!(encoded(|msg| gsm0808_enc_msisdn(msg, digits.as_bytes())), c);
        refused += usize::from(c.0 == 0);
    });
    assert_eq!(refused, 7);

    let mut numbers = HashMap::new();
    let mut corrected = 0;
    replay("msisdn_decode", |record| {
        let value = record.hex("in").unwrap();
        let before = usize::from(record.hex("before").unwrap()[0]);
        let mut expected = record.get("msisdn").map(str::to_owned);
        if before == value.len() {
            numbers.insert(value.clone(), expected.clone());
        } else {
            // LB-090: C reads as many octets as the one before the element says. The right
            // digits are those it reads with the element's own length there.
            let right = &numbers[&value];
            assert_ne!(*right, expected);
            expected.clone_from(right);
            corrected += 1;
        }
        let mut msisdn = [b'G'; MSISDN_MAXLEN + 1];
        let rc = gsm0808_dec_msisdn(&mut msisdn, &value);
        assert_eq!(Some(rc), record.number("rc"));
        let text = msisdn.split(|&octet| octet == 0).next().unwrap();
        match expected {
            Some(digits) => assert_eq!(text, digits.as_bytes()),
            None => assert_eq!(msisdn, [b'G'; MSISDN_MAXLEN + 1]),
        }
    });
    assert_eq!(corrected, 6);
}

// ---- Messages ----

fn c_reference(record: &Record) -> (Gsm0808GroupCallref, GroupCallReference) {
    let value = record.hex("callref").unwrap();
    let mut gc = Gsm0808GroupCallref::default();
    assert_eq!(gsm0808_dec_group_callref(&mut gc, &value), 5);
    (gc, GroupCallReference::decode(&value).unwrap())
}

fn priority(record: &Record) -> (Option<Gsm0808Priority>, Option<RequestPriority>) {
    let Some(value) = record.hex("priority") else {
        return (None, None);
    };
    let mut pri = Gsm0808Priority::default();
    assert_eq!(gsm0808_dec_priority(&mut pri, &value), 1);
    (Some(pri), Some(RequestPriority::decode(&value).unwrap()))
}

fn flags(record: &Record) -> (Option<Gsm0808VgcsFeatureFlags>, Option<VgcsFeatureFlags>) {
    let Some(value) = record.hex("flags") else {
        return (None, None);
    };
    let mut ff = Gsm0808VgcsFeatureFlags::default();
    assert_eq!(gsm0808_dec_vgcs_feature_flags(&mut ff, &value), 1);
    (Some(ff), Some(VgcsFeatureFlags::decode(&value).unwrap()))
}

fn circuit(record: &Record) -> Option<u16> {
    let value = record.hex("circuit")?;
    Some(u16::from_be_bytes(value.try_into().unwrap()))
}

/// A talker priority, or `Err` for a code the preferred API doesn't have (TD-020).
fn talker_priority(code: Option<u8>) -> Result<Option<TalkerPriority>, ()> {
    code.map(|code| TalkerPriority::from_code(code).ok_or(()))
        .transpose()
}

/// A list segment for both APIs. The preferred one has none without cells, or of the kinds
/// whose PLMN or LAI C lacks (LB-063).
fn segment(record: &Record, key: &str) -> Option<(Gsm0808CellIdListSegment, Option<SegmentCells>)> {
    let value = record.hex(key)?;
    let c = Gsm0808CellIdListSegment {
        seq_last: value[0] >> 4,
        seq_number: value[0] & 15,
        cil: c_cells(&value[1..]),
    };
    let ours = match value[1] {
        1 | 2 => None,
        _ => SegmentCells::decode(&value[1..]).ok(),
    };
    Some((c, ours))
}

/// Puts the segment of 3GPP TS 48.008 in place of C's (LB-062 and LB-064), which starts at
/// `at`. `None` is for the kinds C lacks a part of (LB-063), and for too many cells.
fn correct_segment(body: &mut Vec<u8>, at: usize, value: &[u8]) -> Option<usize> {
    let (sequence, cells) = value.split_at(1);
    let id = body[at];
    let c = [
        &[
            id,
            (cells.len() + 3) as u8,
            sequence[0],
            0x1a,
            cells.len() as u8,
        ],
        cells,
    ]
    .concat();
    assert_eq!(body[at..at + c.len()], c);
    if matches!(cells[0], 1 | 2) {
        return None;
    }
    let sequence = if id == 0x6d { sequence } else { &[] };
    let len = u8::try_from(sequence.len() + cells.len()).ok()?;
    let right = [&[id, len], sequence, cells].concat();
    let end = at + right.len();
    body.splice(at..at + c.len(), right);
    Some(end)
}

#[test]
fn setup_messages_match_c() {
    replay("setup", |record| {
        let (callref, reference) = c_reference(record);
        let (priority, our_priority) = priority(record);
        let (flags, our_flags) = flags(record);
        let msg = gsm0808_create_vgcs_vbs_setup(&Gsm0808VgcsVbsSetup {
            callref,
            priority,
            flags,
        });
        assert_eq!(built(msg), record.message);
        let ours = VgcsVbsSetup {
            reference,
            priority: our_priority,
            flags: our_flags,
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&record.message));
    });
    replay("setup_ack", |record| {
        let (flags, our_flags) = flags(record);
        let msg = gsm0808_create_vgcs_vbs_setup_ack(&Gsm0808VgcsVbsSetupAck { flags });
        assert_eq!(built(msg), record.message);
        let ours = VgcsVbsSetupAck { flags: our_flags };
        assert_eq!(ours.encode().ok().as_deref(), octets(&record.message));
    });
    replay("setup_refuse", |record| {
        let code = record.number("cause").unwrap();
        let msg = gsm0808_create_vgcs_vbs_setup_refuse(code);
        assert_eq!(built(msg), record.message);
        if let Some(cause) = cause(code) {
            let ours = VgcsVbsSetupRefuse { cause }.encode();
            assert_eq!(ours.ok().as_deref(), octets(&record.message));
        }
    });
}

#[test]
fn assignment_request_matches_c_but_for_its_segment() {
    let [mut too_long, mut corrected, mut no_segment, mut unchecked] = [0; 4];
    replay("assign_req", |record| {
        let channel = record.hex("channel_type").unwrap();
        let mut ct = Gsm0808ChannelType::default();
        assert!(gsm0808_dec_channel_type(&mut ct, &channel) > 0);
        let (c_cell, cell) = cell(record, "cell_id");
        let (callref, reference) = c_reference(record);
        let (priority, our_priority) = priority(record);
        let encryption = record.hex("encryption");
        let (vstk_rand, vstk) = (record.hex("vstk_rand"), record.hex("vstk"));
        let segment = segment(record, "segment");
        let dtx = octet(record, "dtx");
        let (scl, our_codecs) = codecs(record);

        let mut body = elements(record);
        if let (Some(octets), Some(value)) = (&mut body, record.hex("segment")) {
            let optional = |key: &str, size| record.get(key).map_or(0, |_| size);
            let at = 1
                + (2 + channel.len())
                + 2
                + (2 + record.hex("cell_id").unwrap().len())
                + 7
                + optional("priority", 3)
                + optional("circuit", 3)
                + optional("dtx", 2)
                + encryption.as_ref().map_or(0, |value| 2 + value.len())
                + optional("vstk_rand", 7)
                + optional("vstk", 18);
            corrected += 1;
            if correct_segment(octets, at, &value).is_none() {
                body = None;
                no_segment += 1;
            }
        }
        let expected = body.and_then(|body| with_elements(body, &mut too_long));

        let params = Gsm0808VgcsVbsAssignReq {
            channel_type: ct,
            ass_req: record.number("requirement").unwrap(),
            cell_identifier: c_cell,
            callref,
            priority,
            cic: circuit(record),
            downlink_dtx_flag: dtx,
            encryption_information: encryption.as_ref().map(|value| Gsm0808EncryptInfo {
                perm_algo: (1..=8)
                    .filter(|algo| value[0] >> (algo - 1) & 1 == 1)
                    .collect(),
                key: value[1..].to_vec(),
            }),
            vstk_rand: vstk_rand.clone().map(|value| value.try_into().unwrap()),
            vstk: vstk.clone().map(|value| value.try_into().unwrap()),
            cils: segment.as_ref().map(|(c, _)| c.clone()),
            aoip_transport_layer: address(record),
            call_id: record.number("call_id"),
            codec_list_msc_preferred: scl,
        };
        let msg = gsm0808_create_vgcs_vbs_assign_req(&params);
        assert_eq!(built(msg), expected);

        let requirement = AssignmentRequirement::from_code(params.ass_req);
        let spare = vstk_rand.as_ref().is_some_and(|value| value[4] & 15 != 0);
        let no_cells = segment.as_ref().is_some_and(|(_, ours)| ours.is_none());
        let Some(requirement) = requirement else {
            unchecked += 1;
            return;
        };
        if spare || no_cells || dtx > Some(1) || !known_codecs(record, &["codecs"]) {
            unchecked += 1;
            return;
        }
        let ours = VgcsVbsAssignmentRequest {
            priority: our_priority,
            circuit: params.cic.map(CircuitIdentityCode),
            forbid_downlink_dtx: dtx.map(|flag| flag == 1),
            encryption: encryption.map(|value| EncryptionInformation::decode(&value).unwrap()),
            vstk_rand: vstk_rand.map(|value| VstkRand::decode(&value).unwrap()),
            vstk: vstk.map(|value| Vstk::new(value.try_into().unwrap())),
            area: segment.map(|(c, cells)| CellIdentifierListSegment {
                last: c.seq_last,
                number: c.seq_number,
                cells: cells.unwrap(),
            }),
            address: params.aoip_transport_layer.map(AoipTransportAddress),
            call_identifier: params.call_id.map(CallIdentifier),
            codecs: our_codecs,
            ..VgcsVbsAssignmentRequest::new(
                ChannelType::decode(&channel).unwrap(),
                requirement,
                cell,
                reference,
            )
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&expected));
    });
    // 114 LACs.
    assert_eq!(too_long, 1);
    // With one or two options, or all: 11. 4 of each of 7 kinds, 2 of them without the PLMN or
    // LAI, and 7 long ones.
    assert_eq!((corrected, no_segment), (11 + 28 + 7, 8));
    // Those 2 kinds and 3 without cells; 2 requirements, a DTX flag, spare bits and a codec.
    assert_eq!(unchecked, 8 + 3 + 2 + 1 + 1 + 1);
}

#[test]
fn assignment_result_matches_c() {
    replay("assign_res", |record| {
        let channel = record.hex("channel_type").unwrap();
        let mut ct = Gsm0808ChannelType::default();
        assert!(gsm0808_dec_channel_type(&mut ct, &channel) > 0);
        let (c_cell, cell) = cell(record, "cell_id");
        let (sc, codec) = codec(record);
        let params = Gsm0808VgcsVbsAssignRes {
            channel_type: ct,
            cell_identifier: c_cell,
            chosen_channel: octet(record, "chosen_channel"),
            cic: circuit(record),
            circuit_pool: octet(record, "pool"),
            aoip_transport_layer: address(record),
            codec_msc_chosen: sc,
            call_id: record.number("call_id"),
        };
        let msg = gsm0808_create_vgcs_vbs_assign_res(&params);
        assert_eq!(built(msg), record.message);
        if !known_codecs(record, &["codec"]) {
            return;
        }
        let ours = VgcsVbsAssignmentResult {
            channel_type: ChannelType::decode(&channel).unwrap(),
            cell,
            channel: params.chosen_channel.map(ChosenChannel),
            circuit: params.cic.map(CircuitIdentityCode),
            circuit_pool: params.circuit_pool.map(CircuitPool),
            address: params.aoip_transport_layer.map(AoipTransportAddress),
            codec,
            call_identifier: params.call_id.map(CallIdentifier),
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&record.message));
    });
}

#[test]
fn assignment_failure_has_the_pools_that_are_present() {
    let [mut too_long, mut corrected] = [0; 2];
    replay("assign_fail", |record| {
        let code: u16 = record.number("cause").unwrap();
        let pool = octet(record, "pool");
        let pools = record.hex("pools").unwrap();
        let present = record.get("pools_present") == Some("1");
        let mut body = elements(record);
        if let Some(body) = &mut body {
            // LB-088: C has the list if there is a pool, whether or not the list is present.
            let list = [&[0x2e, pools.len() as u8], pools.as_slice()].concat();
            let cause_len = if code > 0xff { 4 } else { 3 };
            let at = 1 + cause_len + if pool.is_some() { 2 } else { 0 };
            if pool.is_some() && !present {
                assert_eq!(body[at..at + list.len()], list);
                body.drain(at..at + list.len());
                corrected += 1;
            } else if pool.is_none() && present {
                body.splice(at..at, list);
                corrected += 1;
            }
        }
        let expected = body.and_then(|body| with_elements(body, &mut too_long));
        let (scl, our_codecs) = codecs(record);
        let msg = gsm0808_create_vgcs_vbs_assign_fail(&Gsm0808VgcsVbsAssignFail {
            cause: code,
            circuit_pool: pool,
            cpl: present.then(|| pools.clone()),
            codec_list_bss_supported: scl,
        });
        assert_eq!(built(msg), expected);
        let Some(cause) = cause(code) else { return };
        if !known_codecs(record, &["codecs"]) {
            return;
        }
        let ours = VgcsVbsAssignmentFailure {
            cause,
            circuit_pool: pool.map(CircuitPool),
            preferred_pools: present.then(|| pools.into_iter().map(CircuitPool).collect()),
            codecs: our_codecs,
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&expected));
    });
    // 248 to 252 pools. 4 lengths, with and without codecs, for each of the 2 ways.
    assert_eq!((too_long, corrected), (5, 16));
}

/// The mobile identity of an UPLINK REQUEST for both APIs.
fn identity(record: &Record) -> (Option<OsmoMobileIdentity>, Option<MobileIdentity>) {
    let Some(text) = record.get("mi") else {
        return (None, None);
    };
    let (mi_type, digits) = text.split_once('.').unwrap();
    let c = OsmoMobileIdentity::with_digits(mi_type.parse().unwrap(), digits.as_bytes());
    match mi_type {
        "1" => (Some(c), digits.parse().ok().map(MobileIdentity::Imsi)),
        "2" => (Some(c), digits.parse().ok().map(MobileIdentity::Imei)),
        "3" => (Some(c), digits.parse().ok().map(MobileIdentity::Imeisv)),
        "4" => {
            let tmsi = digits.parse().unwrap();
            let c = OsmoMobileIdentity::with_tmsi(tmsi);
            (Some(c), Some(MobileIdentity::Tmsi(tmsi)))
        }
        _ => (Some(c), None),
    }
}

#[test]
fn uplink_request_has_a_mobile_identity_element() {
    let [mut too_long, mut corrected] = [0; 2];
    replay("uplink_request", |record| {
        let code = octet(record, "talker_priority");
        let message = record.hex("message");
        let mut body = elements(record);
        if let (Some(body), Some(_)) = (&mut body, record.get("mi")) {
            // LB-089: C has the identity without its identifier and length.
            let cell = record.hex("cell_id");
            let at = 1
                + code.map_or(0, |_| 2)
                + cell.map_or(0, |value| 2 + value.len())
                + message.as_ref().map_or(0, |value| 2 + value.len());
            let len = (body.len() - at) as u8;
            body.splice(at..at, [0x29, len]);
            corrected += 1;
        }
        let expected = body.and_then(|body| with_elements(body, &mut too_long));
        let cells = record.get("cell_id").map(|_| cell(record, "cell_id"));
        let (mi, identity) = identity(record);
        let msg = gsm0808_create_uplink_request(&Gsm0808UplinkRequest {
            talker_priority: code,
            cell_identifier: cells.as_ref().map(|(c, _)| *c),
            l3: message.clone(),
            mi,
        });
        assert_eq!(built(msg), expected);
        let Ok(priority) = talker_priority(code) else {
            return;
        };
        if mi.is_some() && identity.is_none() {
            assert_eq!(expected, None);
            return;
        }
        let ours = UplinkRequest {
            priority,
            cell: cells.map(|(_, cell)| cell),
            message,
            identity,
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&expected));
    });
    // 243 to 252 octets of layer 3 message with an identity. 8 combinations of options, 7 valid
    // identities and 17 lengths.
    assert_eq!((too_long, corrected), (10, 8 + 7 + 17));
}

#[test]
fn uplink_request_answers_match_c_unless_they_are_too_long() {
    replay("uplink_request_ack", |record| {
        let code = octet(record, "talker_priority");
        let emergency = record.get("emergency") == Some("1");
        let (ti, talker) = talker(record);
        let msg = gsm0808_create_uplink_request_ack(&Gsm0808UplinkRequestAck {
            talker_priority: code,
            emerg_set_ind_present: emergency,
            talker_identity: ti,
        });
        assert_eq!(built(msg), record.message);
        let Ok(priority) = talker_priority(code) else {
            return;
        };
        if ti.is_some() != talker.is_some() {
            return;
        }
        let ours = UplinkRequestAcknowledge {
            priority,
            emergency,
            talker,
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&record.message));
    });

    let mut too_long = 0;
    replay("uplink_request_cnf", |record| {
        let expected = fitting(record, &mut too_long);
        let (c_cell, cell) = cell(record, "cell_id");
        let (ti, talker) = talker(record);
        let message = record.hex("message").unwrap();
        let msg = gsm0808_create_uplink_request_cnf(&Gsm0808UplinkRequestCnf {
            cell_identifier: c_cell,
            talker_identity: ti,
            l3: message.clone(),
        });
        assert_eq!(built(msg), expected);
        if ti.is_some() != talker.is_some() {
            return;
        }
        let ours = UplinkRequestConfirmation {
            cell,
            talker,
            message,
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&expected));
    });
    // 248 to 252 octets of layer 3 message.
    assert_eq!(too_long, 5);

    let mut too_long = 0;
    replay("uplink_app_data", |record| {
        let expected = fitting(record, &mut too_long);
        let (c_cell, cell) = cell(record, "cell_id");
        let message = record.hex("message").unwrap();
        let transmitted = record.get("transmitted") == Some("1");
        let msg = gsm0808_create_uplink_app_data(&Gsm0808UplinkAppData {
            cell_identifier: c_cell,
            l3: message.clone(),
            bt_ind: transmitted,
        });
        assert_eq!(built(msg), expected);
        let ours = UplinkApplicationData {
            cell,
            message,
            transmitted,
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&expected));
    });
    // 245 to 252 octets.
    assert_eq!(too_long, 8);
}

#[test]
fn uplink_commands_match_c() {
    replay("uplink_release_ind", |record| {
        let code = record.number("cause").unwrap();
        let priority = octet(record, "talker_priority");
        let msg = gsm0808_create_uplink_release_ind(&Gsm0808UplinkReleaseInd {
            cause: code,
            talker_priority: priority,
        });
        assert_eq!(built(msg), record.message);
        if let (Some(cause), Ok(priority)) = (cause(code), talker_priority(priority)) {
            let ours = UplinkReleaseIndication { cause, priority }.encode();
            assert_eq!(ours.ok().as_deref(), octets(&record.message));
        }
    });
    let mut alone = 0;
    replay("uplink_reject_cmd", |record| {
        let code = record.number("cause").unwrap();
        let [current, rejected] = ["current", "rejected"].map(|key| octet(record, key));
        let (ti, talker) = talker(record);
        let msg = gsm0808_create_uplink_reject_cmd(&Gsm0808UplinkRejectCmd {
            cause: code,
            current_talker_priority: current,
            rejected_talker_priority: rejected,
            talker_identity: ti,
        });
        assert_eq!(built(msg), record.message);
        let Some(cause) = cause(code) else { return };
        if current.is_some() != rejected.is_some() {
            // TD-020: which one it is can't be told from the message.
            assert_eq!(record.message.as_ref().unwrap().octets[6], 0x6a);
            alone += 1;
            return;
        }
        let priorities = current
            .zip(rejected)
            .map(|(current, rejected)| RejectedTalker {
                current: TalkerPriority::from_code(current).unwrap(),
                rejected: TalkerPriority::from_code(rejected).unwrap(),
            });
        let ours = UplinkRejectCommand {
            cause,
            priorities,
            talker,
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&record.message));
    });
    assert_eq!(alone, 4);
    replay("uplink_release_cmd", |record| {
        let code = record.number("cause").unwrap();
        let msg = gsm0808_create_uplink_release_cmd(code);
        assert_eq!(built(msg), record.message);
        if let Some(cause) = cause(code) {
            let ours = UplinkReleaseCommand { cause }.encode();
            assert_eq!(ours.ok().as_deref(), octets(&record.message));
        }
    });
    replay("uplink_seized_cmd", |record| {
        let code = record.number("cause").unwrap();
        let priority = octet(record, "talker_priority");
        let emergency = record.get("emergency") == Some("1");
        let (ti, talker) = talker(record);
        let msg = gsm0808_create_uplink_seized_cmd(&Gsm0808UplinkSeizedCmd {
            cause: code,
            talker_priority: priority,
            emerg_set_ind_present: emergency,
            talker_identity: ti,
        });
        assert_eq!(built(msg), record.message);
        if let Some(cause) = cause(code) {
            let ours = UplinkSeizedCommand {
                cause,
                priority: talker_priority(priority).unwrap(),
                emergency,
                talker,
            };
            assert_eq!(ours.encode().ok().as_deref(), octets(&record.message));
        }
    });
}

#[test]
fn additional_information_matches_c() {
    replay("additional_info", |record| {
        let (ti, talker) = talker(record);
        let msg = gsm0808_create_vgcs_additional_info(&ti.unwrap());
        assert_eq!(built(msg), record.message);
        if let Some(talker) = talker {
            let ours = VgcsAdditionalInformation { talker }.encode();
            assert_eq!(ours.ok().as_deref(), octets(&record.message));
        }
    });
}

#[test]
fn area_cell_info_has_its_own_message_type_and_the_segment_of_the_specification() {
    let [mut too_long, mut records, mut no_segment, mut unchecked] = [0; 4];
    replay("area_cell_info", |record| {
        let code = record.number("requirement");
        let mut body = elements(record);
        if let Some(octets) = &mut body {
            // LB-086: C has the type of a VGCS/VBS ASSIGNMENT REQUEST.
            assert_eq!(octets[0], 0x07);
            octets[0] = 0x3c;
            records += 1;
            let value = record.hex("segment").unwrap();
            if correct_segment(octets, 1, &value).is_none() {
                body = None;
                no_segment += 1;
            }
        }
        let expected = body.and_then(|body| with_elements(body, &mut too_long));
        let (cils, cells) = segment(record, "segment").unwrap();
        let (last, number) = (cils.seq_last, cils.seq_number);
        let msg = gsm0808_create_vgcs_vbs_area_cell_info(&Gsm0808VgcsVbsAreaCellInfo {
            cils,
            ass_req: code,
        });
        assert_eq!(built(msg), expected);
        let requirement = code.map(AssignmentRequirement::from_code);
        let (Some(cells), true) = (cells, requirement != Some(None)) else {
            unchecked += 1;
            return;
        };
        let ours = VgcsVbsAreaCellInfo {
            area: CellIdentifierListSegment {
                last,
                number,
                cells,
            },
            requirement: requirement.flatten(),
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&expected));
    });
    // 126 LACs.
    assert_eq!((too_long, records), (1, 80));
    // 2 kinds without the PLMN or LAI, 8 each, and 127 LACs.
    assert_eq!(no_segment, 2 * 8 + 1);
    // Those 2 kinds, 3 without cells, and a requirement of 3 for the other 5.
    assert_eq!(unchecked, 2 * 8 + 3 * 2 + 5);
}

#[test]
fn assignment_status_matches_c_but_for_its_segments() {
    let [mut too_long, mut no_segment, mut unchecked] = [0; 3];
    replay("assign_stat", |record| {
        let keys = [
            "established",
            "to_be_established",
            "released",
            "not_established",
        ];
        let status = octet(record, "cell_status");
        let mut body = elements(record);
        let mut at = 1;
        for value in keys.iter().filter_map(|key| record.hex(key)) {
            let Some(octets) = &mut body else { break };
            match correct_segment(octets, at, &value) {
                Some(end) => at = end,
                None => {
                    body = None;
                    no_segment += 1;
                }
            }
        }
        let expected = body.and_then(|body| with_elements(body, &mut too_long));
        let segments = keys.map(|key| segment(record, key));
        let [est, tbe, rel, ne] = segments.clone().map(|segment| segment.map(|(c, _)| c));
        let msg = gsm0808_create_vgcs_vbs_assign_stat(&Gsm0808VgcsVbsAssignStat {
            cils_est: est,
            cils_tbe: tbe,
            cils_rel: rel,
            cils_ne: ne,
            cell_status: status,
        });
        assert_eq!(built(msg), expected);
        let missing = segments.iter().flatten().any(|(_, ours)| ours.is_none());
        let both = status.is_some() && segments.iter().any(Option::is_some);
        let known = status.map(GroupCallCellStatus::from_code);
        if missing || both || known == Some(None) {
            unchecked += 1;
            return;
        }
        let [established, to_be_established, released, not_established] =
            segments.map(|segment| segment.and_then(|(_, ours)| ours));
        let ours = match known.flatten() {
            Some(status) => VgcsVbsAssignmentStatus::Cell(status),
            None => VgcsVbsAssignmentStatus::Cells {
                established,
                to_be_established,
                released,
                not_established,
            },
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&expected));
    });
    // 62 LACs and 63 to 65 more. 2 kinds without the PLMN or LAI.
    assert_eq!((too_long, no_segment), (3, 2));
    // Those 2, 15 with both segments and a status, and 5 unknown statuses.
    assert_eq!(unchecked, 2 + 15 + 5);
}

#[test]
fn sms_has_the_message_type_and_element_of_the_specification() {
    replay("sms", |record| {
        let message = record.hex("message").unwrap();
        // LB-087: C has no message type, and the element of a cell status.
        let len = message.len() as u8;
        let c = [&[0, len + 2, 0x70, len], message.as_slice()].concat();
        assert_eq!(octets(&record.message), Some(c.as_slice()));
        let expected = Message {
            l3: Some(0),
            l4: None,
            octets: [&[0, len + 3, 0x61, 0x6e, len], message.as_slice()].concat(),
        };
        let msg = built(gsm0808_create_vgcs_sms(&message));
        assert_eq!(msg.as_ref(), Some(&expected));
        let ours = VgcsSms { message }.encode().unwrap();
        assert_eq!(ours, expected.octets);
    });
}

#[test]
fn notification_data_matches_c() {
    let [mut short, mut dropped] = [0; 2];
    replay("notification_data", |record| {
        let data = record.hex("data").unwrap();
        let value = record.hex("data_identity").unwrap();
        let mut data_ident = Gsm0808DataIdentity::default();
        assert_eq!(gsm0808_dec_data_identity(&mut data_ident, &value), 1);
        let digits = record.get("msisdn");
        let msg = gsm0808_create_notification_data(&Gsm0808NotificationData {
            app_data: data.clone(),
            data_ident,
            msisdn: digits.map(|digits| digits.as_bytes().to_vec()),
        });
        assert_eq!(built(msg), record.message);
        let Ok(data) = data.try_into() else {
            // TD-020, as for the numbers below.
            short += 1;
            return;
        };
        let msisdn = match digits.map(str::parse::<BcdNumber>) {
            None => None,
            Some(Ok(msisdn)) => Some(msisdn),
            Some(Err(_)) => {
                let c = &record.message.as_ref().unwrap().octets;
                assert_eq!(c.len(), 3 + 11 + 3);
                dropped += 1;
                return;
            }
        };
        let ours = NotificationData {
            data,
            identity: DataIdentity::decode(&value).unwrap(),
            msisdn,
        };
        assert_eq!(ours.encode().ok().as_deref(), octets(&record.message));
    });
    assert_eq!((short, dropped), (9, 6));
}

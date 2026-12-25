use osmocore_rs::base::msgb::{Msgb, MsgbError};
use osmocore_rs::compat::gsm0808::*;
use osmocore_rs::compat::gsm29205::*;
use osmocore_rs::gsm::gsm0808::*;
use osmocore_rs::gsm::gsm29205::{GcrError, GlobalCallReference};
use osmocore_rs::gsm::tlv::{TlvError, TlvParsed, encode, parse, parse_multiple};

#[test]
fn codes_round_trip() {
    fn check<T: Copy + PartialEq + std::fmt::Debug>(
        all: &[T],
        code: fn(T) -> u8,
        from_code: fn(u8) -> Option<T>,
    ) {
        for &value in all {
            assert_eq!(from_code(code(value)), Some(value));
        }
        let assigned = (0..=255).filter(|&code| from_code(code).is_some()).count();
        assert_eq!(assigned, all.len());
    }
    check(BssapType::ALL, BssapType::code, BssapType::from_code);
    check(DlciSapi::ALL, DlciSapi::code, DlciSapi::from_code);
    check(MessageType::ALL, MessageType::code, MessageType::from_code);
    check(ElementId::ALL, ElementId::code, ElementId::from_code);
    check(
        FieldElementId::ALL,
        FieldElementId::code,
        FieldElementId::from_code,
    );
    check(CauseCode::ALL, CauseCode::code, CauseCode::from_code);
    check(CauseClass::ALL, CauseClass::code, CauseClass::from_code);
    check(
        PermittedSpeech::ALL,
        PermittedSpeech::code,
        PermittedSpeech::from_code,
    );
    check(
        SpeechCodecType::ALL,
        SpeechCodecType::code,
        SpeechCodecType::from_code,
    );
    check(
        ChosenEncryptionAlgorithm::ALL,
        ChosenEncryptionAlgorithm::code,
        ChosenEncryptionAlgorithm::from_code,
    );
    check(
        LclsConfiguration::ALL,
        LclsConfiguration::code,
        LclsConfiguration::from_code,
    );
    check(
        LclsConnectionStatusControl::ALL,
        LclsConnectionStatusControl::code,
        LclsConnectionStatusControl::from_code,
    );
    check(
        LclsBssStatus::ALL,
        LclsBssStatus::code,
        LclsBssStatus::from_code,
    );
}

#[test]
fn messages_only_the_specification_has() {
    // TS 48.008 3.2.2.1 assigns these; libosmocore names neither.
    assert_eq!(
        MessageType::from_code(0x3f),
        Some(MessageType::MsRegistrationEnquiry)
    );
    assert_eq!(
        MessageType::from_code(0x38),
        Some(MessageType::MsRegistrationEnquiryResponse)
    );
    assert_eq!(gsm0808_bssmap_name(0x3f), "unknown 0x3f");
    assert_eq!(gsm0808_bssmap_name(0x38), "unknown 0x38");
    assert_eq!(format!("{:>12}|", MessageType::CommonId), "   COMMON ID|");
}

#[test]
fn every_one_octet_cause_round_trips() {
    for octet in 0..=0x7f {
        let cause = Cause::from_octet(octet).unwrap();
        assert_eq!(cause.octet(), Some(octet));
        assert_eq!(cause.national_octet(), None);
        assert_eq!(cause.code(), CauseCode::from_code(octet));
        assert_eq!(cause.encode(), [octet]);
        assert_eq!(Cause::decode(&[octet]), Ok(cause));
        // TS 48.008 3.1.19.3: additional octets are no error.
        assert_eq!(Cause::decode(&[octet, 0xff, 0xff]), Ok(cause));
        assert_eq!(cause.to_string(), gsm0808_cause_name(octet));
    }
    assert_eq!(Cause::from_octet(0x80), None);
}

#[test]
fn national_causes_keep_their_class() {
    for &class in CauseClass::ALL {
        for octet in [0x00, 0x09, 0x41, 0xff] {
            let cause = Cause::national(class, octet);
            assert_eq!(
                (cause.class(), cause.national_octet()),
                (class, Some(octet))
            );
            assert_eq!((cause.code(), cause.octet()), (None, None));
            let bytes = cause.encode();
            assert_eq!(bytes, [0x80 | class.code() << 4, octet]);
            assert_eq!(Cause::decode(&bytes), Ok(cause));

            // C's integer for both octets encodes the same, and decodes without the class.
            let mut msg = Msgb::new(8).unwrap();
            let both = u16::from_be_bytes([bytes[0], bytes[1]]);
            assert_eq!(gsm0808_enc_cause(&mut msg, both), Ok(4));
            assert_eq!(msg.data(), [0x04, 2, bytes[0], octet]);
            let (parsed, _) = parse(&BSSMAP_ELEMENTS, msg.data(), [None, None]).unwrap();
            assert_eq!(gsm0808_get_cause(&parsed), i32::from(octet));
        }
    }
    let national = Cause::national(CauseClass::InvalidMessage, 0x09);
    assert_ne!(national, Cause::from(CauseCode::CallControl));
    assert_eq!(national.to_string(), "Invalid message, national 0x09");
}

#[test]
fn malformed_causes_are_errors() {
    assert_eq!(Cause::decode(&[]), Err(CauseError::Truncated));
    assert_eq!(Cause::decode(&[0x80]), Err(CauseError::Truncated));
    assert_eq!(Cause::decode(&[0x81]), Err(CauseError::Truncated));
    assert_eq!(Cause::decode(&[0x81, 1]), Err(CauseError::Reserved(0x81)));
}

#[test]
fn a_full_message_is_left_alone() {
    let mut msg = Msgb::new(2).unwrap();
    assert_eq!(
        gsm0808_enc_cause(&mut msg, 0x41),
        Err(TlvError::Msgb(MsgbError::NotEnoughTailroom))
    );
    let gcr = OsmoGcrParsed {
        net_len: 3,
        ..Default::default()
    };
    assert_eq!(
        osmo_enc_gcr(&mut msg, Some(&gcr)),
        Err(MsgbError::NotEnoughTailroom)
    );
    assert_eq!(osmo_enc_gcr(&mut msg, None), Ok(0));
    assert!(msg.data().is_empty());
}

#[test]
fn diagnostics_split_their_error_pointer() {
    let diagnostics = Diagnostics::decode(&[0x02, 0xf8, 0x26, 0x04]).unwrap();
    assert_eq!(diagnostics.octet, ErrorOctet(2));
    // The upper four bits are spare.
    assert_eq!(diagnostics.bit, ErrorBit(8));
    assert_eq!(diagnostics.message, [0x26, 0x04]);
    assert_eq!(Diagnostics::decode(&[0, 0]).unwrap().message, [0; 0]);
    assert_eq!(Diagnostics::decode(&[0]), Err(ElementLengthError(1)));
}

/// Every element the table defines encodes and parses back, next to a flag that a wrong
/// length would swallow.
#[test]
fn every_element_parses_next_to_another() {
    for &id in ElementId::ALL {
        let value = match id.def() {
            def if def.fixed_len != 0 => vec![0x5a; usize::from(def.fixed_len)],
            def if def.kind == osmocore_rs::gsm::tlv::TlvType::T => vec![],
            _ => vec![0x5a],
        };
        let mut elements = TlvParsed::new();
        elements.set(id.code(), Some(&value));
        elements.set(ElementId::OsmuxSupport.code(), Some(&[]));
        let mut msg = Msgb::new(64).unwrap();
        encode(&mut msg, &BSSMAP_ELEMENTS, &elements).unwrap();
        let (parsed, _) = parse(&BSSMAP_ELEMENTS, msg.data(), [None, None]).unwrap();
        assert_eq!(parsed.get(id.code()), Some(&value[..]), "{id:?}");
        assert!(parsed.is_present(ElementId::OsmuxSupport.code()));
    }
}

/// TS 48.008 3.1.19.3: what comes before an unassigned element still counts.
#[test]
fn elements_before_an_unassigned_one_are_kept() {
    let message = [0x04, 0x01, 0x09, 0x02, 0x01, 0x00];
    assert_eq!(
        parse(&BSSMAP_ELEMENTS, &message, [None, None]).map(|(_, count)| count),
        Err(TlvError::UnknownType)
    );
    let mut decoded = [TlvParsed::new()];
    assert!(parse_multiple(&mut decoded, &BSSMAP_ELEMENTS, &message, [None, None]).is_err());
    assert_eq!(decoded[0].get(ElementId::Cause.code()), Some(&[0x09][..]));
}

#[test]
fn global_call_references_check_their_lengths() {
    let cr = [1, 2, 3, 4, 5];
    for len in [0, 1, 2, 6, 300] {
        assert_eq!(
            GlobalCallReference::new(&vec![0; len], 0, cr),
            Err(GcrError::NetworkIdLength(len))
        );
    }
    let gcr = GlobalCallReference::new(&[7, 8, 9, 10], 0x0102, cr).unwrap();
    assert_eq!(gcr.network_id(), [7, 8, 9, 10]);
    assert_eq!((gcr.node_id(), gcr.call_reference_id()), (0x0102, cr));
    assert_eq!(gcr.encoded_len(), 14);

    let bytes = gcr.encode();
    for len in 0..bytes.len() {
        assert_eq!(
            GlobalCallReference::decode(&bytes[..len]),
            Err(GcrError::Truncated)
        );
    }
    let changed = |at: usize, value: u8| {
        let mut bytes = bytes.clone();
        bytes[at] = value;
        GlobalCallReference::decode(&bytes)
    };
    assert_eq!(changed(0, 6), Err(GcrError::NetworkIdLength(6)));
    assert_eq!(changed(5, 3), Err(GcrError::NodeIdLength(3)));
    assert_eq!(changed(8, 4), Err(GcrError::CallReferenceIdLength(4)));
}

/// C would read past the struct's five octets.
#[test]
fn comparing_references_stays_inside_the_struct() {
    let a = OsmoGcrParsed {
        net_len: 200,
        net: [1, 2, 3, 4, 5],
        ..Default::default()
    };
    let mut b = a;
    assert!(osmo_gcr_eq(&a, &b));
    b.net[4] = 6;
    assert!(!osmo_gcr_eq(&a, &b));
}

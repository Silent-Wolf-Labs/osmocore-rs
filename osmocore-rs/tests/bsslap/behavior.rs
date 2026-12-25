//! Behavior of BSSLAP that the C records don't show.

use osmocore_rs::base::msgb::{Msgb, MsgbError};
use osmocore_rs::compat::bsslap::*;
use osmocore_rs::gsm::bsslap::*;
use osmocore_rs::gsm::gsm48::{ChannelDescription, ChannelFrequency};
use osmocore_rs::gsm::gsm0808::LcsCauseCode;
use osmocore_rs::gsm::tlv::{TlvError, TlvType, parse};

#[test]
fn elements_that_libosmocore_misreads_parse() {
    let reset = [
        0x0b, 0x09, 0x12, 0x34, 0x01, 0x2a, 0x10, 0x0a, 0xb2, 0xf5, 0x18, 0x04,
    ];
    let optional = [
        0x1e, 0x00, 0x17, 0x2c, 0x05, 0x2e, 0x12, 0x34, 0x1b, 0x00, 0x03, 0x20, 0x01, 0x02,
    ];
    let octets = [&reset[..], &optional].concat();
    let message = Message::decode(&octets).unwrap();
    assert_eq!(message.encode(), reset);

    let (elements, count) = parse(&BSSLAP_ELEMENTS, &octets[1..], [None, None]).unwrap();
    assert_eq!(count, 8);
    let get = |id: ElementId| elements.get(id.code()).unwrap();
    assert_eq!(get(ElementId::LocationAreaCode), [0x00, 0x17]);
    assert_eq!(get(ElementId::Tfi), [0x05]);
    assert_eq!(get(ElementId::PowerUpStartingTime), [0x12, 0x34]);
    assert_eq!(get(ElementId::Rrlp), [0x20, 0x01, 0x02]);
}

#[test]
fn only_assigned_elements_have_a_format() {
    for code in 0..=255 {
        let known = ElementId::from_code(code);
        let format = known.map_or(TlvType::None, |id| id.def().kind);
        assert_eq!(BSSLAP_ELEMENTS.get(code).kind, format);
        assert_eq!(known.is_some(), format != TlvType::None);
    }
}

#[test]
fn errors_say_what_is_wrong() {
    let error = |octets: &[u8]| Message::decode(octets).unwrap_err();
    assert_eq!(error(&[]), BsslapError::Empty);
    assert_eq!(
        error(&[0x0f, 0x19, 0]),
        BsslapError::UnsupportedMessage(0x0f)
    );
    let missing = error(&[0x0c]);
    assert_eq!(
        missing,
        BsslapError::Missing(MessageType::Abort, ElementId::Cause)
    );
    assert_eq!(missing.to_string(), "BSSLAP Abort without Cause");
    assert_eq!(missing.lcs_cause(), LcsCauseCode::DataMissing);
    let cut = error(&[0x0c, 0x18]);
    assert_eq!(
        cut,
        BsslapError::Elements(MessageType::Abort, TlvError::LengthBeyondBuffer)
    );
    assert_eq!(cut.lcs_cause(), LcsCauseCode::Unspecified);
}

#[test]
fn an_unassigned_cause_is_kept() {
    let Message::Abort(cause) = Message::decode(&[0x0c, 0x18, 0x0b]).unwrap() else {
        panic!("not an Abort");
    };
    assert_eq!((cause.code(), cause.octet()), (None, 0x0b));
    assert_eq!(cause.to_string(), "unknown cause 0x0b");
    assert_eq!(Message::Abort(cause).encode(), [0x0c, 0x18, 0x0b]);
}

#[test]
fn channel_descriptions_have_values_that_fit() {
    let arfcn = ChannelFrequency::Arfcn;
    let hopping = |maio, hsn| ChannelFrequency::Hopping { maio, hsn };
    assert!(ChannelDescription::new(0xff, 7, arfcn(1023)).is_some());
    assert_eq!(ChannelDescription::new(0, 8, arfcn(0)), None);
    assert_eq!(ChannelDescription::new(0, 0, arfcn(1024)), None);
    assert_eq!(ChannelDescription::new(0, 0, hopping(64, 0)), None);
    assert_eq!(ChannelDescription::new(0, 0, hopping(0, 64)), None);
    // MAIO 0b101011 is in both octets.
    let channel = ChannelDescription::new(0x0a, 5, hopping(0x2b, 0x35)).unwrap();
    assert_eq!(channel.to_bytes(), [0x0a, 0xba, 0xf5]);
    for high in 0..=255 {
        for low in 0..=255 {
            let channel = ChannelDescription::from_bytes(&[1, high, low]);
            let again =
                ChannelDescription::new(1, channel.training_sequence(), channel.frequency());
            assert_eq!(again, Some(channel));
            let spare = if high & 0x10 == 0 { 0x0c } else { 0 };
            assert_eq!(channel.to_bytes(), [1, high & !spare, low]);
        }
    }
}

#[test]
fn a_full_message_is_an_error() {
    for msg_type in [2, 0x0f] {
        let mut msg = Msgb::new(5).unwrap();
        msg.put_slice(&[0; 5]).unwrap();
        let pdu = BsslapPdu {
            msg_type,
            ..BsslapPdu::default()
        };
        let error = Err(MsgbError::NotEnoughTailroom);
        assert_eq!(osmo_bsslap_enc(&mut msg, &pdu), error);
        assert_eq!(msg.data().len(), 5);
    }
}

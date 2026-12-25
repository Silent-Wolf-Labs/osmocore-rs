//! Behavior of BSSMAP-LE that the C records don't show.

use osmocore_rs::base::msgb::Msgb;
use osmocore_rs::compat::bssmap_le::*;
use osmocore_rs::gsm::bsslap::{self, BsslapError};
use osmocore_rs::gsm::bssmap_le::*;
use osmocore_rs::gsm::gad::{AltitudeUncertainty, Area, AreaError, Point, Uncertainty};
use osmocore_rs::gsm::gsm0808::{
    AltitudeRequest, CellIdentifier, CellIdentifierKind, LcsCause, LcsCauseCode, LcsClientCode,
    LocationType, QualityOfService, ResponseTime,
};
use osmocore_rs::gsm::gsm23003::LacCi;
use osmocore_rs::gsm::tlv::{TlvError, TlvType, parse};

const CELL: CellIdentifier = CellIdentifier::LacCi(LacCi { lac: 23, ci: 42 });

fn decode(message: &[u8]) -> Result<Message, BssmapLeError> {
    Message::decode(&[&[0, message.len() as u8], message].concat())
}

/// C's decoder with the message at the start of the buffer.
fn decode_c(octets: &[u8]) -> Result<BssapLePdu, OsmoBssapLeErr> {
    let mut msg = Msgb::new(1024).unwrap();
    msg.put_slice(octets).unwrap();
    msg.set_layer_offset(2, Some(msg.data_offset())).unwrap();
    let mut pdu = BssapLePdu::default();
    osmo_bssap_le_dec(&mut pdu, &msg).map(|()| pdu)
}

#[test]
fn a_full_request_survives_the_wire() {
    let request = PerformLocationRequest {
        client_type: Some(LcsClientCode::LawfulIntercept.into()),
        priority: Some(LcsPriority::Highest),
        quality_of_service: Some(QualityOfService {
            velocity: true,
            horizontal: Uncertainty::from_millimeters(50_000),
            altitude: AltitudeRequest::Within(
                AltitudeUncertainty::from_millimeters(10_000).unwrap(),
            ),
            response_time: Some(ResponseTime::DelayTolerant),
        }),
        apdu: Some(bsslap::Message::TaLayer3 { timing_advance: 9 }),
        imsi: Some("001010123456789".parse().unwrap()),
        imei: Some("35209900176148".parse().unwrap()),
        ..PerformLocationRequest::new(LocationType::CurrentLocation, CELL)
    };
    let message = Message::PerformLocationRequest(request);
    let octets = message.encode().unwrap();
    assert_eq!(usize::from(octets[1]), octets.len() - 2);
    assert_eq!(Message::decode(&octets).as_ref(), Ok(&message));
    let c = decode_c(&octets).unwrap();
    assert_eq!(osmo_bssap_le_enc(&c).unwrap().data(), octets);

    // Octets after the message don't count, and every cut is an error.
    let longer = [&octets[..], &[0xff; 3]].concat();
    assert_eq!(Message::decode(&longer).as_ref(), Ok(&message));
    assert_eq!(decode_c(&longer), Ok(c));
    for len in 0..octets.len() {
        let cut = &octets[..len];
        assert_eq!(Message::decode(cut), Err(BssmapLeError::Truncated));
        let error = decode_c(cut).unwrap_err();
        assert_eq!((error.rc, error.bssmap_le_err), (-22, None));
    }
}

#[test]
fn a_request_needs_a_client_and_an_exact_cell() {
    let encode = |request| Message::PerformLocationRequest(request).encode();
    let mut request = PerformLocationRequest::new(LocationType::CurrentLocation, CELL);
    assert_eq!(encode(request), Err(RequestError::MissingClientType));
    request.client_type = Some(LcsClientCode::ValueAdded.into());
    assert!(encode(request).is_ok());
    request.cell = CellIdentifier::Ci(42);
    let error = Err(RequestError::Cell(CellIdentifierKind::Ci));
    assert_eq!(encode(request), error);

    // One without a client, and with another kind of cell, is read all the same.
    let octets = [0x2b, 0x44, 1, 0, 0x05, 3, 2, 0, 42];
    let Ok(Message::PerformLocationRequest(request)) = decode(&octets) else {
        panic!("not a request");
    };
    assert_eq!(request.client_type, None);
    assert_eq!(request.cell, CellIdentifier::Ci(42));
}

#[test]
fn a_response_has_an_area_or_a_cause() {
    let area = Area::from(Point::new(45_000_000, -90_000_000).unwrap());
    let responses = [
        Ok(None),
        Ok(Some(area.clone())),
        Err(LcsCause::position_method_failure(3)),
    ];
    for response in responses {
        let message = Message::PerformLocationResponse(response);
        let octets = message.encode().unwrap();
        assert_eq!(Message::decode(&octets), Ok(message));
    }
    let mut both = vec![0x2d, 0x45, 7];
    both.extend(area.as_bytes());
    both.extend([0x47, 1, 6]);
    let failed = Err(LcsCauseCode::TargetMsUnreachable.into());
    let failed = Ok(Message::PerformLocationResponse(failed));
    assert_eq!(decode(&both), failed);
    // The area doesn't count then, so it may be a wrong one.
    both[3] = 0xf0;
    assert_eq!(decode(&both), failed);
}

#[test]
fn an_unassigned_cause_is_kept() {
    let Ok(message @ Message::PerformLocationAbort(cause)) = decode(&[0x2e, 0x47, 2, 0x10, 1])
    else {
        panic!("not an abort");
    };
    assert_eq!((cause.code(), cause.octet()), (None, 0x10));
    assert_eq!(cause.to_string(), "unknown LCS cause 16");
    assert_eq!(message.encode().unwrap(), [0, 4, 0x2e, 0x47, 1, 0x10]);
}

#[test]
fn multilateration_elements_have_no_length() {
    // A TA Layer3, then the elements of 3GPP TS 49.031 10.34 to 10.45 that have none.
    let elements = [
        0x49, 0, 4, 1, 0x0d, 1, 7, 0x84, 0x01, 0x86, 0x02, 0x87, 0x03, 0x88, 0x01, 0x23, 0x89,
        0x04, 0x8c, 0x05, 0x8d, 0x45, 0x67, 0x8e, 0x06, 0x8f, 0x07,
    ];
    let message = [&[0x2a], &elements[..], &[0x8b], &[0x5a; 18]].concat();
    let expected = bsslap::Message::TaLayer3 { timing_advance: 7 };
    let expected = Message::ConnectionOrientedInformation(expected);
    assert_eq!(decode(&message), Ok(expected));
    let (parsed, count) = parse(&BSSMAP_LE_ELEMENTS, &message[1..], [None, None]).unwrap();
    assert_eq!(count, 11);
    let get = |id: ElementId| parsed.get(id.code()).unwrap();
    assert_eq!(get(ElementId::MultilaterationTimingAdvance), [0x01, 0x23]);
    assert_eq!(get(ElementId::CoverageClass), [0x07]);
    assert_eq!(get(ElementId::RandomIdSet), [0x5a; 18]);
}

#[test]
fn only_assigned_elements_have_a_format() {
    for code in 0..=255 {
        let known = ElementId::from_code(code);
        let format = known.map_or(TlvType::None, |id| id.def().kind);
        assert_eq!(BSSMAP_LE_ELEMENTS.get(code).kind, format);
        assert_eq!(known.is_some(), format != TlvType::None);
    }
}

#[test]
fn errors_say_what_is_wrong() {
    let error = |message: &[u8]| decode(message).unwrap_err();
    assert_eq!(error(&[]), BssmapLeError::Empty);
    assert_eq!(error(&[0x2f]), BssmapLeError::UnsupportedMessage(0x2f));
    let discriminator = Message::decode(&[1, 1, 0x31]).unwrap_err();
    assert_eq!(discriminator, BssmapLeError::Discriminator(1));

    let missing = error(&[0x2e]);
    let expected = BssmapLeError::Missing(MessageType::PerformLocationAbort, ElementId::LcsCause);
    assert_eq!(missing, expected);
    assert_eq!(missing.lcs_cause(), LcsCauseCode::DataMissing);
    let text = "BSSMAP-LE PERFORM LOCATION ABORT without LCS Cause";
    assert_eq!(missing.to_string(), text);

    let cut = error(&[0x31, 0x47]);
    let inner = TlvError::OffsetBeyondBuffer;
    let expected = BssmapLeError::Elements(MessageType::ResetAcknowledge, inner);
    assert_eq!(cut, expected);
    assert!(std::error::Error::source(&cut).is_some());

    let in_element = |message: &[u8]| match error(message) {
        BssmapLeError::Element(_, element, error) => (element, error),
        error => panic!("{error}"),
    };
    let apdu = |error| (ElementId::Apdu, error);
    let abort_without_cause =
        BsslapError::Missing(bsslap::MessageType::Abort, bsslap::ElementId::Cause);
    assert_eq!(
        in_element(&[0x2a, 0x49, 0, 2, 1, 0x0c]),
        apdu(ElementError::Bsslap(abort_without_cause))
    );
    assert_eq!(
        in_element(&[0x2a, 0x49, 0, 2, 3, 0]),
        apdu(ElementError::Protocol(3))
    );
    let shape = ElementError::Area(AreaError::Shape(15));
    let estimate = in_element(&[0x2d, 0x45, 1, 0xf0]);
    assert_eq!(estimate, (ElementId::GeographicLocation, shape));
}

#[test]
fn quality_of_service_ignores_what_does_not_count() {
    let decode = |octets: &[u8]| QualityOfService::decode(octets).unwrap();
    let nothing = QualityOfService::default();
    // Spare bits, accuracies without their indicators, and the reserved response time.
    assert_eq!(decode(&[0xfc, 0x7f, 0xff, 0xff, 0xff]), nothing);
    assert_eq!(nothing.encode(), [0; 4]);
    let any_altitude = decode(&[1, 0, 0x7f, 0]);
    assert_eq!(any_altitude.altitude, AltitudeRequest::Any);
    assert_eq!(any_altitude.encode(), [1, 0, 0, 0]);
    assert!(QualityOfService::decode(&[0; 3]).is_err());
}

#[test]
fn an_altitude_uncertainty_is_never_too_small() {
    // From 3GPP TS 23.032 table 2, which rounds them.
    for (code, millimeters) in [(0, 0), (1, 1_125), (2, 2_278), (20, 28_737), (127, 990_484)] {
        let uncertainty = AltitudeUncertainty::from_code(code).unwrap();
        assert_eq!(uncertainty.millimeters(), millimeters, "{code}");
        let again = AltitudeUncertainty::from_millimeters(millimeters);
        assert_eq!(again, Some(uncertainty));
    }
    let next = AltitudeUncertainty::from_millimeters(1_126).unwrap();
    assert_eq!(next.code(), 2);
    assert_eq!(AltitudeUncertainty::from_millimeters(990_485), None);
    assert_eq!(AltitudeUncertainty::from_code(128), None);
}

#[test]
fn a_message_without_an_l2_header_is_an_error() {
    let mut msg = Msgb::new(8).unwrap();
    msg.put_slice(&[0, 1, 0x31]).unwrap();
    let mut pdu = BssapLePdu::default();
    assert!(osmo_bssap_le_dec(&mut pdu, &msg).is_err());
    // It can also point to after the end, or before the data.
    msg.set_layer_offset(2, Some(msg.tail_offset() + 1))
        .unwrap();
    assert!(osmo_bssap_le_dec(&mut pdu, &msg).is_err());
    msg.set_layer_offset(2, Some(msg.data_offset())).unwrap();
    assert_eq!(osmo_bssap_le_dec(&mut pdu, &msg), Ok(()));
    msg.pull(1).unwrap();
    assert!(osmo_bssap_le_dec(&mut pdu, &msg).is_err());
}

#[test]
fn a_cell_that_c_aborts_for_is_not_sent() {
    let mut pdu = BssapLePdu::default();
    pdu.bssmap_le.msg_type = 0x2b;
    assert!(osmo_bssap_le_enc(&pdu).is_some());
    pdu.bssmap_le.perform_loc_req.cell_id.id_discr = 7;
    assert!(osmo_bssap_le_enc(&pdu).is_none());
}

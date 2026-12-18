//! What the message builders do that C's observations don't show.

use osmocore_rs::base::msgb::{Msgb, MsgbError};
use osmocore_rs::compat::gsm0808::*;
use osmocore_rs::gsm::auth::{Kc, Kc128};
use osmocore_rs::gsm::gsm0808::*;
use osmocore_rs::gsm::tlv::parse;

#[test]
fn a_circuit_has_a_multiplex_and_a_timeslot() {
    let circuit = CircuitIdentityCode::new(2047, 31).unwrap();
    assert_eq!(circuit, CircuitIdentityCode(0xffff));
    let circuit = CircuitIdentityCode(0x0123);
    assert_eq!((circuit.multiplex(), circuit.timeslot()), (9, 3));
    assert_eq!(CircuitIdentityCode::new(9, 3), Some(circuit));
    assert_eq!(CircuitIdentityCode::new(2048, 0), None);
    assert_eq!(CircuitIdentityCode::new(0, 32), None);
}

#[test]
fn a_dlci_has_a_sapi_next_to_its_channel() {
    assert_eq!(Dlci::from(DlciSapi::Sms), Dlci(3));
    // SAPI 3 on the SACCH.
    assert_eq!(Dlci(0xc3).sapi(), Some(DlciSapi::Sms));
    assert_eq!(Dlci(0x80).sapi(), Some(DlciSapi::RrMmCc));
    assert_eq!(Dlci(1).sapi(), None);
}

#[test]
fn a_message_fills_its_length_octet_exactly() {
    let mut message = CompleteLayer3Information {
        cell: CellIdentifier::Lac(1),
        message: vec![0; 247],
        codecs: None,
    };
    let encoded = message.encode().unwrap();
    assert_eq!((encoded.len(), encoded[1]), (257, 255));
    message.message.push(0);
    assert_eq!(message.encode(), Err(MessageError::TooLong(256)));
    // An element that its own length octet can't count is too long in any case.
    message.message = vec![0; 256];
    assert_eq!(message.encode(), Err(MessageError::TooLong(264)));

    let dtap = |len| Dtap {
        dlci: DlciSapi::RrMmCc.into(),
        message: vec![0; len],
    };
    assert_eq!(dtap(255).encode().unwrap()[..3], [1, 0, 255]);
    assert_eq!(dtap(256).encode(), Err(MessageError::TooLong(256)));
}

#[test]
fn a_message_parses_back_into_its_elements() {
    let request = AssignmentRequest {
        circuit: CircuitIdentityCode::new(1, 2),
        kc128: Some(Kc128::new([7; 16])),
        lcls: Lcls {
            correlation_not_needed: true,
            ..Lcls::default()
        },
        ..AssignmentRequest::new(ChannelType::Signalling(SignallingChannelRate::Any))
    };
    let encoded = request.encode().unwrap();
    assert_eq!(encoded[..3], [0, encoded.len() as u8 - 2, 1]);
    let (elements, _) = parse(&BSSMAP_ELEMENTS, &encoded[3..], [None, None]).unwrap();
    let element = |id: ElementId| elements.get(id.code());
    let channel = element(ElementId::ChannelType).unwrap();
    assert_eq!(ChannelType::decode(channel), Ok(request.channel_type));
    assert_eq!(
        element(ElementId::CircuitIdentityCode),
        Some(&[0, 0x22][..])
    );
    assert_eq!(element(ElementId::Kc128), Some(&[7; 16][..]));
    assert_eq!(Lcls::from_elements(&elements), request.lcls);
}

#[test]
fn an_assignment_complete_may_have_no_elements() {
    let empty = AssignmentComplete::default();
    assert_eq!(empty.encode().unwrap(), [0, 1, 2]);
}

#[test]
fn errors_of_elements_stop_a_message() {
    let no_algorithm = CipherModeCommand {
        encryption: EncryptionInformation {
            permitted: PermittedAlgorithms::default(),
            key: None,
        },
        imeisv: None,
        kc128: None,
    };
    let error = no_algorithm.encode().unwrap_err();
    assert_eq!(error, EncryptionInformationError::NoAlgorithm.into());
    assert_eq!(error.to_string(), "no encryption algorithm is permitted");

    let no_versions = AssignmentRequest::new(ChannelType::Speech {
        rate: SpeechChannelRate::Full,
        versions: Vec::new(),
        ctm: false,
    });
    let error = no_versions.encode().unwrap_err();
    assert!(matches!(error, MessageError::ChannelType(_)), "{error}");
}

#[test]
fn debug_output_hides_keys() {
    let command = CipherModeCommand {
        encryption: EncryptionInformation {
            permitted: PermittedAlgorithms(0x10),
            key: Some(Kc::new([0xab; 8])),
        },
        imeisv: None,
        kc128: Some(Kc128::new([0xab; 16])),
    };
    let c = Gsm0808CipherModeCommand {
        ei: Gsm0808EncryptInfo {
            perm_algo: vec![5],
            key: vec![0xab; 8],
        },
        cipher_response_mode: None,
        kc128: Some([0xab; 16]),
    };
    for text in [format!("{command:?}"), format!("{c:?}")] {
        assert!(!text.contains("171") && !text.contains("ab"), "{text}");
    }
}

/// C aborts for all of these.
#[test]
fn calls_for_which_c_aborts_return_nothing() {
    let imsi = [b'1'; 33];
    let cells = Gsm0808CellIdList2 {
        id_discr: CELL_IDENT_LAC,
        id_list: vec![Gsm0808CellIdU::default()],
    };
    assert!(gsm0808_create_paging2(&imsi, None, &cells, None).is_none());
    assert!(gsm0808_create_paging2(&imsi[..32], None, &cells, None).is_some());
    let unknown = Gsm0808CellIdList2 {
        id_discr: 8,
        ..cells
    };
    assert!(gsm0808_create_paging2(&imsi[..15], None, &unknown, None).is_none());
    let channel = Gsm0808ChannelType::default();
    assert!(gsm0808_create_ass(&channel, None, None, None, None).is_none());
    let algorithm = Gsm0808EncryptInfo {
        perm_algo: vec![9],
        key: Vec::new(),
    };
    assert!(gsm0808_create_cipher(&algorithm, None).is_none());
    assert!(gsm0808_create_dtap(&[0; 600], 0).is_none());

    let mut msg = Msgb::with_headroom(16, 2).unwrap();
    assert_eq!(
        gsm0808_prepend_dtap_header(&mut msg, 0),
        Err(MsgbError::NotEnoughHeadroom)
    );
}

#[test]
fn a_message_keeps_room_for_lower_layers() {
    let msg = gsm0808_create_reset().unwrap();
    assert_eq!(msg.headroom(), 510);
    assert_eq!(msg.tailroom(), 508);
}

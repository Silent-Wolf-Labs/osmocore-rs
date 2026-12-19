//! Group call behavior that the C records don't show: what only the preferred API refuses, and
//! that messages parse into the elements that went in.

use osmocore_rs::base::msgb::Msgb;
use osmocore_rs::compat::gsm0808::*;
use osmocore_rs::gsm::auth::Vstk;
use osmocore_rs::gsm::gsm48::MobileIdentity;
use osmocore_rs::gsm::gsm0808::*;
use osmocore_rs::gsm::tlv::parse;

const CALL: GroupCallReference = GroupCallReference {
    reference: (1 << 27) - 1,
    service: GroupCallService::Broadcast,
    acknowledgement: true,
    priority: CallPriority::LevelA,
    cipher_key: 15,
};

#[test]
fn values_with_too_many_bits_are_errors() {
    assert_eq!(CALL.encode(), Ok([0xff, 0xff, 0xff, 0xef, 0xf0]));
    let reference = 1 << 27;
    let call = GroupCallReference { reference, ..CALL };
    assert_eq!(call.encode(), Err(GroupCallError::Reference(reference)));
    let call = GroupCallReference {
        cipher_key: 16,
        ..CALL
    };
    assert_eq!(call.encode(), Err(GroupCallError::CipherKey(16)));

    let priority = RequestPriority {
        preempts: false,
        level: 16,
        queuing: false,
        preemptible: false,
    };
    assert_eq!(priority.encode(), Err(GroupCallError::PriorityLevel(16)));
    let identity = DataIdentity {
        identifier: 16,
        ..DataIdentity::default()
    };
    assert_eq!(identity.encode(), Err(GroupCallError::DataIdentifier(16)));
    assert_eq!(VstkRand::new(1 << 36), None);
    let rand = VstkRand::new(0xf_edcb_a987).unwrap();
    assert_eq!(rand.encode(), [0xfe, 0xdc, 0xba, 0x98, 0x70]);
    assert_eq!(
        VstkRand::decode(&[0xfe, 0xdc, 0xba, 0x98, 0x7f, 1]),
        Ok(rand)
    );
    assert_eq!(VstkRand::decode(&[0; 4]), Err(GroupCallError::Truncated));
}

#[test]
fn a_talker_identity_has_the_octets_of_its_bits() {
    for (len, bits) in [(0, 0), (1, 0), (1, 9), (2, 8), (17, 137), (18, 137)] {
        let error = GroupCallError::TalkerIdentityBits(bits);
        assert_eq!(TalkerIdentity::new(&vec![0; len], bits), Err(error));
    }
    let talker = TalkerIdentity::new(&[0xab; 17], 136).unwrap();
    assert_eq!((talker.octets().len(), talker.bits()), (17, 136));
    // Only the 136 bits that C has room for, where it would read past its struct.
    let ti = Gsm0808TalkerIdentity {
        talker_id: [0xab; 17],
        id_bits: 137,
    };
    let mut msg = Msgb::new(64).unwrap();
    assert_eq!(gsm0808_enc_talker_identity(&mut msg, &ti), Ok(20));
    assert_eq!(msg.data()[2..], talker.encode());
}

#[test]
fn an_msisdn_has_at_most_20_digits() {
    let mut notification = NotificationData {
        data: [0; 9],
        identity: DataIdentity::default(),
        msisdn: Some("12345678901234567890".parse().unwrap()),
    };
    assert!(notification.encode().is_ok());
    notification.msisdn = Some("123456789012345678901".parse().unwrap());
    let error = GroupCallError::MsisdnDigits(21);
    assert_eq!(notification.encode(), Err(MessageError::GroupCall(error)));
    // C's struct has room for 9 octets.
    let params = Gsm0808NotificationData {
        app_data: vec![0; 10],
        ..Gsm0808NotificationData::default()
    };
    assert!(gsm0808_create_notification_data(&params).is_none());
}

/// LB-086 to LB-089: a receiver can read these, which it can't from C.
#[test]
fn corrected_messages_parse_back() {
    let get = |encoded: &[u8], id: ElementId| {
        let (elements, _) = parse(&BSSMAP_ELEMENTS, &encoded[3..], [None, None]).unwrap();
        elements.get(id.code()).map(<[u8]>::to_vec)
    };
    let sms = VgcsSms {
        message: vec![1, 2, 3],
    };
    let encoded = sms.encode().unwrap();
    assert_eq!(get(&encoded, ElementId::SmsToVgcs), Some(vec![1, 2, 3]));

    let request = UplinkRequest {
        identity: Some(MobileIdentity::Imsi("001010123456789".parse().unwrap())),
        ..UplinkRequest::default()
    };
    let encoded = request.encode().unwrap();
    let identity = request.identity.unwrap().encode();
    let parsed = get(&encoded, ElementId::MobileIdentity);
    assert_eq!(parsed.as_deref(), Some(&identity[..]));

    let failure = VgcsVbsAssignmentFailure {
        cause: CauseCode::EquipmentFailure.into(),
        circuit_pool: None,
        preferred_pools: Some(vec![CircuitPool(3), CircuitPool(27)]),
        codecs: None,
    };
    let encoded = failure.encode().unwrap();
    assert_eq!(get(&encoded, ElementId::CircuitPoolList), Some(vec![3, 27]));
    assert_eq!(get(&encoded, ElementId::CircuitPool), None);
}

#[test]
fn debug_output_has_no_keys() {
    let request = VgcsVbsAssignmentRequest {
        vstk: Some(Vstk::new([0xab; 16])),
        ..VgcsVbsAssignmentRequest::new(
            ChannelType::decode(&[1, 8, 1]).unwrap(),
            AssignmentRequirement::Immediate,
            CellIdentifier::Lac(1),
            CALL,
        )
    };
    let params = Gsm0808VgcsVbsAssignReq {
        vstk: Some([0xab; 16]),
        ..Gsm0808VgcsVbsAssignReq::default()
    };
    for text in [format!("{request:?}"), format!("{params:?}")] {
        assert!(!text.contains("171"), "{text}");
    }
}

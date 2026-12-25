//! BSSLAP against C. Where C is wrong, the expected values follow the element formats of 3GPP
//! TS 48.071 clause 5, which this file has on its own, and each test counts the records that
//! differ.

use crate::bsslap_fixture::{self, DecodeError, Fields, Record};
use osmocore_rs::base::msgb::Msgb;
use osmocore_rs::compat::bsslap::*;
use osmocore_rs::gsm::bsslap::*;
use osmocore_rs::gsm::gsm48::ChannelDescription;

const FIXTURE: &str = include_str!("../compatibility/vectors/bsslap/bsslap_vectors.ndjson");

const LAC: u8 = 0x1e;
const RRLP: u8 = 0x1b;
const TFI: u8 = 0x2c;
const POWER_UP_STARTING_TIME: u8 = 0x2e;

fn pdu(fields: &Fields) -> BsslapPdu {
    BsslapPdu {
        msg_type: fields.message_type,
        cell_id: fields.cell_id.unwrap_or(0),
        ta: fields.timing_advance.unwrap_or(0),
        chan_desc: fields.channel.unwrap_or([0; 3]),
        cause: fields.cause.unwrap_or(0),
    }
}

/// Whether the message is the one with these fields. The preferred API drops spare bits.
fn is_message(message: &Message, fields: &Fields) -> bool {
    let (cell, ta, channel, cause) = match *message {
        Message::TaRequest => (None, None, None, None),
        Message::TaResponse(response) => (
            Some(response.cell_identity),
            Some(response.timing_advance),
            None,
            None,
        ),
        Message::Reject(cause) | Message::Abort(cause) => (None, None, None, Some(cause)),
        Message::Reset(reset) => (
            Some(reset.cell_identity),
            Some(reset.timing_advance),
            Some(reset.channel),
            Some(reset.cause),
        ),
        Message::TaLayer3 { timing_advance } => (None, Some(timing_advance), None, None),
    };
    message.message_type().code() == fields.message_type
        && cell == fields.cell_id
        && ta == fields.timing_advance
        && channel == fields.channel.map(|c| ChannelDescription::from_bytes(&c))
        && cause.map(Cause::octet) == fields.cause
}

#[test]
fn fixture_is_well_formed() {
    bsslap_fixture::check_corruptions(FIXTURE);
}

#[test]
fn names_match_c() {
    let mut count = 0;
    for record in bsslap_fixture::validate(FIXTURE) {
        let Record::Name { message_type, text } = record else {
            continue;
        };
        count += 1;
        assert_eq!(osmo_bsslap_msgt_name(message_type), text);
        let name = MessageType::from_code(message_type).map(MessageType::name);
        assert_eq!(name.is_none(), text.starts_with("unknown"));
        assert!(name.is_none_or(|name| name == text));
    }
    assert_eq!(count, 256);
}

#[test]
fn messages_encode_as_in_c() {
    let (mut unsupported, mut spare_bits) = (0, 0);
    for record in bsslap_fixture::validate(FIXTURE) {
        let Record::Encode { fields, rc, out } = record else {
            continue;
        };
        let mut msg = Msgb::new(64).unwrap();
        msg.put_slice(&[0xa5]).unwrap();
        assert_eq!(osmo_bsslap_enc(&mut msg, &pdu(&fields)), Ok(rc));
        assert_eq!(msg.data()[0], 0xa5);
        assert_eq!(&msg.data()[1..], out);

        if rc < 0 {
            unsupported += 1;
            let error = BsslapError::UnsupportedMessage(fields.message_type);
            assert_eq!(Message::decode(&out), Err(error));
            continue;
        }
        let message = Message::decode(&out).unwrap();
        assert!(is_message(&message, &fields), "{message:?} {fields:?}");
        let mut expected = out;
        // Without hopping, two bits of a Channel Description are spare, and are sent as 0.
        if let Some([_, high, _]) = fields.channel
            && high & 0x10 == 0
            && high & 0x0c != 0
        {
            spare_bits += 1;
            expected[8] &= !0x0c;
        }
        assert_eq!(message.encode(), expected);
    }
    assert_eq!((unsupported, spare_bits), (250, 96));
}

/// The octets of an element without its identifier, from its figure in TS 48.071 clause 5:
/// those before the value, and those of the value.
fn format(iei: u8, rest: &[u8]) -> Option<(usize, usize)> {
    let octet = |i: usize| rest.get(i).copied().map(usize::from);
    Some(match iei {
        0x01 | 0x18 | 0x19 | 0x22 | 0x23 | 0x26 | 0x27 | 0x29 | TFI | 0x30 => (0, 1),
        0x09 | LAC | 0x2d | POWER_UP_STARTING_TIME => (0, 2),
        0x10 => (0, 3),
        0x2a | 0x2b => (0, 4),
        0x25 => (0, 8),
        0x2f => (0, 16),
        0x14 | 0x1c | 0x1d | 0x21 | 0x24 | 0x28 => (1, octet(0)?),
        RRLP => (2, octet(0)? << 8 | octet(1)?),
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

/// What the specification makes of a message: its fields as far as they were read, and C's
/// error, without the text.
fn expected(octets: &[u8]) -> (BsslapPdu, Result<(), OsmoBsslapErr>) {
    let mut pdu = BsslapPdu::default();
    let error = |msg_type, iei, cause| {
        Err(OsmoBsslapErr {
            rc: -22,
            msg_type,
            iei,
            cause,
        })
    };
    let Some((&msg_type, rest)) = octets.split_first() else {
        return (pdu, error(-1, -1, 0));
    };
    pdu.msg_type = msg_type;
    let mandatory: &[u8] = match msg_type {
        1 => return (pdu, Ok(())),
        2 => &[0x09, 0x01],
        10 | 12 => &[0x18],
        11 => &[0x09, 0x01, 0x10, 0x18],
        13 => &[0x01],
        _ => return (pdu, error(msg_type.into(), -1, 0)),
    };
    let elements = match split(rest).0 {
        Some(elements) if !elements.is_empty() => elements,
        _ => return (pdu, error(msg_type.into(), -1, 0)),
    };
    for &iei in mandatory {
        let Some((_, value)) = elements.iter().find(|(found, _)| *found == iei) else {
            return (pdu, error(msg_type.into(), iei.into(), 3));
        };
        match iei {
            0x09 => pdu.cell_id = u16::from_be_bytes([value[0], value[1]]),
            0x01 => pdu.ta = value[0],
            0x10 => pdu.chan_desc = [value[0], value[1], value[2]],
            _ => pdu.cause = value[0],
        }
    }
    (pdu, Ok(()))
}

fn without_text(error: &DecodeError) -> OsmoBsslapErr {
    OsmoBsslapErr {
        rc: error.rc,
        msg_type: error.message_type,
        iei: error.iei,
        cause: error.cause,
    }
}

#[test]
fn messages_decode_as_in_c_except_with_its_wrong_formats() {
    let (mut time_lac_tfi, mut rrlp) = (0, 0);
    for record in bsslap_fixture::validate(FIXTURE) {
        let Record::Decode {
            octets,
            fields,
            error,
            ..
        } = record
        else {
            continue;
        };
        let c = (
            pdu(&fields),
            error.as_ref().map_or(Ok(()), |e| Err(without_text(e))),
        );
        let expected = expected(&octets);
        if c != expected {
            let seen = split(&octets[1..]).1;
            if seen.contains(&RRLP) {
                // LB-101: the length has two octets.
                rrlp += 1;
            } else {
                // LB-100: these have no length.
                let wrong = [LAC, TFI, POWER_UP_STARTING_TIME];
                assert!(seen.iter().any(|iei| wrong.contains(iei)), "{octets:02x?}");
                time_lac_tfi += 1;
            }
        }

        // It clears what was there.
        let mut read = BsslapPdu {
            msg_type: 0x55,
            cell_id: 0x5555,
            ta: 0x55,
            chan_desc: [0x55; 3],
            cause: 0x55,
        };
        let result = osmo_bsslap_dec(&mut read, &octets);
        assert_eq!((read, result), expected, "{octets:02x?}");

        let message = Message::decode(&octets);
        match (message, expected.1) {
            (Ok(message), Ok(())) => {
                let fields = Fields {
                    message_type: read.msg_type,
                    cell_id: fields.cell_id.map(|_| read.cell_id),
                    timing_advance: fields.timing_advance.map(|_| read.ta),
                    channel: fields.channel.map(|_| read.chan_desc),
                    cause: fields.cause.map(|_| read.cause),
                };
                assert!(is_message(&message, &fields), "{octets:02x?}");
            }
            (Err(ours), Err(theirs)) => {
                let element = match ours {
                    BsslapError::Missing(message, element) => {
                        assert_eq!(message.code(), octets[0]);
                        i32::from(element.code())
                    }
                    _ => -1,
                };
                // TD-025: C has another error if there is no element at all.
                if octets.len() == 1 && element != -1 {
                    assert_eq!((theirs.iei, theirs.cause), (-1, 0));
                    assert_eq!(ours.lcs_cause().code(), 3);
                } else {
                    assert_eq!(
                        (theirs.iei, theirs.cause),
                        (element, ours.lcs_cause().code())
                    );
                }
            }
            (message, c) => panic!("{octets:02x?}: {message:?}, {c:?}"),
        }
    }
    assert_eq!((time_lac_tfi, rrlp), (783, 12));
}

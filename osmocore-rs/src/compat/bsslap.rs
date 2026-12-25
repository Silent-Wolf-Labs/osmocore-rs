// SPDX-License-Identifier: GPL-3.0-or-later

//! C's functions from `bsslap.h` for BSSLAP (3GPP TS 48.071).
//!
//! `BsslapPdu` has the fields of every member of C's union, and those of other messages are 0
//! after decoding. The error is C's `struct osmo_bsslap_err` without its text, which is for a
//! log.
//!
//! These C bugs are corrected (`docs/libosmocore-bugs.md`): the Location Area Code, TFI and
//! Power-Up Starting Time have no length octet (LB-100), and the RRLP element has two (LB-101).
//!
//! `msgb_put` aborts in C when a message has no room. `osmo_bsslap_enc` returns an error
//! instead, having written nothing.

use std::borrow::Cow;

use super::gsm0808::value_string;
use crate::base::msgb::{Msgb, MsgbError};
use crate::gsm::bsslap::{BSSLAP_ELEMENTS, ElementId, MessageType};
use crate::gsm::gsm0808::LcsCauseCode;
use crate::gsm::tlv::parse;

const EINVAL: i32 = -22;
const ENOTSUP: i32 = -95;

/// `struct bsslap_pdu`, without the `more_items` that C wants to be false.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BsslapPdu {
    /// `enum bsslap_msgt`.
    pub msg_type: u8,
    /// The cell identity of a TA Response or Reset.
    pub cell_id: u16,
    /// The timing advance of a TA Response, Reset or TA Layer3.
    pub ta: u8,
    /// The octets of `struct gsm48_chan_desc` of a Reset, with its spare bits.
    pub chan_desc: [u8; 3],
    /// `enum bsslap_cause` of a Reject, Reset or Abort. Any octet is sent and read.
    pub cause: u8,
}

/// `struct osmo_bsslap_err`, with -1 for a message type or element that isn't known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OsmoBsslapErr {
    /// What C returns.
    pub rc: i32,
    /// `enum bsslap_msgt`.
    pub msg_type: i32,
    /// `enum bsslap_iei`.
    pub iei: i32,
    /// `enum lcs_cause`.
    pub cause: u8,
}

/// `osmo_bsslap_msgt_name`.
pub fn osmo_bsslap_msgt_name(val: u8) -> Cow<'static, str> {
    value_string(MessageType::from_code(val).map(MessageType::name), val)
}

/// The elements that C reads and writes, in its order, or `None` for other message types.
fn elements(msg_type: u8) -> Option<&'static [ElementId]> {
    use ElementId::*;
    Some(match MessageType::from_code(msg_type)? {
        MessageType::TaRequest => &[],
        MessageType::TaResponse => &[CellIdentity, TimingAdvance],
        MessageType::Reject | MessageType::Abort => &[Cause],
        MessageType::Reset => &[CellIdentity, TimingAdvance, ChannelDescription, Cause],
        MessageType::TaLayer3 => &[TimingAdvance],
        _ => return None,
    })
}

/// `osmo_bsslap_enc`: appends the message and returns its length. For a message type that C
/// doesn't have the result is -95, and the type's octet stays in `msg` (TD-026).
pub fn osmo_bsslap_enc(msg: &mut Msgb, pdu: &BsslapPdu) -> Result<i32, MsgbError> {
    let Some(elements) = elements(pdu.msg_type) else {
        msg.put_slice(&[pdu.msg_type])?;
        return Ok(ENOTSUP);
    };
    let mut out = vec![pdu.msg_type];
    for element in elements {
        out.push(element.code());
        match element {
            ElementId::CellIdentity => out.extend(pdu.cell_id.to_be_bytes()),
            ElementId::TimingAdvance => out.push(pdu.ta),
            ElementId::ChannelDescription => out.extend(pdu.chan_desc),
            _ => out.push(pdu.cause),
        }
    }
    msg.put_slice(&out)?;
    Ok(out.len() as i32)
}

/// `osmo_bsslap_dec`. After an error, `pdu` has the message type and the elements read before
/// the missing one.
///
/// A message without any element fails with the cause "unspecified" and no element, not as one
/// that lacks a mandatory element (TD-025).
pub fn osmo_bsslap_dec(pdu: &mut BsslapPdu, data: &[u8]) -> Result<(), OsmoBsslapErr> {
    *pdu = BsslapPdu::default();
    let error = |msg_type, iei, cause: LcsCauseCode| OsmoBsslapErr {
        rc: EINVAL,
        msg_type,
        iei,
        cause: cause.code(),
    };
    let unspecified = LcsCauseCode::Unspecified;
    let (&msg_type, rest) = data.split_first().ok_or(error(-1, -1, unspecified))?;
    pdu.msg_type = msg_type;
    let msg_type = i32::from(msg_type);
    if pdu.msg_type == MessageType::TaRequest.code() {
        return Ok(());
    }
    let invalid = error(msg_type, -1, unspecified);
    let elements = elements(pdu.msg_type).ok_or(invalid)?;
    let (parsed, count) = parse(&BSSLAP_ELEMENTS, rest, [None, None]).map_err(|_| invalid)?;
    if count == 0 {
        return Err(invalid);
    }
    for element in elements {
        let iei = element.code();
        match (element, parsed.get(iei)) {
            (ElementId::CellIdentity, Some(&[high, low])) => {
                pdu.cell_id = u16::from_be_bytes([high, low]);
            }
            (ElementId::TimingAdvance, Some(&[ta])) => pdu.ta = ta,
            (ElementId::ChannelDescription, Some(&[a, b, c])) => pdu.chan_desc = [a, b, c],
            (ElementId::Cause, Some(&[cause])) => pdu.cause = cause,
            _ => return Err(error(msg_type, iei.into(), LcsCauseCode::DataMissing)),
        }
    }
    Ok(())
}

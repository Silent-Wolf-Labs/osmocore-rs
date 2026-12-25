// SPDX-License-Identifier: GPL-3.0-or-later

//! C's functions from `bssmap_le.h` for BSSMAP-LE (3GPP TS 49.031), and for the two elements it
//! shares with BSSMAP: the Location Type and the LCS Cause.
//!
//! `BssmapLePdu` has the fields of every member of C's union, and those of other messages are
//! empty after decoding. Errors are C's without their text, which is for a log. The decoders of
//! the two elements return only 0 or -22.
//!
//! These C bugs are corrected (`docs/libosmocore-bugs.md`): a Location Type that's an error is
//! cleared (LB-096), additional octets in an element are ignored (LB-097), and the positioning
//! methods with GANSS are known (LB-098). `osmo_bssap_le_dec` says which others are.
//!
//! `msgb_put` aborts in C when a message has no room. The encoders return an error instead,
//! having written nothing.

use std::borrow::Cow;

use super::bsslap::osmo_bsslap_msgt_name;
use super::bsslap::{BsslapPdu, OsmoBsslapErr, osmo_bsslap_dec, osmo_bsslap_enc};
use super::gad::{self, GAD_RAW_SIZE, GadRaw, OsmoGadErr, osmo_gad_raw_read, osmo_gad_raw_write};
use super::gsm48::{
    GSM48_MID_MAX_SIZE, OsmoMobileIdentity, osmo_mobile_identity_decode,
    osmo_mobile_identity_encode_buf,
};
use super::gsm0808::{
    Gsm0808CellId, gsm0808_dec_cell_id, gsm0808_enc_cause, gsm0808_enc_cell_id, gsm0808_get_cause,
    value_string,
};
use crate::base::msgb::{Msgb, MsgbError};
use crate::gsm::bssmap_le::{
    ApduProtocol, BSSMAP_LE_ELEMENTS, DISCRIMINATOR, ElementId, IMEI, IMSI, MessageType, with_type,
};
use crate::gsm::gsm0808::{LcsCauseCode, LcsClientCode, LocationType};
use crate::gsm::tlv::{TlvError, TlvParsed, parse};

const EINVAL: i32 = -22;

/// `struct bssmap_le_location_type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BssmapLeLocationType {
    /// `enum bssmap_le_location_information`.
    pub location_information: u8,
    /// `enum bssmap_le_positioning_method`.
    pub positioning_method: u8,
}

/// `struct lcs_cause_ie`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LcsCauseIe {
    /// Whether there's a cause. Only [`gsm0808_create_perform_location_response`] looks at it.
    ///
    /// [`gsm0808_create_perform_location_response`]: crate::compat::gsm0808::gsm0808_create_perform_location_response
    pub present: bool,
    /// `enum lcs_cause`.
    pub cause_val: u8,
    /// The diagnostic, for `diag_val` and `diag_val_present`.
    pub diag_val: Option<u8>,
}

/// `osmo_bssmap_le_ie_enc_location_type`: the octets appended, with the identifier and length.
/// Any location information and method are written (TD-024).
pub fn osmo_bssmap_le_ie_enc_location_type(
    msg: &mut Msgb,
    location_type: &BssmapLeLocationType,
) -> Result<u8, TlvError> {
    let value = [
        location_type.location_information,
        location_type.positioning_method,
    ];
    let len = match location_type.location_information {
        1 | 2 => 2,
        _ => 1,
    };
    msg.put_tlv(ElementId::LocationType.code(), &value[..len])?;
    Ok(2 + len as u8)
}

/// `osmo_bssmap_le_ie_dec_location_type`. After an error, `lt` has only zeros.
pub fn osmo_bssmap_le_ie_dec_location_type(lt: &mut BssmapLeLocationType, elem: &[u8]) -> i32 {
    *lt = BssmapLeLocationType::default();
    match LocationType::decode(elem) {
        Ok(LocationType::CurrentLocation) => {}
        Ok(LocationType::AssistanceData(method)) => {
            (lt.location_information, lt.positioning_method) = (1, method.code());
        }
        Ok(LocationType::DecipheringKeys(method)) => {
            (lt.location_information, lt.positioning_method) = (2, method.code());
        }
        Err(_) => return EINVAL,
    }
    0
}

/// `osmo_lcs_cause_enc`: the octets appended, without an identifier or length. A diagnostic is
/// written only for a position method failure (TD-024).
pub fn osmo_lcs_cause_enc(msg: &mut Msgb, lcs_cause: &LcsCauseIe) -> Result<i32, MsgbError> {
    let value = lcs_cause_value(lcs_cause);
    msg.put_slice(&value)?;
    Ok(value.len() as i32)
}

pub(super) fn lcs_cause_value(lcs_cause: &LcsCauseIe) -> Vec<u8> {
    let failure = lcs_cause.cause_val == LcsCauseCode::PositionMethodFailure.code();
    let diagnostic = lcs_cause.diag_val.filter(|_| failure);
    [lcs_cause.cause_val]
        .into_iter()
        .chain(diagnostic)
        .collect()
}

/// `osmo_lcs_cause_dec`. The second octet is a diagnostic for any cause.
pub fn osmo_lcs_cause_dec(lcs_cause: &mut LcsCauseIe, data: &[u8]) -> i32 {
    *lcs_cause = LcsCauseIe::default();
    let Some((cause, rest)) = data.split_first() else {
        return EINVAL;
    };
    *lcs_cause = LcsCauseIe {
        present: true,
        cause_val: *cause,
        diag_val: rest.first().copied(),
    };
    0
}

/// `struct bssmap_le_perform_loc_req`, without the `more_items` that C wants to be true for a
/// priority or quality of service. An option is C's `..._present` with its value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BssmapLePerformLocReq {
    pub location_type: BssmapLeLocationType,
    pub cell_id: Gsm0808CellId,
    /// `enum bssmap_le_lcs_client_type`. Any octet is sent.
    pub lcs_client_type: Option<u8>,
    /// Sent only if it's an IMSI (TD-030).
    pub imsi: OsmoMobileIdentity,
    /// Sent only if it's an IMEI (TD-030).
    pub imei: OsmoMobileIdentity,
    pub apdu: Option<BsslapPdu>,
    pub lcs_priority: Option<u8>,
    /// The octets of `struct osmo_bssmap_le_lcs_qos`.
    pub lcs_qos: Option<[u8; 4]>,
}

/// `struct bssmap_le_perform_loc_resp`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BssmapLePerformLocResp {
    pub location_estimate: Option<GadRaw>,
    pub lcs_cause: LcsCauseIe,
}

/// `struct bssmap_le_pdu`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BssmapLePdu {
    /// `enum bssmap_le_msgt`.
    pub msg_type: u8,
    /// `enum gsm0808_cause` of a Reset, with both octets of a national cause to encode.
    pub reset: u16,
    pub perform_loc_req: BssmapLePerformLocReq,
    pub perform_loc_resp: BssmapLePerformLocResp,
    /// The cause of a Perform Location Abort. It's sent also if it isn't `present`.
    pub perform_loc_abort: LcsCauseIe,
    /// The APDU of `struct bssmap_le_conn_oriented_info`.
    pub conn_oriented_info: BsslapPdu,
}

/// `struct bssap_le_pdu`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BssapLePdu {
    /// `enum bssap_le_msg_discr`, 0 for BSSMAP-LE.
    pub discr: u8,
    pub bssmap_le: BssmapLePdu,
}

/// `struct osmo_bssmap_le_err`, with -1 for a message type or element that isn't known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsmoBssmapLeErr {
    /// What C returns.
    pub rc: i32,
    /// `enum bssmap_le_msgt`.
    pub msg_type: i32,
    /// `enum bssmap_le_iei`.
    pub iei: i32,
    /// `enum lcs_cause`.
    pub cause: u8,
    /// Why the BSSLAP message wasn't read.
    pub bsslap_err: Option<OsmoBsslapErr>,
    /// Why the area wasn't read.
    pub gad_err: Option<OsmoGadErr>,
}

/// `struct osmo_bssap_le_err`, without the `dtap_err` that C doesn't use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsmoBssapLeErr {
    /// What C returns.
    pub rc: i32,
    /// The error in the BSSMAP-LE message, or `None` for one in the header.
    pub bssmap_le_err: Option<OsmoBssmapLeErr>,
}

/// `osmo_bssmap_le_msgt_name`, with C's spelling (TD-028).
pub fn osmo_bssmap_le_msgt_name(val: u8) -> Cow<'static, str> {
    let name = match MessageType::from_code(val) {
        Some(MessageType::ConnectionOrientedInformation) => Some("CONNECTION ORIENTED INFORMATON"),
        Some(MessageType::PerformLocationInformation) => Some("PERFORM LOCATION INFO"),
        known => known.map(MessageType::name),
    };
    value_string(name, val)
}

/// `osmo_bssmap_le_msgt`: the message type of a BSSAP-LE message, or -1 if it's too short or
/// isn't of BSSMAP-LE. C can't be given a length over 255 (TD-029).
pub fn osmo_bssmap_le_msgt(data: &[u8]) -> i32 {
    match data {
        [DISCRIMINATOR, _, msg_type, ..] => (*msg_type).into(),
        _ => -1,
    }
}

/// `osmo_bssap_le_pdu_to_str_buf` and `osmo_bssap_le_pdu_to_str_c`: the names of the messages.
pub fn osmo_bssap_le_pdu_to_str(bssap_le: &BssapLePdu) -> String {
    let pdu = &bssap_le.bssmap_le;
    if bssap_le.discr != DISCRIMINATOR {
        return format!("BSSAP-LE discr {} not implemented", bssap_le.discr);
    }
    let apdu = match MessageType::from_code(pdu.msg_type) {
        Some(MessageType::PerformLocationRequest) => pdu.perform_loc_req.apdu.as_ref(),
        Some(MessageType::ConnectionOrientedInformation) => Some(&pdu.conn_oriented_info),
        _ => None,
    };
    let name = format!("BSSMAP-LE {}", osmo_bssmap_le_msgt_name(pdu.msg_type));
    match apdu {
        Some(apdu) => format!(
            "{name} with BSSLAP {}",
            osmo_bsslap_msgt_name(apdu.msg_type)
        ),
        None => name,
    }
}

/// `osmo_bssap_le_enc`: a message with C's 512 octets of headroom before the header, and the L2
/// header at it. `None` where C returns a null pointer: for another discriminator, a message
/// type that C doesn't have, a BSSLAP message, identity or area that can't be encoded, and for a
/// kind of cell that C aborts for.
///
/// Other values aren't checked (TD-030).
pub fn osmo_bssap_le_enc(pdu: &BssapLePdu) -> Option<Msgb> {
    if pdu.discr != DISCRIMINATOR {
        return None;
    }
    let mut msg = Msgb::with_headroom(1024, 512).ok()?;
    let bssmap_le = &pdu.bssmap_le;
    msg.put_slice(&[bssmap_le.msg_type]).ok()?;
    match MessageType::from_code(bssmap_le.msg_type)? {
        MessageType::Reset => {
            gsm0808_enc_cause(&mut msg, bssmap_le.reset).ok()?;
        }
        MessageType::ResetAcknowledge => {}
        MessageType::PerformLocationRequest => {
            put_request(&mut msg, &bssmap_le.perform_loc_req)?;
        }
        MessageType::PerformLocationResponse => {
            let response = &bssmap_le.perform_loc_resp;
            if let Some(estimate) = &response.location_estimate {
                let mut value = Msgb::new(GAD_RAW_SIZE).ok()?;
                if osmo_gad_raw_write(&mut value, estimate).ok()? < 0 {
                    return None;
                }
                put(&mut msg, ElementId::GeographicLocation, value.data())?;
            }
            if response.lcs_cause.present {
                let cause = lcs_cause_value(&response.lcs_cause);
                put(&mut msg, ElementId::LcsCause, &cause)?;
            }
        }
        MessageType::PerformLocationAbort => {
            let cause = lcs_cause_value(&bssmap_le.perform_loc_abort);
            put(&mut msg, ElementId::LcsCause, &cause)?;
        }
        MessageType::ConnectionOrientedInformation => {
            put_apdu(&mut msg, &bssmap_le.conn_oriented_info)?;
        }
        _ => return None,
    }
    let len = u8::try_from(msg.data().len()).ok()?;
    msg.push(2).ok()?;
    msg.data_mut()[..2].copy_from_slice(&[DISCRIMINATOR, len]);
    let offset = msg.data_offset();
    msg.set_layer_offset(2, Some(offset)).ok()?;
    Some(msg)
}

fn put(msg: &mut Msgb, element: ElementId, value: &[u8]) -> Option<()> {
    msg.put_tlv(element.code(), value).ok()
}

fn put_request(msg: &mut Msgb, params: &BssmapLePerformLocReq) -> Option<()> {
    osmo_bssmap_le_ie_enc_location_type(msg, &params.location_type).ok()?;
    gsm0808_enc_cell_id(msg, &params.cell_id).ok()?;
    if let Some(client_type) = params.lcs_client_type {
        put(msg, ElementId::LcsClientType, &[client_type])?;
    }
    if let Some(priority) = params.lcs_priority {
        put(msg, ElementId::LcsPriority, &[priority])?;
    }
    if let Some(qos) = &params.lcs_qos {
        put(msg, ElementId::LcsQos, qos)?;
    }
    if let Some(apdu) = &params.apdu {
        put_apdu(msg, apdu)?;
    }
    let identities = [
        (ElementId::Imsi, IMSI, &params.imsi),
        (ElementId::Imei, IMEI, &params.imei),
    ];
    for (element, mi_type, identity) in identities {
        if identity.mi_type == mi_type {
            let mut value = [0; GSM48_MID_MAX_SIZE];
            let len = osmo_mobile_identity_encode_buf(Some(&mut value), Some(identity), false);
            put(msg, element, &value[..usize::try_from(len).ok()?])?;
        }
    }
    Some(())
}

fn put_apdu(msg: &mut Msgb, apdu: &BsslapPdu) -> Option<()> {
    let mut value = Msgb::new(16).ok()?;
    value.put_slice(&[ApduProtocol::Bsslap.code()]).ok()?;
    if osmo_bsslap_enc(&mut value, apdu).ok()? <= 0 {
        return None;
    }
    msg.put_tl16v(ElementId::Apdu.code(), value.data()).ok()
}

/// `osmo_bssap_le_dec`: reads the message at the L2 header of `msg`. After an error, `pdu` has
/// the message type and the elements before the wrong or missing one.
///
/// A message that ends before the length in its header is an error, and octets after that
/// length are ignored.
///
/// These C bugs are corrected (`docs/libosmocore-bugs.md`): a wrong cause of a Reset is an
/// error (LB-103), and the error has the one of the BSSMAP-LE message (LB-104). The type inside
/// an IMSI or IMEI is ignored (LB-105), as is the spare bit of an APDU's protocol (LB-107), and
/// the multilateration elements without a length octet are read without one (LB-106).
///
/// An LCS Client Type with a reserved value is an error (TD-027).
pub fn osmo_bssap_le_dec(pdu: &mut BssapLePdu, msg: &Msgb) -> Result<(), OsmoBssapLeErr> {
    *pdu = BssapLePdu::default();
    let header = Err(OsmoBssapLeErr {
        rc: EINVAL,
        bssmap_le_err: None,
    });
    let octets = msg
        .l2()
        .and_then(|offset| msg.data().get(offset.checked_sub(msg.data_offset())?..));
    let Some([DISCRIMINATOR, length, rest @ ..]) = octets else {
        return header;
    };
    let Some(message) = rest.get(..usize::from(*length)) else {
        return header;
    };
    decode(&mut pdu.bssmap_le, message).map_err(|error| OsmoBssapLeErr {
        rc: error.rc,
        bssmap_le_err: Some(error),
    })
}

fn decode(pdu: &mut BssmapLePdu, data: &[u8]) -> Result<(), OsmoBssmapLeErr> {
    let Some((&msg_type, rest)) = data.split_first() else {
        return Err(invalid(-1, -1));
    };
    pdu.msg_type = msg_type;
    let unsupported = || invalid(msg_type.into(), -1);
    let (parsed, _) = parse(&BSSMAP_LE_ELEMENTS, rest, [None, None]).map_err(|_| unsupported())?;
    let elements = Elements { msg_type, parsed };
    match MessageType::from_code(msg_type) {
        Some(MessageType::Reset) => elements.mandatory(ElementId::Cause, |_, error| {
            let cause = gsm0808_get_cause(&elements.parsed);
            pdu.reset = u16::try_from(cause).map_err(|_| error)?;
            Ok(())
        }),
        Some(MessageType::ResetAcknowledge) => Ok(()),
        Some(MessageType::PerformLocationRequest) => elements.request(&mut pdu.perform_loc_req),
        Some(MessageType::PerformLocationResponse) => {
            let response = &mut pdu.perform_loc_resp;
            elements.optional(ElementId::GeographicLocation, |value, error| {
                response.location_estimate =
                    Some(estimate(value).map_err(|gad_err| OsmoBssmapLeErr {
                        rc: gad_err.rc,
                        gad_err: Some(gad_err),
                        ..error
                    })?);
                Ok(())
            })?;
            elements.optional(ElementId::LcsCause, |value, error| {
                checked(osmo_lcs_cause_dec(&mut response.lcs_cause, value), error)
            })
        }
        Some(MessageType::PerformLocationAbort) => elements
            .mandatory(ElementId::LcsCause, |value, error| {
                checked(osmo_lcs_cause_dec(&mut pdu.perform_loc_abort, value), error)
            }),
        Some(MessageType::ConnectionOrientedInformation) => elements
            .mandatory(ElementId::Apdu, |value, error| {
                decode_apdu(&mut pdu.conn_oriented_info, value, error)
            }),
        _ => Err(unsupported()),
    }
}

fn invalid(msg_type: i32, iei: i32) -> OsmoBssmapLeErr {
    OsmoBssmapLeErr {
        rc: EINVAL,
        msg_type,
        iei,
        cause: LcsCauseCode::Unspecified.code(),
        bsslap_err: None,
        gad_err: None,
    }
}

/// `error` for a negative status code.
fn checked(rc: i32, error: OsmoBssmapLeErr) -> Result<(), OsmoBssmapLeErr> {
    if rc < 0 { Err(error) } else { Ok(()) }
}

/// The area without additional octets.
fn estimate(value: &[u8]) -> Result<GadRaw, OsmoGadErr> {
    let len = value.first().and_then(|first| gad::raw_len(*first).ok());
    let mut estimate = [0; GAD_RAW_SIZE];
    let value = len.and_then(|len| value.get(..len)).unwrap_or(value);
    osmo_gad_raw_read(&mut estimate, value)?;
    Ok(estimate)
}

fn decode_apdu(
    apdu: &mut BsslapPdu,
    value: &[u8],
    error: OsmoBssmapLeErr,
) -> Result<(), OsmoBssmapLeErr> {
    match value.split_first() {
        Some((protocol, message)) if protocol & 0x7f == ApduProtocol::Bsslap.code() => {
            osmo_bsslap_dec(apdu, message).map_err(|bsslap_err| OsmoBssmapLeErr {
                rc: bsslap_err.rc,
                bsslap_err: Some(bsslap_err),
                ..error
            })
        }
        _ => Err(error),
    }
}

/// The elements of a message that is being decoded.
struct Elements<'a> {
    msg_type: u8,
    parsed: TlvParsed<'a>,
}

impl Elements<'_> {
    /// Calls `decode` with the element's value, if it's there, and the error for a wrong one.
    fn optional(
        &self,
        element: ElementId,
        decode: impl FnOnce(&[u8], OsmoBssmapLeErr) -> Result<(), OsmoBssmapLeErr>,
    ) -> Result<(), OsmoBssmapLeErr> {
        let error = invalid(self.msg_type.into(), element.code().into());
        match self.parsed.get(element.code()) {
            Some(value) => decode(value, error),
            None => Ok(()),
        }
    }

    fn mandatory(
        &self,
        element: ElementId,
        decode: impl FnOnce(&[u8], OsmoBssmapLeErr) -> Result<(), OsmoBssmapLeErr>,
    ) -> Result<(), OsmoBssmapLeErr> {
        if !self.parsed.is_present(element.code()) {
            return Err(OsmoBssmapLeErr {
                cause: LcsCauseCode::DataMissing.code(),
                ..invalid(self.msg_type.into(), element.code().into())
            });
        }
        self.optional(element, decode)
    }

    fn request(&self, params: &mut BssmapLePerformLocReq) -> Result<(), OsmoBssmapLeErr> {
        self.mandatory(ElementId::LocationType, |value, error| {
            let rc = osmo_bssmap_le_ie_dec_location_type(&mut params.location_type, value);
            checked(rc, error)
        })?;
        self.mandatory(ElementId::CellIdentifier, |value, error| {
            checked(gsm0808_dec_cell_id(&mut params.cell_id, value), error)
        })?;
        self.optional(ElementId::LcsClientType, |value, error| {
            let client = value.first().copied();
            params.lcs_client_type = client.filter(|c| LcsClientCode::from_code(*c).is_some());
            params.lcs_client_type.map(|_| ()).ok_or(error)
        })?;
        self.optional(ElementId::LcsPriority, |value, error| {
            params.lcs_priority = value.first().copied();
            params.lcs_priority.map(|_| ()).ok_or(error)
        })?;
        self.optional(ElementId::LcsQos, |value, error| {
            params.lcs_qos = value.first_chunk().copied();
            params.lcs_qos.map(|_| ()).ok_or(error)
        })?;
        self.optional(ElementId::Apdu, |value, error| {
            let mut apdu = BsslapPdu::default();
            decode_apdu(&mut apdu, value, error)?;
            params.apdu = Some(apdu);
            Ok(())
        })?;
        let identities = [
            (ElementId::Imsi, IMSI, &mut params.imsi),
            (ElementId::Imei, IMEI, &mut params.imei),
        ];
        for (element, mi_type, identity) in identities {
            self.optional(element, |value, error| {
                let value = with_type(value, mi_type);
                let rc = osmo_mobile_identity_decode(identity, Some(&value), false);
                checked(rc, error)
            })?;
        }
        Ok(())
    }
}

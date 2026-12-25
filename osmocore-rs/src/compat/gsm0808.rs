// SPDX-License-Identifier: GPL-3.0-or-later

//! C's BSSMAP helpers from `gsm0808.h`, `gsm0808_utils.h` and `protocol/gsm_08_08.h`: names
//! of any octet, causes as integers with C's status codes, and cell identifiers and the
//! elements that describe a channel in C's structs, and the builders of messages.
//!
//! The C bugs in these are corrected (LB-055 to LB-059, LB-061 to LB-067 and
//! LB-069 to LB-094 in `docs/libosmocore-bugs.md`): the definition tables have the formats
//! TS 48.008 gives, `gsm0808_get_cause` ignores octets after a cause and refuses a cut-off
//! one, and a message name is spelled right.
//! `gsm0808_get_cause` still returns a national cause without its class (TD-011).
//!
//! For cell identifiers: an element too long for its length octet is an error, list segments
//! have the layout TS 48.008 gives them or are refused where C's structs can't hold it, a SAC
//! and a RAC count when cells are compared, and octets after a single cell are ignored.
//!
//! The functions for channels and the message builders say which bugs they correct (LB-069 to
//! LB-094).
//!
//! `msgb_put` aborts in C when a message has no room. The encoders return an error instead,
//! having written nothing.

use std::borrow::Cow;

use crate::base::msgb::Msgb;
use crate::gsm::gsm0808::{
    BSSMAP_ELEMENTS, BssapType, Cause, CauseClass, CauseCode, CauseError,
    ChosenEncryptionAlgorithm, DlciSapi, ElementId, ErrorBit, ErrorOctet, LclsBssStatus,
    LclsConfiguration, LclsConnectionStatusControl, MessageType, PermittedSpeech, SpeechCodecType,
};
use crate::gsm::tlv::{TlvDefinition, TlvError, TlvParsed};

mod cell_id;
mod channel;
mod group_call;
mod handover;
mod location;
mod message;

pub use cell_id::*;
pub use channel::*;
pub use group_call::*;
pub use handover::*;
pub use location::*;
pub use message::*;

/// `gsm0808_old_bss_to_new_bss_info_att_tlvdef`.
pub use crate::gsm::gsm0808::FIELD_ELEMENTS as GSM0808_OLD_BSS_TO_NEW_BSS_INFO_ATT_TLVDEF;

const EINVAL: i32 = -22;
const EBADMSG: i32 = -74;

/// The value C's LCLS enums have for an absent element.
const LCLS_NA: u8 = 0xff;
const LCLS_NA_NAME: &str = "Not available";

/// `gsm0808_att_tlvdef`: the formats of the BSSMAP information elements.
pub fn gsm0808_att_tlvdef() -> &'static TlvDefinition {
    &BSSMAP_ELEMENTS
}

/// The name, or `unknown 0x..` as `get_value_string` has it.
pub(super) fn value_string(name: Option<&'static str>, value: u8) -> Cow<'static, str> {
    name.map_or_else(|| Cow::Owned(format!("unknown 0x{value:x}")), Cow::Borrowed)
}

/// `gsm0808_bssap_name`.
pub fn gsm0808_bssap_name(msg_type: u8) -> Cow<'static, str> {
    value_string(
        BssapType::from_code(msg_type).map(BssapType::name),
        msg_type,
    )
}

/// `gsm0808_bssmap_name`. C doesn't know the MS registration enquiry messages.
pub fn gsm0808_bssmap_name(msg_type: u8) -> Cow<'static, str> {
    let name = match MessageType::from_code(msg_type) {
        Some(MessageType::MsRegistrationEnquiry | MessageType::MsRegistrationEnquiryResponse) => {
            None
        }
        known => known.map(MessageType::name),
    };
    value_string(name, msg_type)
}

/// `gsm0808_cause_name`.
pub fn gsm0808_cause_name(cause: u8) -> Cow<'static, str> {
    value_string(CauseCode::from_code(cause).map(CauseCode::name), cause)
}

/// `gsm0808_cause_class_name`.
pub fn gsm0808_cause_class_name(class: u8) -> Cow<'static, str> {
    value_string(CauseClass::from_code(class).map(CauseClass::name), class)
}

/// `gsm0406_dlci_sapi_name`.
pub fn gsm0406_dlci_sapi_name(sapi: u8) -> Cow<'static, str> {
    value_string(DlciSapi::from_code(sapi).map(DlciSapi::name), sapi)
}

/// `gsm0808_lcls_config_name`.
pub fn gsm0808_lcls_config_name(config: u8) -> Cow<'static, str> {
    let name = LclsConfiguration::from_code(config).map(LclsConfiguration::name);
    value_string(name.or((config == LCLS_NA).then_some(LCLS_NA_NAME)), config)
}

/// `gsm0808_lcls_control_name`.
pub fn gsm0808_lcls_control_name(control: u8) -> Cow<'static, str> {
    let name =
        LclsConnectionStatusControl::from_code(control).map(LclsConnectionStatusControl::name);
    value_string(
        name.or((control == LCLS_NA).then_some(LCLS_NA_NAME)),
        control,
    )
}

/// `gsm0808_lcls_status_name`.
pub fn gsm0808_lcls_status_name(status: u8) -> Cow<'static, str> {
    let name = LclsBssStatus::from_code(status).map(LclsBssStatus::name);
    value_string(name.or((status == LCLS_NA).then_some(LCLS_NA_NAME)), status)
}

/// `gsm0808_speech_codec_type_name`, which also names the extension code 0xf.
pub fn gsm0808_speech_codec_type_name(codec_type: u8) -> Cow<'static, str> {
    let name = SpeechCodecType::from_code(codec_type).map(SpeechCodecType::name);
    value_string(
        name.or((codec_type == 0x0f).then_some("Codec Extension")),
        codec_type,
    )
}

/// `gsm0808_permitted_speech_name`.
pub fn gsm0808_permitted_speech_name(speech: u8) -> Cow<'static, str> {
    value_string(
        PermittedSpeech::from_code(speech).map(PermittedSpeech::name),
        speech,
    )
}

/// `get_value_string` with `gsm0808_chosen_enc_alg_names`.
pub fn gsm0808_chosen_enc_alg_name(algorithm: u8) -> Cow<'static, str> {
    let name = ChosenEncryptionAlgorithm::from_code(algorithm).map(ChosenEncryptionAlgorithm::name);
    value_string(name, algorithm)
}

/// `gsm0808_diagnostics_octet_location_str`.
pub fn gsm0808_diagnostics_octet_location_str(pointer: u8) -> String {
    ErrorOctet(pointer).to_string()
}

/// `gsm0808_diagnostics_bit_location_str`.
pub fn gsm0808_diagnostics_bit_location_str(bit_pointer: u8) -> String {
    ErrorBit(bit_pointer).to_string()
}

/// `gsm0808_cause_class`: bits 7 to 5 of a cause's first octet.
pub const fn gsm0808_cause_class(cause: u8) -> u8 {
    cause >> 4 & 7
}

/// `gsm0808_cause_ext`: whether `cause` is the first octet of a national cause.
pub const fn gsm0808_cause_ext(cause: u8) -> bool {
    cause & 0x8f == 0x80
}

/// `gsm0808_enc_cause`: appends a Cause element and returns the bytes added. `cause` holds
/// both octets of a national cause. Otherwise only its low octet is written, and nothing
/// checks that it's a one-octet cause.
pub fn gsm0808_enc_cause(msg: &mut Msgb, cause: u16) -> Result<u8, TlvError> {
    let octets = cause.to_be_bytes();
    let value = if gsm0808_cause_ext(octets[0]) {
        &octets[..]
    } else {
        &octets[1..]
    };
    msg.put_tlv(ElementId::Cause.code(), value)?;
    Ok(2 + value.len() as u8)
}

/// `gsm0808_get_cause`: the octet of a one-octet cause, or the second octet of a national
/// one. Returns -74 for a missing or cut-off cause and -22 for a reserved first octet.
pub fn gsm0808_get_cause(tp: &TlvParsed<'_>) -> i32 {
    match Cause::decode(tp.get(ElementId::Cause.code()).unwrap_or_default()) {
        Ok(cause) => i32::from(cause.octet().or(cause.national_octet()).unwrap_or_default()),
        Err(CauseError::Truncated) => EBADMSG,
        Err(CauseError::Reserved(_)) => EINVAL,
    }
}

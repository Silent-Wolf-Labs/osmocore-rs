// SPDX-License-Identifier: GPL-3.0-or-later

//! C's builders of the handover messages, with the same headroom, L3 header and `None` as
//! those of the [connection messages](super::gsm0808_create_ass2).
//!
//! In the structs, an option stands for a value and its `*_present` flag or for a pointer,
//! and an empty vector for a length of 0. `more_items` isn't there: every field counts.

use std::fmt;
use std::net::SocketAddr;

use super::message::{
    finish, plain, put_address, put_call_id, put_codec, put_codecs, put_octet, put_unchecked_imsi,
    start, with_cause,
};
use super::{
    CELL_IDENT_NO_CELL, Gsm0808CellId, Gsm0808CellIdList2, Gsm0808ChannelType, Gsm0808EncryptInfo,
    Gsm0808SpeechCodec, gsm0808_enc_cause, gsm0808_enc_cell_id, gsm0808_enc_cell_id_list2,
    gsm0808_enc_channel_type, gsm0808_enc_encrypt_info, gsm0808_enc_kc128,
};
use crate::base::msgb::Msgb;
use crate::compat::gsm48::{CLASSMARK3_MAXLEN, OsmoGsm48Classmark};
use crate::compat::gsm23003::{OsmoPlmnId, osmo_plmn_to_bcd};
use crate::gsm::gsm0808::{ElementId, ExtraInformation, FieldElementId, MessageType};

/// The `extra_information` of [`Gsm0808OldBssToNewBssInfo`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808ExtraInformation {
    /// Pre-emption is recommended.
    pub prec: bool,
    /// A location procedure was interrupted.
    pub lcs: bool,
    /// The mobile station doesn't support handover to UMTS.
    pub ue_prob: bool,
}

/// The `current_channel_type_2` of [`Gsm0808OldBssToNewBssInfo`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808CurrentChannelType2 {
    /// The octet with the channel mode.
    pub mode: u8,
    /// The octet with the channel field.
    pub field: u8,
}

/// `struct gsm0808_old_bss_to_new_bss_info`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808OldBssToNewBssInfo {
    /// The flags.
    pub extra_information: Option<Gsm0808ExtraInformation>,
    /// The channel in use.
    pub current_channel_type_2: Option<Gsm0808CurrentChannelType2>,
    /// The LTE network to go back to.
    pub last_eutran_plmn_id: Option<OsmoPlmnId>,
}

fn put_old_bss_to_new_bss_info(msg: &mut Msgb, info: &Gsm0808OldBssToNewBssInfo) -> Option<()> {
    let mut value = Vec::new();
    if let Some(extra) = info.extra_information {
        let flags = ExtraInformation {
            preemption: extra.prec,
            location: extra.lcs,
            no_umts_handover: extra.ue_prob,
        };
        value.extend([FieldElementId::ExtraInformation.code(), 1, flags.encode()]);
    }
    if let Some(channel) = info.current_channel_type_2 {
        let id = FieldElementId::CurrentChannelType2.code();
        value.extend([id, 2, channel.mode, channel.field]);
    }
    if let Some(plmn) = &info.last_eutran_plmn_id {
        let mut bcd = [0; 3];
        osmo_plmn_to_bcd(&mut bcd, plmn);
        value.push(FieldElementId::LastUsedEutranPlmnId.code());
        value.extend(bcd);
    }
    put_value(msg, ElementId::OldBssToNewBssInformation, &value)
}

fn put_value(msg: &mut Msgb, id: ElementId, value: &[u8]) -> Option<()> {
    msg.put_tlv(id.code(), value).ok()
}

/// Appends a one-octet element, if there's a value.
fn put_option(msg: &mut Msgb, id: ElementId, octet: Option<u8>) -> Option<()> {
    octet.map_or(Some(()), |octet| put_octet(msg, id, octet))
}

/// The octet unless it's 0, which C has for an element to leave out.
fn nonzero(octet: u8) -> Option<u8> {
    (octet != 0).then_some(octet)
}

/// `struct gsm0808_handover_required`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808HandoverRequired {
    /// As for [`gsm0808_enc_cause`].
    pub cause: u16,
    /// The cells to hand over to.
    pub cil: Gsm0808CellIdList2,
    /// The octet of the Current Channel Type 1.
    pub current_channel_type_1: Option<u8>,
    /// The speech version in use.
    pub speech_version_used: Option<u8>,
    /// What the new BSS should know.
    pub old_bss_to_new_bss_info: Option<Gsm0808OldBssToNewBssInfo>,
}

/// `gsm0808_create_handover_required`.
pub fn gsm0808_create_handover_required(params: &Gsm0808HandoverRequired) -> Option<Msgb> {
    let mut msg = start(MessageType::HandoverRequired)?;
    gsm0808_enc_cause(&mut msg, params.cause).ok()?;
    gsm0808_enc_cell_id_list2(&mut msg, &params.cil).ok()?;
    put_option(
        &mut msg,
        ElementId::CurrentChannelType1,
        params.current_channel_type_1,
    )?;
    put_option(
        &mut msg,
        ElementId::SpeechVersion,
        params.speech_version_used,
    )?;
    if let Some(info) = &params.old_bss_to_new_bss_info {
        put_old_bss_to_new_bss_info(&mut msg, info)?;
    }
    finish(msg)
}

/// `struct gsm0808_handover_required_reject`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808HandoverRequiredReject {
    /// As for [`gsm0808_enc_cause`].
    pub cause: u16,
}

/// `gsm0808_create_handover_required_reject`.
pub fn gsm0808_create_handover_required_reject(
    params: &Gsm0808HandoverRequiredReject,
) -> Option<Msgb> {
    with_cause(MessageType::HandoverRequiredReject, params.cause)
}

/// `struct gsm0808_handover_request`. Its `Debug` output doesn't show the keys.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Gsm0808HandoverRequest {
    /// The channel.
    pub channel_type: Gsm0808ChannelType,
    /// The algorithms and the key.
    pub encryption_information: Gsm0808EncryptInfo,
    /// The classmarks. Classmark 1 counts only without Classmark 2.
    pub classmark_information: OsmoGsm48Classmark,
    /// The cell the mobile station is in.
    pub cell_identifier_serving: Gsm0808CellId,
    /// The cell to hand over to.
    pub cell_identifier_target: Gsm0808CellId,
    /// As for [`gsm0808_enc_cause`].
    pub cause: u16,
    /// The octet of the Current Channel Type 1.
    pub current_channel_type_1: Option<u8>,
    /// The speech version in use, or 0.
    pub speech_version_used: u8,
    /// The encryption algorithm in use, or 0.
    pub chosen_encryption_algorithm_serving: u8,
    /// What the new BSS should know, unless `old_bss_to_new_bss_info_raw` has it.
    pub old_bss_to_new_bss_info: Option<Gsm0808OldBssToNewBssInfo>,
    /// The value of that element as it came in the HANDOVER REQUIRED.
    pub old_bss_to_new_bss_info_raw: Vec<u8>,
    /// The subscriber.
    pub imsi: Option<Vec<u8>>,
    /// Where the MSC receives RTP.
    pub aoip_transport_layer: Option<SocketAddr>,
    /// The codecs the MSC prefers.
    pub codec_list_msc_preferred: Option<Vec<Gsm0808SpeechCodec>>,
    /// The Call Identifier.
    pub call_id: Option<u32>,
    /// The value of the Global Call Reference.
    pub global_call_reference: Vec<u8>,
    /// The key for A5/4.
    pub kc128: Option<[u8; 16]>,
}

impl fmt::Debug for Gsm0808HandoverRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Gsm0808HandoverRequest")
            .field("channel_type", &self.channel_type)
            .field("encryption_information", &self.encryption_information)
            .field("classmark_information", &self.classmark_information)
            .field("cell_identifier_serving", &self.cell_identifier_serving)
            .field("cell_identifier_target", &self.cell_identifier_target)
            .field("cause", &self.cause)
            .field("imsi", &self.imsi)
            .field("call_id", &self.call_id)
            .field("kc128_present", &self.kc128.is_some())
            .finish_non_exhaustive()
    }
}

/// `gsm0808_create_handover_request`. Classmark 1 has no length octet, as TS 48.008 3.2.2.30
/// asks. C writes one (LB-083).
///
/// As in C, nothing checks the IMSI (TD-019), the lengths of the classmarks, whether there is
/// one, or that A5/4 has a Kc128 (TD-018). `None` is also for a classmark that C's struct has
/// no room for.
pub fn gsm0808_create_handover_request(params: &Gsm0808HandoverRequest) -> Option<Msgb> {
    let classmark = &params.classmark_information;
    if classmark.classmark2.len() > 3 || classmark.classmark3.len() > CLASSMARK3_MAXLEN {
        return None;
    }
    let mut msg = start(MessageType::HandoverRequest)?;
    gsm0808_enc_channel_type(&mut msg, &params.channel_type).ok()?;
    gsm0808_enc_encrypt_info(&mut msg, &params.encryption_information).ok()?;
    if !classmark.classmark2.is_empty() {
        let id = ElementId::ClassmarkInformationType2;
        put_value(&mut msg, id, &classmark.classmark2)?;
    } else {
        let id = ElementId::ClassmarkInformationType1;
        put_option(&mut msg, id, classmark.classmark1)?;
    }
    gsm0808_enc_cell_id(&mut msg, &params.cell_identifier_serving).ok()?;
    gsm0808_enc_cell_id(&mut msg, &params.cell_identifier_target).ok()?;
    gsm0808_enc_cause(&mut msg, params.cause).ok()?;
    if !classmark.classmark3.is_empty() {
        let id = ElementId::ClassmarkInformationType3;
        put_value(&mut msg, id, &classmark.classmark3)?;
    }
    for (id, octet) in [
        (
            ElementId::CurrentChannelType1,
            params.current_channel_type_1,
        ),
        (
            ElementId::SpeechVersion,
            nonzero(params.speech_version_used),
        ),
        (
            ElementId::ChosenEncryptionAlgorithm,
            nonzero(params.chosen_encryption_algorithm_serving),
        ),
    ] {
        put_option(&mut msg, id, octet)?;
    }
    if !params.old_bss_to_new_bss_info_raw.is_empty() {
        let id = ElementId::OldBssToNewBssInformation;
        put_value(&mut msg, id, &params.old_bss_to_new_bss_info_raw)?;
    } else if let Some(info) = &params.old_bss_to_new_bss_info {
        put_old_bss_to_new_bss_info(&mut msg, info)?;
    }
    if let Some(imsi) = &params.imsi {
        put_unchecked_imsi(&mut msg, imsi)?;
    }
    put_address(&mut msg, params.aoip_transport_layer.as_ref())?;
    put_codecs(&mut msg, params.codec_list_msc_preferred.as_deref())?;
    put_call_id(&mut msg, params.call_id)?;
    if let Some(kc128) = &params.kc128 {
        gsm0808_enc_kc128(&mut msg, kc128).ok()?;
    }
    if !params.global_call_reference.is_empty() {
        let id = ElementId::GlobalCallReference;
        put_value(&mut msg, id, &params.global_call_reference)?;
    }
    finish(msg)
}

/// `struct gsm0808_handover_request_ack`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808HandoverRequestAck {
    /// The RR HANDOVER COMMAND. If it's empty, its element is left out, though the message
    /// must have one.
    pub l3_info: Vec<u8>,
    /// The octet of the Chosen Channel.
    pub chosen_channel: Option<u8>,
    /// The encryption algorithm, or 0.
    pub chosen_encr_alg: u8,
    /// The speech version, or 0.
    pub chosen_speech_version: u8,
    /// The codec the BSS chose.
    pub speech_codec_chosen: Option<Gsm0808SpeechCodec>,
    /// Where the BSS receives RTP.
    pub aoip_transport_layer: Option<SocketAddr>,
    /// The codecs the BSS supports.
    pub codec_list_bss_supported: Vec<Gsm0808SpeechCodec>,
}

/// The codecs, unless there are none, for which C leaves out the element.
fn some_codecs(scl: &[Gsm0808SpeechCodec]) -> Option<&[Gsm0808SpeechCodec]> {
    (!scl.is_empty()).then_some(scl)
}

/// `gsm0808_create_handover_request_ack2`.
pub fn gsm0808_create_handover_request_ack2(params: &Gsm0808HandoverRequestAck) -> Option<Msgb> {
    let mut msg = start(MessageType::HandoverRequestAcknowledge)?;
    if !params.l3_info.is_empty() {
        put_value(&mut msg, ElementId::Layer3Information, &params.l3_info)?;
    }
    for (id, octet) in [
        (ElementId::ChosenChannel, params.chosen_channel),
        (
            ElementId::ChosenEncryptionAlgorithm,
            nonzero(params.chosen_encr_alg),
        ),
        (
            ElementId::SpeechVersion,
            nonzero(params.chosen_speech_version),
        ),
    ] {
        put_option(&mut msg, id, octet)?;
    }
    put_address(&mut msg, params.aoip_transport_layer.as_ref())?;
    put_codecs(&mut msg, some_codecs(&params.codec_list_bss_supported))?;
    put_codec(&mut msg, params.speech_codec_chosen.as_ref())?;
    finish(msg)
}

/// `gsm0808_create_handover_request_ack`: [`gsm0808_create_handover_request_ack2`] with fewer
/// parameters. It sends the channel, also one of 0. C drops it (LB-084).
pub fn gsm0808_create_handover_request_ack(
    l3_info: &[u8],
    chosen_channel: u8,
    chosen_encr_alg: u8,
    chosen_speech_version: u8,
) -> Option<Msgb> {
    gsm0808_create_handover_request_ack2(&Gsm0808HandoverRequestAck {
        l3_info: l3_info.to_vec(),
        chosen_channel: Some(chosen_channel),
        chosen_encr_alg,
        chosen_speech_version,
        ..Gsm0808HandoverRequestAck::default()
    })
}

/// `struct gsm0808_handover_command`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808HandoverCommand {
    /// The RR HANDOVER COMMAND.
    pub l3_info: Vec<u8>,
    /// The new cell. One of kind [`CELL_IDENT_NO_CELL`] is left out.
    pub cell_identifier: Gsm0808CellId,
    /// The value of the New BSS to Old BSS Information.
    pub new_bss_to_old_bss_info_raw: Vec<u8>,
}

/// `gsm0808_create_handover_command`.
pub fn gsm0808_create_handover_command(params: &Gsm0808HandoverCommand) -> Option<Msgb> {
    let mut msg = start(MessageType::HandoverCommand)?;
    put_value(&mut msg, ElementId::Layer3Information, &params.l3_info)?;
    if params.cell_identifier.id_discr != CELL_IDENT_NO_CELL {
        gsm0808_enc_cell_id(&mut msg, &params.cell_identifier).ok()?;
    }
    if !params.new_bss_to_old_bss_info_raw.is_empty() {
        let id = ElementId::NewBssToOldBssInformation;
        put_value(&mut msg, id, &params.new_bss_to_old_bss_info_raw)?;
    }
    finish(msg)
}

/// `gsm0808_create_handover_detect`.
pub fn gsm0808_create_handover_detect() -> Option<Msgb> {
    plain(MessageType::HandoverDetect)
}

/// `gsm0808_create_handover_succeeded`.
pub fn gsm0808_create_handover_succeeded() -> Option<Msgb> {
    plain(MessageType::HandoverSucceeded)
}

/// `struct gsm0808_handover_complete`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808HandoverComplete {
    /// The RR cause.
    pub rr_cause: Option<u8>,
    /// The codec the BSS chose.
    pub speech_codec_chosen: Option<Gsm0808SpeechCodec>,
    /// The codecs the BSS supports.
    pub codec_list_bss_supported: Vec<Gsm0808SpeechCodec>,
    /// The encryption algorithm. 0 is left out, too.
    pub chosen_encr_alg: Option<u8>,
    /// The octet of the Chosen Channel.
    pub chosen_channel: Option<u8>,
    /// The LCLS status, also 0xff (TD-018).
    pub lcls_bss_status: Option<u8>,
}

/// `gsm0808_create_handover_complete`. The RR cause has no length octet, as TS 48.008 3.2.2.22
/// asks, and the channel is sent. C writes a length octet (LB-082) and drops the channel
/// (LB-085).
pub fn gsm0808_create_handover_complete(params: &Gsm0808HandoverComplete) -> Option<Msgb> {
    let mut msg = start(MessageType::HandoverComplete)?;
    put_option(&mut msg, ElementId::RrCause, params.rr_cause)?;
    put_codec(&mut msg, params.speech_codec_chosen.as_ref())?;
    put_codecs(&mut msg, some_codecs(&params.codec_list_bss_supported))?;
    for (id, octet) in [
        (
            ElementId::ChosenEncryptionAlgorithm,
            params.chosen_encr_alg.and_then(nonzero),
        ),
        (ElementId::ChosenChannel, params.chosen_channel),
        (ElementId::LclsBssStatus, params.lcls_bss_status),
    ] {
        put_option(&mut msg, id, octet)?;
    }
    finish(msg)
}

/// `struct gsm0808_handover_failure`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808HandoverFailure {
    /// As for [`gsm0808_enc_cause`].
    pub cause: u16,
    /// The RR cause.
    pub rr_cause: Option<u8>,
    /// The codecs the BSS supports.
    pub codec_list_bss_supported: Vec<Gsm0808SpeechCodec>,
}

/// `gsm0808_create_handover_failure`. The RR cause has no length octet, as TS 48.008 3.2.2.22
/// asks. C writes one (LB-082).
pub fn gsm0808_create_handover_failure(params: &Gsm0808HandoverFailure) -> Option<Msgb> {
    let mut msg = start(MessageType::HandoverFailure)?;
    gsm0808_enc_cause(&mut msg, params.cause).ok()?;
    put_option(&mut msg, ElementId::RrCause, params.rr_cause)?;
    put_codecs(&mut msg, some_codecs(&params.codec_list_bss_supported))?;
    finish(msg)
}

/// `struct gsm0808_handover_performed`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808HandoverPerformed {
    /// As for [`gsm0808_enc_cause`].
    pub cause: u16,
    /// The new cell.
    pub cell_id: Gsm0808CellId,
    /// The octet of the Chosen Channel.
    pub chosen_channel: Option<u8>,
    /// The encryption algorithm. 0 is left out, too.
    pub chosen_encr_alg: Option<u8>,
    /// The speech version.
    pub speech_version_chosen: Option<u8>,
    /// The codec the BSS chose.
    pub speech_codec_chosen: Option<Gsm0808SpeechCodec>,
    /// The LCLS status, also 0xff (TD-018).
    pub lcls_bss_status: Option<u8>,
}

/// `gsm0808_create_handover_performed`.
pub fn gsm0808_create_handover_performed(params: &Gsm0808HandoverPerformed) -> Option<Msgb> {
    let mut msg = start(MessageType::HandoverPerformed)?;
    gsm0808_enc_cause(&mut msg, params.cause).ok()?;
    gsm0808_enc_cell_id(&mut msg, &params.cell_id).ok()?;
    for (id, octet) in [
        (ElementId::ChosenChannel, params.chosen_channel),
        (
            ElementId::ChosenEncryptionAlgorithm,
            params.chosen_encr_alg.and_then(nonzero),
        ),
        (ElementId::SpeechVersion, params.speech_version_chosen),
    ] {
        put_option(&mut msg, id, octet)?;
    }
    put_codec(&mut msg, params.speech_codec_chosen.as_ref())?;
    put_option(&mut msg, ElementId::LclsBssStatus, params.lcls_bss_status)?;
    finish(msg)
}

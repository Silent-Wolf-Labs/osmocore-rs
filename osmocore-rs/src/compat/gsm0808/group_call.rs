// SPDX-License-Identifier: GPL-3.0-or-later

//! C's functions for voice group and broadcast calls: the encoders and decoders of their
//! elements, and the builders of their messages, with the same headroom, L3 header and `None`
//! as those of the [connection messages](super::gsm0808_create_ass2).
//!
//! The packed structs have a `u8` for each C bit field, and only as many of its low bits count.
//! In the builders' structs, an option stands for a value and its `*_present` flag.
//!
//! An encoder returns the octets it added. A decoder returns the length of `elem`, or -22 if
//! that's too short, with nothing written. C also refuses elements with more octets than it
//! knows, which TS 48.008 3.1.19.3 says to ignore (LB-091). These read them.
//!
//! `gsm0808_create_vgcs_queuing_ind` isn't here: libosmogsm neither declares nor exports it.
//! [`VgcsVbsQueuingIndication`](crate::gsm::gsm0808::VgcsVbsQueuingIndication) is that message.

use std::fmt;
use std::net::SocketAddr;

use super::message::{
    finish, put_address, put_call_id, put_codec, put_codecs, put_option, put_value, start,
    with_cause,
};
use super::{
    EINVAL, Gsm0808CellId, Gsm0808CellIdListSegment, Gsm0808ChannelType, Gsm0808EncryptInfo,
    Gsm0808SpeechCodec, gsm0808_enc_cause, gsm0808_enc_cell_id, gsm0808_enc_cell_id_list_segment,
    gsm0808_enc_channel_type, gsm0808_enc_encrypt_info,
};
use crate::base::msgb::Msgb;
use crate::compat::gsm48::{OsmoMobileIdentity, osmo_mobile_identity_encode_buf};
use crate::compat::gsm48_ie::{gsm48_decode_bcd_number2, gsm48_encode_bcd_number};
use crate::gsm::gsm0808::{ElementId, MessageType};
use crate::gsm::tlv::TlvError;

/// `TALKER_IDENTITY_MAXLEN`.
pub const TALKER_IDENTITY_MAXLEN: usize = 17;
/// `MSISDN_MAXLEN`.
pub const MSISDN_MAXLEN: usize = 20;
/// `APP_DATA_MAXLEN`.
pub const APP_DATA_MAXLEN: usize = 9;

/// Appends an element with a length octet and returns the octets added.
fn enc(msg: &mut Msgb, id: ElementId, value: &[u8]) -> Result<u8, TlvError> {
    msg.put_tlv(id.code(), value)?;
    Ok(2 + value.len() as u8)
}

/// `struct gsm0808_group_callref`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808GroupCallref {
    /// Bits 27 to 4 of the number of the call.
    pub call_ref_hi: [u8; 3],
    /// `enum gsm0808_call_priority`, 3 bits.
    pub call_priority: u8,
    /// Acknowledgement flag, 1 bit.
    pub af: u8,
    /// Service flag, 1 bit: 1 for VGCS.
    pub sf: u8,
    /// The low 3 bits of the number.
    pub call_ref_lo: u8,
    /// Spare, 4 bits.
    pub spare: u8,
    /// The number of the cipher key, 4 bits.
    pub ciphering_info: u8,
}

/// `gsm0808_enc_group_callref`.
pub fn gsm0808_enc_group_callref(msg: &mut Msgb, gc: &Gsm0808GroupCallref) -> Result<u8, TlvError> {
    let [a, b, c] = gc.call_ref_hi;
    let flags = (gc.call_ref_lo & 7) << 5 | (gc.sf & 1) << 4 | (gc.af & 1) << 3;
    let d = flags | gc.call_priority & 7;
    let e = gc.ciphering_info << 4 | gc.spare & 15;
    enc(msg, ElementId::GroupCallReference, &[a, b, c, d, e])
}

/// `gsm0808_dec_group_callref`.
pub fn gsm0808_dec_group_callref(gc: &mut Gsm0808GroupCallref, elem: &[u8]) -> i32 {
    let Some(&[a, b, c, d, e]) = elem.first_chunk() else {
        return EINVAL;
    };
    *gc = Gsm0808GroupCallref {
        call_ref_hi: [a, b, c],
        call_priority: d & 7,
        af: d >> 3 & 1,
        sf: d >> 4 & 1,
        call_ref_lo: d >> 5,
        spare: e & 15,
        ciphering_info: e >> 4,
    };
    elem.len() as i32
}

/// `struct gsm0808_priority`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808Priority {
    /// Preemption vulnerability, 1 bit.
    pub pvi: u8,
    /// Queuing allowed, 1 bit.
    pub qa: u8,
    /// The level, 4 bits.
    pub priority_level: u8,
    /// Preemption capability, 1 bit.
    pub pci: u8,
    /// Spare, 1 bit.
    pub spare: u8,
}

/// `gsm0808_enc_priority`.
pub fn gsm0808_enc_priority(msg: &mut Msgb, pri: &Gsm0808Priority) -> Result<u8, TlvError> {
    let octet = (pri.spare & 1) << 7
        | (pri.pci & 1) << 6
        | (pri.priority_level & 15) << 2
        | (pri.qa & 1) << 1
        | pri.pvi & 1;
    enc(msg, ElementId::Priority, &[octet])
}

/// `gsm0808_dec_priority`.
pub fn gsm0808_dec_priority(pri: &mut Gsm0808Priority, elem: &[u8]) -> i32 {
    let Some(octet) = elem.first() else {
        return EINVAL;
    };
    *pri = Gsm0808Priority {
        pvi: octet & 1,
        qa: octet >> 1 & 1,
        priority_level: octet >> 2 & 15,
        pci: octet >> 6 & 1,
        spare: octet >> 7,
    };
    elem.len() as i32
}

/// `struct gsm0808_vgcs_feature_flags`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808VgcsFeatureFlags {
    /// Talker priority, 1 bit.
    pub tp_ind: u8,
    /// A interface circuit sharing, 1 bit.
    pub as_ind_circuit: u8,
    /// A interface link sharing, 1 bit.
    pub as_ind_link: u8,
    /// Re-establishment by the BSS, 1 bit.
    pub bss_res: u8,
    /// Talker channel parameter, 1 bit.
    pub tcp: u8,
    /// Spare, 3 bits.
    pub spare: u8,
}

/// `gsm0808_enc_vgcs_feature_flags`.
pub fn gsm0808_enc_vgcs_feature_flags(
    msg: &mut Msgb,
    ff: &Gsm0808VgcsFeatureFlags,
) -> Result<u8, TlvError> {
    let octet = ff.spare << 5
        | (ff.tcp & 1) << 4
        | (ff.bss_res & 1) << 3
        | (ff.as_ind_link & 1) << 2
        | (ff.as_ind_circuit & 1) << 1
        | ff.tp_ind & 1;
    enc(msg, ElementId::VgcsFeatureFlags, &[octet])
}

/// `gsm0808_dec_vgcs_feature_flags`.
pub fn gsm0808_dec_vgcs_feature_flags(ff: &mut Gsm0808VgcsFeatureFlags, elem: &[u8]) -> i32 {
    let Some(octet) = elem.first() else {
        return EINVAL;
    };
    *ff = Gsm0808VgcsFeatureFlags {
        tp_ind: octet & 1,
        as_ind_circuit: octet >> 1 & 1,
        as_ind_link: octet >> 2 & 1,
        bss_res: octet >> 3 & 1,
        tcp: octet >> 4 & 1,
        spare: octet >> 5,
    };
    elem.len() as i32
}

/// `struct gsm0808_data_identity`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808DataIdentity {
    /// Application indicator, 1 bit.
    pub ai: u8,
    /// Data identifier, 4 bits.
    pub di: u8,
    /// Distribution parameter, 3 bits: the `GSM0808_DP_MASK_*`.
    pub dp: u8,
}

/// `gsm0808_enc_data_identity`.
pub fn gsm0808_enc_data_identity(msg: &mut Msgb, di: &Gsm0808DataIdentity) -> Result<u8, TlvError> {
    let octet = di.dp << 5 | (di.di & 15) << 1 | di.ai & 1;
    enc(msg, ElementId::DataIdentity, &[octet])
}

/// `gsm0808_dec_data_identity`. C ignores additional octets here.
pub fn gsm0808_dec_data_identity(di: &mut Gsm0808DataIdentity, elem: &[u8]) -> i32 {
    let Some(octet) = elem.first() else {
        return EINVAL;
    };
    *di = Gsm0808DataIdentity {
        ai: octet & 1,
        di: octet >> 1 & 15,
        dp: octet >> 5,
    };
    elem.len() as i32
}

/// `gsm0808_enc_msisdn`. As in C, the result is 0, and nothing is added, for a number with
/// over 20 digits or a character that isn't one (TD-020).
pub fn gsm0808_enc_msisdn(msg: &mut Msgb, msisdn: &[u8]) -> Result<u8, TlvError> {
    let mut lv = [0; 1 + MSISDN_MAXLEN / 2];
    match gsm48_encode_bcd_number(&mut lv, 11, 0, msisdn) {
        len @ 1.. => enc(msg, ElementId::Msisdn, &lv[1..len as usize]),
        _ => Ok(0),
    }
}

/// `gsm0808_dec_msisdn`: writes the digits and a NUL into `msisdn`, which C needs 21 octets
/// for. More digits than fit are dropped.
///
/// C takes the length from the octet before `elem` and not from its argument (LB-090), so this
/// reads what C does only from an element that follows its length octet.
pub fn gsm0808_dec_msisdn(msisdn: &mut [u8], elem: &[u8]) -> i32 {
    if elem.is_empty() {
        return EINVAL;
    }
    let digits = &elem[..elem.len().min(MSISDN_MAXLEN / 2)];
    let lv = [&[digits.len() as u8], digits].concat();
    let room = msisdn.len().min(MSISDN_MAXLEN + 1);
    gsm48_decode_bcd_number2(&mut msisdn[..room], &lv, 0);
    elem.len() as i32
}

/// `struct gsm0808_talker_identity`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808TalkerIdentity {
    /// The identity, from its most significant bit.
    pub talker_id: [u8; TALKER_IDENTITY_MAXLEN],
    /// How many bits it has.
    pub id_bits: u32,
}

/// `gsm0808_enc_talker_identity`. As in C, an identity can have 0 bits, though no decoder
/// takes that (TD-020). Bits after the 136 that C has room for, where it reads past its
/// struct, don't count.
pub fn gsm0808_enc_talker_identity(
    msg: &mut Msgb,
    ti: &Gsm0808TalkerIdentity,
) -> Result<u8, TlvError> {
    let bits = (ti.id_bits as usize).min(8 * TALKER_IDENTITY_MAXLEN);
    let octets = &ti.talker_id[..bits.div_ceil(8)];
    let filler = octets.len() * 8 - bits;
    let value = [&[filler as u8], octets].concat();
    enc(msg, ElementId::TalkerIdentity, &value)
}

/// `gsm0808_dec_talker_identity`.
pub fn gsm0808_dec_talker_identity(ti: &mut Gsm0808TalkerIdentity, elem: &[u8]) -> i32 {
    let [filler, octets @ ..] = elem else {
        return EINVAL;
    };
    if octets.is_empty() {
        return EINVAL;
    }
    let octets = &octets[..octets.len().min(TALKER_IDENTITY_MAXLEN)];
    ti.talker_id[..octets.len()].copy_from_slice(octets);
    ti.id_bits = octets.len() as u32 * 8 - u32::from(filler & 7);
    elem.len() as i32
}

/// `gsm0808_enc_assign_req`. Nothing checks `ar`, an `enum gsm0808_assignment_requirement`.
pub fn gsm0808_enc_assign_req(msg: &mut Msgb, ar: u8) -> Result<u8, TlvError> {
    msg.put_tv_fixed(ElementId::AssignmentRequirement.code(), &[ar])?;
    Ok(2)
}

/// `gsm0808_dec_assign_req`: returns 1, or -22 for any other length, since this element has no
/// length octet.
pub fn gsm0808_dec_assign_req(ar: &mut u8, elem: &[u8]) -> i32 {
    let [octet] = elem else {
        return EINVAL;
    };
    *ar = *octet;
    1
}

fn put_cell(msg: &mut Msgb, cell: Option<&Gsm0808CellId>) -> Option<()> {
    let Some(cell) = cell else { return Some(()) };
    gsm0808_enc_cell_id(msg, cell).ok().map(drop)
}

fn put_segment(
    msg: &mut Msgb,
    id: ElementId,
    cils: Option<&Gsm0808CellIdListSegment>,
) -> Option<()> {
    let Some(cils) = cils else { return Some(()) };
    gsm0808_enc_cell_id_list_segment(msg, id.code(), cils)
        .ok()
        .map(drop)
}

fn put_priority(msg: &mut Msgb, priority: Option<&Gsm0808Priority>) -> Option<()> {
    let Some(priority) = priority else {
        return Some(());
    };
    gsm0808_enc_priority(msg, priority).ok().map(drop)
}

fn put_flags(msg: &mut Msgb, flags: Option<&Gsm0808VgcsFeatureFlags>) -> Option<()> {
    let Some(flags) = flags else { return Some(()) };
    gsm0808_enc_vgcs_feature_flags(msg, flags).ok().map(drop)
}

fn put_talker(msg: &mut Msgb, talker: Option<&Gsm0808TalkerIdentity>) -> Option<()> {
    let Some(talker) = talker else {
        return Some(());
    };
    gsm0808_enc_talker_identity(msg, talker).ok().map(drop)
}

fn put_circuit(msg: &mut Msgb, cic: Option<u16>) -> Option<()> {
    let Some(cic) = cic else { return Some(()) };
    let id = ElementId::CircuitIdentityCode.code();
    msg.put_tv_fixed(id, &cic.to_be_bytes()).ok()
}

fn put_emergency(msg: &mut Msgb, present: bool) -> Option<()> {
    if present {
        msg.put_slice(&[ElementId::EmergencySetIndication.code()])
            .ok()?;
    }
    Some(())
}

/// `struct gsm0808_vgcs_vbs_setup`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808VgcsVbsSetup {
    /// The call.
    pub callref: Gsm0808GroupCallref,
    /// The priority of the request.
    pub priority: Option<Gsm0808Priority>,
    /// The options.
    pub flags: Option<Gsm0808VgcsFeatureFlags>,
}

/// `gsm0808_create_vgcs_vbs_setup`.
pub fn gsm0808_create_vgcs_vbs_setup(params: &Gsm0808VgcsVbsSetup) -> Option<Msgb> {
    let mut msg = start(MessageType::VgcsVbsSetup)?;
    gsm0808_enc_group_callref(&mut msg, &params.callref).ok()?;
    put_priority(&mut msg, params.priority.as_ref())?;
    put_flags(&mut msg, params.flags.as_ref())?;
    finish(msg)
}

/// `struct gsm0808_vgcs_vbs_setup_ack`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808VgcsVbsSetupAck {
    /// The options.
    pub flags: Option<Gsm0808VgcsFeatureFlags>,
}

/// `gsm0808_create_vgcs_vbs_setup_ack`.
pub fn gsm0808_create_vgcs_vbs_setup_ack(params: &Gsm0808VgcsVbsSetupAck) -> Option<Msgb> {
    let mut msg = start(MessageType::VgcsVbsSetupAck)?;
    put_flags(&mut msg, params.flags.as_ref())?;
    finish(msg)
}

/// `gsm0808_create_vgcs_vbs_setup_refuse`. `cause` is as for [`gsm0808_enc_cause`].
pub fn gsm0808_create_vgcs_vbs_setup_refuse(cause: u16) -> Option<Msgb> {
    with_cause(MessageType::VgcsVbsSetupRefuse, cause)
}

/// `struct gsm0808_vgcs_vbs_assign_req`. Its `Debug` output doesn't show the keys.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Gsm0808VgcsVbsAssignReq {
    /// The channel.
    pub channel_type: Gsm0808ChannelType,
    /// `enum gsm0808_assignment_requirement`.
    pub ass_req: u8,
    /// The cell.
    pub cell_identifier: Gsm0808CellId,
    /// The call.
    pub callref: Gsm0808GroupCallref,
    /// The priority of the request.
    pub priority: Option<Gsm0808Priority>,
    /// The circuit.
    pub cic: Option<u16>,
    /// `enum gsm0808_downlink_dtx_flag`.
    pub downlink_dtx_flag: Option<u8>,
    /// The algorithms and the key.
    pub encryption_information: Option<Gsm0808EncryptInfo>,
    /// The random number for the keys, of 36 bits, and 4 spare bits.
    pub vstk_rand: Option<[u8; 5]>,
    /// The short term key.
    pub vstk: Option<[u8; 16]>,
    /// The first cells of the call's area.
    pub cils: Option<Gsm0808CellIdListSegment>,
    /// Where the MSC receives RTP.
    pub aoip_transport_layer: Option<SocketAddr>,
    /// The number of the call on the A interface.
    pub call_id: Option<u32>,
    /// The codecs the MSC prefers.
    pub codec_list_msc_preferred: Option<Vec<Gsm0808SpeechCodec>>,
}

impl fmt::Debug for Gsm0808VgcsVbsAssignReq {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Gsm0808VgcsVbsAssignReq")
            .field("channel_type", &self.channel_type)
            .field("ass_req", &self.ass_req)
            .field("cell_identifier", &self.cell_identifier)
            .field("callref", &self.callref)
            .field("priority", &self.priority)
            .field("cic", &self.cic)
            .field("downlink_dtx_flag", &self.downlink_dtx_flag)
            .field("encryption_information", &self.encryption_information)
            .field("vstk_rand_present", &self.vstk_rand.is_some())
            .field("vstk_present", &self.vstk.is_some())
            .field("cils", &self.cils)
            .field("aoip_transport_layer", &self.aoip_transport_layer)
            .field("call_id", &self.call_id)
            .field("codec_list_msc_preferred", &self.codec_list_msc_preferred)
            .finish()
    }
}

/// `gsm0808_create_vgcs_vbs_assign_req`. The segment has the layout of TS 48.008, not C's
/// (LB-062), and one of LAC-CIs or CIs gives `None`, as for
/// [`gsm0808_enc_cell_id_list_segment`].
pub fn gsm0808_create_vgcs_vbs_assign_req(params: &Gsm0808VgcsVbsAssignReq) -> Option<Msgb> {
    let mut msg = start(MessageType::VgcsVbsAssignmentRequest)?;
    gsm0808_enc_channel_type(&mut msg, &params.channel_type).ok()?;
    gsm0808_enc_assign_req(&mut msg, params.ass_req).ok()?;
    put_cell(&mut msg, Some(&params.cell_identifier))?;
    gsm0808_enc_group_callref(&mut msg, &params.callref).ok()?;
    put_priority(&mut msg, params.priority.as_ref())?;
    put_circuit(&mut msg, params.cic)?;
    put_option(
        &mut msg,
        ElementId::DownlinkDtxFlag,
        params.downlink_dtx_flag,
    )?;
    if let Some(encryption) = &params.encryption_information {
        gsm0808_enc_encrypt_info(&mut msg, encryption).ok()?;
    }
    if let Some(vstk_rand) = &params.vstk_rand {
        put_value(&mut msg, ElementId::VstkRandInformation, vstk_rand)?;
    }
    if let Some(vstk) = &params.vstk {
        put_value(&mut msg, ElementId::VstkInformation, vstk)?;
    }
    let id = ElementId::CellIdentifierListSegment;
    put_segment(&mut msg, id, params.cils.as_ref())?;
    put_address(&mut msg, params.aoip_transport_layer.as_ref())?;
    put_call_id(&mut msg, params.call_id)?;
    put_codecs(&mut msg, params.codec_list_msc_preferred.as_deref())?;
    finish(msg)
}

/// `struct gsm0808_vgcs_vbs_assign_res`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808VgcsVbsAssignRes {
    /// The kind of channel.
    pub channel_type: Gsm0808ChannelType,
    /// The cell.
    pub cell_identifier: Gsm0808CellId,
    /// The channel.
    pub chosen_channel: Option<u8>,
    /// The circuit.
    pub cic: Option<u16>,
    /// The circuit's pool.
    pub circuit_pool: Option<u8>,
    /// Where the BSS receives RTP.
    pub aoip_transport_layer: Option<SocketAddr>,
    /// The codec the BSS chose.
    pub codec_msc_chosen: Option<Gsm0808SpeechCodec>,
    /// The number of the call on the A interface.
    pub call_id: Option<u32>,
}

/// `gsm0808_create_vgcs_vbs_assign_res`.
pub fn gsm0808_create_vgcs_vbs_assign_res(params: &Gsm0808VgcsVbsAssignRes) -> Option<Msgb> {
    let mut msg = start(MessageType::VgcsVbsAssignmentResult)?;
    gsm0808_enc_channel_type(&mut msg, &params.channel_type).ok()?;
    put_cell(&mut msg, Some(&params.cell_identifier))?;
    put_option(&mut msg, ElementId::ChosenChannel, params.chosen_channel)?;
    put_circuit(&mut msg, params.cic)?;
    put_option(&mut msg, ElementId::CircuitPool, params.circuit_pool)?;
    put_address(&mut msg, params.aoip_transport_layer.as_ref())?;
    put_codec(&mut msg, params.codec_msc_chosen.as_ref())?;
    put_call_id(&mut msg, params.call_id)?;
    finish(msg)
}

/// `struct gsm0808_vgcs_vbs_assign_fail`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808VgcsVbsAssignFail {
    /// As for [`gsm0808_enc_cause`].
    pub cause: u16,
    /// The circuit's pool.
    pub circuit_pool: Option<u8>,
    /// The pools the BSS prefers.
    pub cpl: Option<Vec<u8>>,
    /// The codecs the BSS supports.
    pub codec_list_bss_supported: Option<Vec<Gsm0808SpeechCodec>>,
}

/// `gsm0808_create_vgcs_vbs_assign_fail`. C goes by `circuit_pool_present` for the list of
/// pools, too, and not by `cpl_present` (LB-088). Here the list counts if it's there.
pub fn gsm0808_create_vgcs_vbs_assign_fail(params: &Gsm0808VgcsVbsAssignFail) -> Option<Msgb> {
    let mut msg = start(MessageType::VgcsVbsAssignmentFailure)?;
    gsm0808_enc_cause(&mut msg, params.cause).ok()?;
    put_option(&mut msg, ElementId::CircuitPool, params.circuit_pool)?;
    if let Some(pools) = &params.cpl {
        put_value(&mut msg, ElementId::CircuitPoolList, pools)?;
    }
    put_codecs(&mut msg, params.codec_list_bss_supported.as_deref())?;
    finish(msg)
}

/// `struct gsm0808_uplink_request`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808UplinkRequest {
    /// `enum gsm0808_talker_priority`.
    pub talker_priority: Option<u8>,
    /// The cell.
    pub cell_identifier: Option<Gsm0808CellId>,
    /// The layer 3 message.
    pub l3: Option<Vec<u8>>,
    /// The mobile station.
    pub mi: Option<OsmoMobileIdentity>,
}

/// `gsm0808_create_uplink_request`. C writes the mobile identity without the identifier and
/// length octets of its element (LB-089).
pub fn gsm0808_create_uplink_request(params: &Gsm0808UplinkRequest) -> Option<Msgb> {
    let mut msg = start(MessageType::UplinkRequest)?;
    put_option(&mut msg, ElementId::TalkerPriority, params.talker_priority)?;
    put_cell(&mut msg, params.cell_identifier.as_ref())?;
    if let Some(l3) = &params.l3 {
        put_value(&mut msg, ElementId::Layer3Information, l3)?;
    }
    if params.mi.is_some() {
        let mut value = [0; 9];
        let len = osmo_mobile_identity_encode_buf(Some(&mut value), params.mi.as_ref(), false);
        let value = &value[..usize::try_from(len).ok()?];
        put_value(&mut msg, ElementId::MobileIdentity, value)?;
    }
    finish(msg)
}

/// `struct gsm0808_uplink_request_ack`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808UplinkRequestAck {
    /// `enum gsm0808_talker_priority`.
    pub talker_priority: Option<u8>,
    /// Whether the call is in emergency mode.
    pub emerg_set_ind_present: bool,
    /// Who talks.
    pub talker_identity: Option<Gsm0808TalkerIdentity>,
}

/// `gsm0808_create_uplink_request_ack`.
pub fn gsm0808_create_uplink_request_ack(params: &Gsm0808UplinkRequestAck) -> Option<Msgb> {
    let mut msg = start(MessageType::UplinkRequestAcknowledge)?;
    put_option(&mut msg, ElementId::TalkerPriority, params.talker_priority)?;
    put_emergency(&mut msg, params.emerg_set_ind_present)?;
    put_talker(&mut msg, params.talker_identity.as_ref())?;
    finish(msg)
}

/// `struct gsm0808_uplink_request_cnf`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808UplinkRequestCnf {
    /// The cell.
    pub cell_identifier: Gsm0808CellId,
    /// Who talks.
    pub talker_identity: Option<Gsm0808TalkerIdentity>,
    /// The layer 3 message.
    pub l3: Vec<u8>,
}

/// `gsm0808_create_uplink_request_cnf`.
pub fn gsm0808_create_uplink_request_cnf(params: &Gsm0808UplinkRequestCnf) -> Option<Msgb> {
    let mut msg = start(MessageType::UplinkRequestConfirmation)?;
    put_cell(&mut msg, Some(&params.cell_identifier))?;
    put_talker(&mut msg, params.talker_identity.as_ref())?;
    put_value(&mut msg, ElementId::Layer3Information, &params.l3)?;
    finish(msg)
}

/// `struct gsm0808_uplink_app_data`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808UplinkAppData {
    /// The cell.
    pub cell_identifier: Gsm0808CellId,
    /// The layer 3 message.
    pub l3: Vec<u8>,
    /// Whether the BSS has sent the data already.
    pub bt_ind: bool,
}

/// `gsm0808_create_uplink_app_data`.
pub fn gsm0808_create_uplink_app_data(params: &Gsm0808UplinkAppData) -> Option<Msgb> {
    let mut msg = start(MessageType::UplinkApplicationData)?;
    put_cell(&mut msg, Some(&params.cell_identifier))?;
    put_value(&mut msg, ElementId::Layer3Information, &params.l3)?;
    let id = ElementId::ApplicationDataInformation;
    put_value(&mut msg, id, &[params.bt_ind.into()])?;
    finish(msg)
}

/// `struct gsm0808_uplink_release_ind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808UplinkReleaseInd {
    /// As for [`gsm0808_enc_cause`].
    pub cause: u16,
    /// `enum gsm0808_talker_priority`.
    pub talker_priority: Option<u8>,
}

/// `gsm0808_create_uplink_release_ind`.
pub fn gsm0808_create_uplink_release_ind(params: &Gsm0808UplinkReleaseInd) -> Option<Msgb> {
    let mut msg = start(MessageType::UplinkReleaseIndication)?;
    gsm0808_enc_cause(&mut msg, params.cause).ok()?;
    put_option(&mut msg, ElementId::TalkerPriority, params.talker_priority)?;
    finish(msg)
}

/// `struct gsm0808_uplink_reject_cmd`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808UplinkRejectCmd {
    /// As for [`gsm0808_enc_cause`].
    pub cause: u16,
    /// The `enum gsm0808_talker_priority` of who talks.
    pub current_talker_priority: Option<u8>,
    /// That of who may not.
    pub rejected_talker_priority: Option<u8>,
    /// Who talks.
    pub talker_identity: Option<Gsm0808TalkerIdentity>,
}

/// `gsm0808_create_uplink_reject_cmd`. As in C, a rejected priority can be alone, and a
/// receiver takes it for the current one, whose element is the same (TD-020).
pub fn gsm0808_create_uplink_reject_cmd(params: &Gsm0808UplinkRejectCmd) -> Option<Msgb> {
    let mut msg = start(MessageType::UplinkRejectCommand)?;
    gsm0808_enc_cause(&mut msg, params.cause).ok()?;
    let id = ElementId::TalkerPriority;
    put_option(&mut msg, id, params.current_talker_priority)?;
    put_option(&mut msg, id, params.rejected_talker_priority)?;
    put_talker(&mut msg, params.talker_identity.as_ref())?;
    finish(msg)
}

/// `gsm0808_create_uplink_release_cmd`. `cause` is as for [`gsm0808_enc_cause`].
pub fn gsm0808_create_uplink_release_cmd(cause: u16) -> Option<Msgb> {
    with_cause(MessageType::UplinkReleaseCommand, cause)
}

/// `struct gsm0808_uplink_seized_cmd`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808UplinkSeizedCmd {
    /// As for [`gsm0808_enc_cause`].
    pub cause: u16,
    /// `enum gsm0808_talker_priority`.
    pub talker_priority: Option<u8>,
    /// Whether the call is in emergency mode.
    pub emerg_set_ind_present: bool,
    /// Who talks.
    pub talker_identity: Option<Gsm0808TalkerIdentity>,
}

/// `gsm0808_create_uplink_seized_cmd`.
pub fn gsm0808_create_uplink_seized_cmd(params: &Gsm0808UplinkSeizedCmd) -> Option<Msgb> {
    let mut msg = start(MessageType::UplinkSeizedCommand)?;
    gsm0808_enc_cause(&mut msg, params.cause).ok()?;
    put_option(&mut msg, ElementId::TalkerPriority, params.talker_priority)?;
    put_emergency(&mut msg, params.emerg_set_ind_present)?;
    put_talker(&mut msg, params.talker_identity.as_ref())?;
    finish(msg)
}

/// `gsm0808_create_vgcs_additional_info`.
pub fn gsm0808_create_vgcs_additional_info(ti: &Gsm0808TalkerIdentity) -> Option<Msgb> {
    let mut msg = start(MessageType::VgcsAdditionalInformation)?;
    put_talker(&mut msg, Some(ti))?;
    finish(msg)
}

/// `struct gsm0808_vgcs_vbs_area_cell_info`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808VgcsVbsAreaCellInfo {
    /// The cells.
    pub cils: Gsm0808CellIdListSegment,
    /// `enum gsm0808_assignment_requirement`.
    pub ass_req: Option<u8>,
}

/// `gsm0808_create_vgcs_vbs_area_cell_info`. C gives the message the type of a VGCS/VBS
/// ASSIGNMENT REQUEST (LB-086). The segment is as in [`gsm0808_create_vgcs_vbs_assign_req`].
pub fn gsm0808_create_vgcs_vbs_area_cell_info(params: &Gsm0808VgcsVbsAreaCellInfo) -> Option<Msgb> {
    let mut msg = start(MessageType::VgcsVbsAreaCellInfo)?;
    let id = ElementId::CellIdentifierListSegment;
    put_segment(&mut msg, id, Some(&params.cils))?;
    put_option(&mut msg, ElementId::AssignmentRequirement, params.ass_req)?;
    finish(msg)
}

/// `struct gsm0808_vgcs_vbs_assign_stat`. The sequence numbers of these segments don't count:
/// their elements have none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808VgcsVbsAssignStat {
    /// The established cells.
    pub cils_est: Option<Gsm0808CellIdListSegment>,
    /// The cells to be established.
    pub cils_tbe: Option<Gsm0808CellIdListSegment>,
    /// The released cells.
    pub cils_rel: Option<Gsm0808CellIdListSegment>,
    /// The cells that can't be established.
    pub cils_ne: Option<Gsm0808CellIdListSegment>,
    /// `enum gsm0808_vgcs_vbs_cell_status`.
    pub cell_status: Option<u8>,
}

/// `gsm0808_create_vgcs_vbs_assign_stat`. The segments have the layout of TS 48.008, not C's
/// (LB-062, LB-064), and one of LAC-CIs or CIs gives `None`.
pub fn gsm0808_create_vgcs_vbs_assign_stat(params: &Gsm0808VgcsVbsAssignStat) -> Option<Msgb> {
    let mut msg = start(MessageType::VgcsVbsAssignmentStatus)?;
    for (id, cils) in [
        (
            ElementId::CellIdentifierListSegmentEstablished,
            &params.cils_est,
        ),
        (
            ElementId::CellIdentifierListSegmentToBeEstablished,
            &params.cils_tbe,
        ),
        (
            ElementId::CellIdentifierListSegmentReleased,
            &params.cils_rel,
        ),
        (
            ElementId::CellIdentifierListSegmentNotEstablished,
            &params.cils_ne,
        ),
    ] {
        put_segment(&mut msg, id, cils.as_ref())?;
    }
    if let Some(status) = params.cell_status {
        put_value(&mut msg, ElementId::VgcsVbsCellStatus, &[status])?;
    }
    finish(msg)
}

/// `gsm0808_create_vgcs_sms`, with the octets of `struct gsm0808_sms_to_vgcs`. C leaves out the
/// message type and gives the SMS the identifier of the VGCS/VBS Cell Status (LB-087).
pub fn gsm0808_create_vgcs_sms(sms: &[u8]) -> Option<Msgb> {
    let mut msg = start(MessageType::VgcsSms)?;
    put_value(&mut msg, ElementId::SmsToVgcs, sms)?;
    finish(msg)
}

/// `struct gsm0808_notification_data`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808NotificationData {
    /// The data, which C has room for 9 octets of.
    pub app_data: Vec<u8>,
    /// What it is.
    pub data_ident: Gsm0808DataIdentity,
    /// The digits of a number.
    pub msisdn: Option<Vec<u8>>,
}

/// `gsm0808_create_notification_data`. As in C, the data can have under the 9 octets that its
/// element has, and an MSISDN that [`gsm0808_enc_msisdn`] refuses is left out (TD-020). Data
/// of over 9 octets gives `None`.
pub fn gsm0808_create_notification_data(params: &Gsm0808NotificationData) -> Option<Msgb> {
    if params.app_data.len() > APP_DATA_MAXLEN {
        return None;
    }
    let mut msg = start(MessageType::NotificationData)?;
    put_value(&mut msg, ElementId::ApplicationData, &params.app_data)?;
    gsm0808_enc_data_identity(&mut msg, &params.data_ident).ok()?;
    if let Some(msisdn) = &params.msisdn {
        gsm0808_enc_msisdn(&mut msg, msisdn).ok()?;
    }
    finish(msg)
}

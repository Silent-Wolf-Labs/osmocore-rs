// SPDX-License-Identifier: GPL-3.0-or-later

//! C's builders of the messages about a connection and of DTAP, and what those of other
//! messages share with them.
//!
//! Each returns a message with the 512 octets of headroom and the L3 header that C gives it,
//! or `None` where C returns a null pointer. It's also `None` where C aborts, for a struct
//! its element encoder refuses, and where C sends a broken message: one with over 255 octets
//! after its header, whose length octet wraps in C (LB-078), and one with an element that
//! can't be encoded. The functions say which other C bugs they correct.

use std::fmt;
use std::net::SocketAddr;

use super::{
    Gsm0808CellIdList2, Gsm0808ChannelType, Gsm0808EncryptInfo, Gsm0808SpeechCodec, LCLS_NA,
    OsmoLcls, gsm0808_enc_aoip_trasp_addr, gsm0808_enc_cause, gsm0808_enc_cell_id_list2,
    gsm0808_enc_channel_type, gsm0808_enc_encrypt_info, gsm0808_enc_kc128, gsm0808_enc_lcls,
    gsm0808_enc_speech_codec_list2, gsm0808_enc_speech_codec2,
};
use crate::base::msgb::{Msgb, MsgbError};
use crate::compat::gsm48::{
    GSM_MI_TYPE_IMSI, GSM48_MID_MAX_SIZE, OsmoMobileIdentity, gsm48_generate_lai2,
    gsm48_generate_mid_from_imsi, osmo_mobile_identity_encode_buf,
};
use crate::compat::gsm23003::{OsmoCellGlobalId, OsmoPlmnId, c_text, osmo_plmn_to_bcd};
use crate::gsm::gsm0808::{
    BssapType, CauseClass, CauseCode, CellIdentifierKind, ElementId, MessageType,
};

/// C's `BSSMAP_MSG_SIZE`.
const SIZE: usize = 1024;
/// C's `BSSMAP_MSG_HEADROOM`.
const HEADROOM: usize = 512;
/// `GSM48_MI_SIZE`, the longest IMSI that paging takes.
const GSM48_MI_SIZE: usize = 32;
/// The digits C's `struct osmo_mobile_identity` has room for.
const IMSI_DIGITS: usize = 15;

/// A message with its type and no elements yet.
pub(super) fn start(message: MessageType) -> Option<Msgb> {
    let mut msg = Msgb::with_headroom(SIZE, HEADROOM).ok()?;
    msg.put_slice(&[message.code()]).ok()?;
    Some(msg)
}

pub(super) fn put_octet(msg: &mut Msgb, id: ElementId, octet: u8) -> Option<()> {
    msg.put_slice(&[id.code(), octet]).ok()
}

pub(super) fn put_value(msg: &mut Msgb, id: ElementId, value: &[u8]) -> Option<()> {
    msg.put_tlv(id.code(), value).ok()
}

/// Appends a one-octet element, if there's a value.
pub(super) fn put_option(msg: &mut Msgb, id: ElementId, octet: Option<u8>) -> Option<()> {
    octet.map_or(Some(()), |octet| put_octet(msg, id, octet))
}

/// Puts a header before the message, with the message's length after it.
fn push_header(msg: &mut Msgb, header: &[u8]) -> Result<(), MsgbError> {
    let len = u8::try_from(msg.data().len()).map_err(|_| MsgbError::ArithmeticOverflow)?;
    msg.push(header.len() + 1)?;
    let (start, rest) = msg.data_mut().split_at_mut(header.len());
    start.copy_from_slice(header);
    rest[0] = len;
    Ok(())
}

/// Puts the BSSAP header before the message, and the L3 header at it.
pub(super) fn finish(mut msg: Msgb) -> Option<Msgb> {
    push_header(&mut msg, &[BssapType::Management.code()]).ok()?;
    let offset = msg.data_offset();
    msg.set_layer_offset(3, Some(offset)).ok()?;
    Some(msg)
}

pub(super) fn plain(message: MessageType) -> Option<Msgb> {
    finish(start(message)?)
}

pub(super) fn with_cause(message: MessageType, cause: u16) -> Option<Msgb> {
    let mut msg = start(message)?;
    gsm0808_enc_cause(&mut msg, cause).ok()?;
    finish(msg)
}

/// Appends the codecs, if there are any to append.
pub(super) fn put_codecs(msg: &mut Msgb, scl: Option<&[Gsm0808SpeechCodec]>) -> Option<()> {
    let Some(scl) = scl else { return Some(()) };
    let rc = gsm0808_enc_speech_codec_list2(msg, scl).ok()?;
    (rc >= 0).then_some(())
}

pub(super) fn put_address(msg: &mut Msgb, ss: Option<&SocketAddr>) -> Option<()> {
    let Some(ss) = ss else { return Some(()) };
    (gsm0808_enc_aoip_trasp_addr(msg, ss) > 0).then_some(())
}

pub(super) fn put_codec(msg: &mut Msgb, sc: Option<&Gsm0808SpeechCodec>) -> Option<()> {
    let Some(sc) = sc else { return Some(()) };
    (gsm0808_enc_speech_codec2(msg, sc).ok()? >= 0).then_some(())
}

pub(super) fn put_call_id(msg: &mut Msgb, ci: Option<u32>) -> Option<()> {
    let Some(ci) = ci else { return Some(()) };
    let id = ElementId::CallIdentifier.code();
    msg.put_tv_fixed(id, &ci.to_le_bytes()).ok()
}

/// Appends an IMSI that nothing checks (TD-019): its first 16 characters, with 0 for any that
/// isn't a hex digit. C aborts for over 32.
pub(super) fn put_unchecked_imsi(msg: &mut Msgb, imsi: &[u8]) -> Option<()> {
    if c_text(imsi).len() > GSM48_MI_SIZE {
        return None;
    }
    let mut mid = [0; GSM48_MID_MAX_SIZE];
    let len = usize::try_from(gsm48_generate_mid_from_imsi(&mut mid, imsi)).ok()?;
    msg.put_tlv(ElementId::Imsi.code(), &mid[2..len]).ok()
}

/// `gsm0808_create_layer3_2`: the layer 3 message, from its L3 header, with the cell's CGI and
/// the codecs the BSS supports.
pub fn gsm0808_create_layer3_2(
    msg_l3: &[u8],
    cell: &OsmoCellGlobalId,
    scl: Option<&[Gsm0808SpeechCodec]>,
) -> Option<Msgb> {
    let mut msg = start(MessageType::CompleteLayer3Information)?;
    let mut lai = [0; 5];
    gsm48_generate_lai2(&mut lai, &cell.lai);
    let kind = [CellIdentifierKind::Cgi.code()];
    let value = [&kind[..], &lai, &cell.cell_identity.to_be_bytes()].concat();
    msg.put_tlv(ElementId::CellIdentifier.code(), &value).ok()?;
    msg.put_tlv(ElementId::Layer3Information.code(), msg_l3)
        .ok()?;
    put_codecs(&mut msg, scl)?;
    finish(msg)
}

/// `gsm0808_create_reset`, whose cause is always equipment failure.
pub fn gsm0808_create_reset() -> Option<Msgb> {
    let cause = CauseCode::EquipmentFailure.code();
    with_cause(MessageType::Reset, cause.into())
}

/// `gsm0808_create_reset_ack`.
pub fn gsm0808_create_reset_ack() -> Option<Msgb> {
    plain(MessageType::ResetAcknowledge)
}

/// `gsm0808_create_clear_rqst`. As in C, nothing checks that this is a one-octet cause
/// (TD-018).
pub fn gsm0808_create_clear_rqst(cause: u8) -> Option<Msgb> {
    with_cause(MessageType::ClearRequest, cause.into())
}

/// `gsm0808_create_clear_complete`.
pub fn gsm0808_create_clear_complete() -> Option<Msgb> {
    plain(MessageType::ClearComplete)
}

/// `gsm0808_create_clear_command`, which has the L3 header after the BSSAP header, unlike the
/// other builders.
pub fn gsm0808_create_clear_command(cause: u8) -> Option<Msgb> {
    let mut msg = gsm0808_create_clear_command2(cause, false)?;
    let offset = msg.data_offset() + 2;
    msg.set_layer_offset(3, Some(offset)).ok()?;
    Some(msg)
}

/// `gsm0808_create_clear_command2`, with or without the CSFB Indication.
pub fn gsm0808_create_clear_command2(cause: u8, csfb_ind: bool) -> Option<Msgb> {
    let mut msg = start(MessageType::ClearCommand)?;
    gsm0808_enc_cause(&mut msg, cause.into()).ok()?;
    if csfb_ind {
        msg.put_slice(&[ElementId::CsfbIndication.code()]).ok()?;
    }
    finish(msg)
}

/// `struct gsm0808_cipher_mode_command`. Its `*_present` flags are the options here, and its
/// `Debug` output doesn't show the keys.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Gsm0808CipherModeCommand {
    /// The algorithms and the key.
    pub ei: Gsm0808EncryptInfo,
    /// The octet of the Cipher Response Mode.
    pub cipher_response_mode: Option<u8>,
    /// The key for A5/4.
    pub kc128: Option<[u8; 16]>,
}

impl fmt::Debug for Gsm0808CipherModeCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Gsm0808CipherModeCommand")
            .field("ei", &self.ei)
            .field("cipher_response_mode", &self.cipher_response_mode)
            .field("kc128_present", &self.kc128.is_some())
            .finish()
    }
}

/// `gsm0808_create_cipher`: [`gsm0808_create_cipher2`] without a Kc128.
pub fn gsm0808_create_cipher(
    ei: &Gsm0808EncryptInfo,
    cipher_response_mode: Option<u8>,
) -> Option<Msgb> {
    gsm0808_create_cipher2(&Gsm0808CipherModeCommand {
        ei: ei.clone(),
        cipher_response_mode,
        kc128: None,
    })
}

/// `gsm0808_create_cipher2`. As in C, A5/4 may be permitted without a Kc128 (TD-018).
pub fn gsm0808_create_cipher2(cmc: &Gsm0808CipherModeCommand) -> Option<Msgb> {
    let mut msg = start(MessageType::CipherModeCommand)?;
    gsm0808_enc_encrypt_info(&mut msg, &cmc.ei).ok()?;
    if let Some(mode) = cmc.cipher_response_mode {
        put_octet(&mut msg, ElementId::CipherResponseMode, mode)?;
    }
    if let Some(kc128) = &cmc.kc128 {
        gsm0808_enc_kc128(&mut msg, kc128).ok()?;
    }
    finish(msg)
}

/// `gsm0808_create_cipher_complete`: `layer3` is the mobile station's message from its L3
/// header, and an `alg_id` of 0 leaves out the algorithm.
///
/// The message has the octets of `layer3` from the third, as TS 48.008 3.1.14.1 asks. C puts
/// in all of them (LB-077), **and osmo-msc relies on that**. As in C, the L4 header is at the
/// end of that element.
pub fn gsm0808_create_cipher_complete(layer3: Option<&[u8]>, alg_id: u8) -> Option<Msgb> {
    let mut msg = start(MessageType::CipherModeComplete)?;
    if let Some(contents @ [_, ..]) = layer3.and_then(|layer3| layer3.get(2..)) {
        msg.put_tlv(ElementId::Layer3MessageContents.code(), contents)
            .ok()?;
        let end = msg.tail_offset();
        msg.set_layer_offset(4, Some(end)).ok()?;
    }
    if alg_id > 0 {
        put_octet(&mut msg, ElementId::ChosenEncryptionAlgorithm, alg_id)?;
    }
    finish(msg)
}

/// `gsm0808_create_cipher_reject`.
pub fn gsm0808_create_cipher_reject(cause: u8) -> Option<Msgb> {
    with_cause(MessageType::CipherModeReject, cause.into())
}

/// `gsm0808_create_cipher_reject_ext`, with the second octet of a national cause.
pub fn gsm0808_create_cipher_reject_ext(class: CauseClass, ext: u8) -> Option<Msgb> {
    let cause = u16::from_be_bytes([0x80 | class.code() << 4, ext]);
    with_cause(MessageType::CipherModeReject, cause)
}

/// `gsm0808_create_classmark_request`.
pub fn gsm0808_create_classmark_request() -> Option<Msgb> {
    plain(MessageType::ClassmarkRequest)
}

/// `gsm0808_create_classmark_update`. As in C, nothing checks the lengths against those of
/// the classmarks (TD-018).
pub fn gsm0808_create_classmark_update(cm2: &[u8], cm3: Option<&[u8]>) -> Option<Msgb> {
    let mut msg = start(MessageType::ClassmarkUpdate)?;
    msg.put_tlv(ElementId::ClassmarkInformationType2.code(), cm2)
        .ok()?;
    if let Some(cm3) = cm3 {
        msg.put_tlv(ElementId::ClassmarkInformationType3.code(), cm3)
            .ok()?;
    }
    finish(msg)
}

/// `gsm0808_create_sapi_reject_cause`. `cause` is as for [`gsm0808_enc_cause`].
pub fn gsm0808_create_sapi_reject_cause(link_id: u8, cause: u16) -> Option<Msgb> {
    let mut msg = start(MessageType::SapiNReject)?;
    put_octet(&mut msg, ElementId::Dlci, link_id)?;
    gsm0808_enc_cause(&mut msg, cause).ok()?;
    finish(msg)
}

/// `gsm0808_create_lcls_conn_ctrl`. 0xff leaves an element out, and `None` is for two of them.
pub fn gsm0808_create_lcls_conn_ctrl(config: u8, control: u8) -> Option<Msgb> {
    if config == LCLS_NA && control == LCLS_NA {
        return None;
    }
    let mut msg = start(MessageType::LclsConnectControl)?;
    if config != LCLS_NA {
        put_octet(&mut msg, ElementId::LclsConfiguration, config)?;
    }
    if control != LCLS_NA {
        put_octet(&mut msg, ElementId::LclsConnectionStatusControl, control)?;
    }
    finish(msg)
}

/// `gsm0808_create_lcls_conn_ctrl_ack`. As in C, 0xff is written like any other status
/// (TD-018).
pub fn gsm0808_create_lcls_conn_ctrl_ack(status: u8) -> Option<Msgb> {
    let mut msg = start(MessageType::LclsConnectControlAck)?;
    put_octet(&mut msg, ElementId::LclsBssStatus, status)?;
    finish(msg)
}

/// `gsm0808_create_lcls_notification`: the status, or instead of it a request to end local
/// switching. C sends both for a request, though TS 48.008 3.2.1.93 allows only one (LB-080).
pub fn gsm0808_create_lcls_notification(status: u8, break_req: bool) -> Option<Msgb> {
    let mut msg = start(MessageType::LclsNotification)?;
    if break_req {
        msg.put_slice(&[ElementId::LclsBreakRequest.code()]).ok()?;
    } else {
        put_octet(&mut msg, ElementId::LclsBssStatus, status)?;
    }
    finish(msg)
}

/// `gsm0808_create_ass`: [`gsm0808_create_ass2`] without a Kc128 and LCLS.
pub fn gsm0808_create_ass(
    ct: &Gsm0808ChannelType,
    cic: Option<u16>,
    ss: Option<&SocketAddr>,
    scl: Option<&[Gsm0808SpeechCodec]>,
    ci: Option<u32>,
) -> Option<Msgb> {
    gsm0808_create_ass2(ct, cic, ss, scl, ci, None, None)
}

/// `gsm0808_create_ass2`. C sends a broken element for LCLS with an invalid Global Call
/// Reference (LB-073). This returns `None`.
pub fn gsm0808_create_ass2(
    ct: &Gsm0808ChannelType,
    cic: Option<u16>,
    ss: Option<&SocketAddr>,
    scl: Option<&[Gsm0808SpeechCodec]>,
    ci: Option<u32>,
    kc: Option<&[u8; 16]>,
    lcls: Option<&OsmoLcls>,
) -> Option<Msgb> {
    let mut msg = start(MessageType::AssignmentRequest)?;
    gsm0808_enc_channel_type(&mut msg, ct).ok()?;
    if let Some(cic) = cic {
        let id = ElementId::CircuitIdentityCode.code();
        msg.put_tv_fixed(id, &cic.to_be_bytes()).ok()?;
    }
    put_address(&mut msg, ss)?;
    put_codecs(&mut msg, scl)?;
    put_call_id(&mut msg, ci)?;
    if let Some(kc) = kc {
        gsm0808_enc_kc128(&mut msg, kc).ok()?;
    }
    if let Some(lcls) = lcls {
        // 0 is also the length of no elements.
        let len = gsm0808_enc_lcls(&mut msg, lcls).ok()?;
        if len == 0 && lcls.gcr_available {
            return None;
        }
    }
    finish(msg)
}

/// `gsm0808_create_assignment_completed`: [`gsm0808_create_ass_compl`] for TDM.
pub fn gsm0808_create_assignment_completed(
    rr_cause: u8,
    chosen_channel: u8,
    encr_alg_id: u8,
    speech_mode: u8,
) -> Option<Msgb> {
    gsm0808_create_ass_compl(
        rr_cause,
        chosen_channel,
        encr_alg_id,
        speech_mode,
        None,
        None,
        None,
    )
}

/// `gsm0808_create_ass_compl`: [`gsm0808_create_ass_compl2`] without an LCLS status.
pub fn gsm0808_create_ass_compl(
    rr_cause: u8,
    chosen_channel: u8,
    encr_alg_id: u8,
    speech_mode: u8,
    ss: Option<&SocketAddr>,
    sc: Option<&Gsm0808SpeechCodec>,
    scl: Option<&[Gsm0808SpeechCodec]>,
) -> Option<Msgb> {
    gsm0808_create_ass_compl2(
        rr_cause,
        chosen_channel,
        encr_alg_id,
        speech_mode,
        ss,
        sc,
        scl,
        LCLS_NA,
    )
}

/// `gsm0808_create_ass_compl2`. An algorithm or speech mode of 0 and an LCLS status of 0xff
/// leave out their elements.
#[expect(clippy::too_many_arguments, reason = "C's arguments")]
pub fn gsm0808_create_ass_compl2(
    rr_cause: u8,
    chosen_channel: u8,
    encr_alg_id: u8,
    speech_mode: u8,
    ss: Option<&SocketAddr>,
    sc: Option<&Gsm0808SpeechCodec>,
    scl: Option<&[Gsm0808SpeechCodec]>,
    lcls_bss_status: u8,
) -> Option<Msgb> {
    let mut msg = start(MessageType::AssignmentComplete)?;
    put_octet(&mut msg, ElementId::RrCause, rr_cause)?;
    put_octet(&mut msg, ElementId::ChosenChannel, chosen_channel)?;
    if encr_alg_id > 0 {
        put_octet(&mut msg, ElementId::ChosenEncryptionAlgorithm, encr_alg_id)?;
    }
    if speech_mode != 0 {
        put_octet(&mut msg, ElementId::SpeechVersion, speech_mode)?;
    }
    put_address(&mut msg, ss)?;
    put_codec(&mut msg, sc)?;
    put_codecs(&mut msg, scl)?;
    if lcls_bss_status != LCLS_NA {
        put_octet(&mut msg, ElementId::LclsBssStatus, lcls_bss_status)?;
    }
    finish(msg)
}

/// `gsm0808_create_assignment_failure`: [`gsm0808_create_ass_fail`] for TDM.
pub fn gsm0808_create_assignment_failure(cause: u8, rr_cause: Option<u8>) -> Option<Msgb> {
    gsm0808_create_ass_fail(cause, rr_cause, None)
}

/// `gsm0808_create_ass_fail`.
pub fn gsm0808_create_ass_fail(
    cause: u8,
    rr_cause: Option<u8>,
    scl: Option<&[Gsm0808SpeechCodec]>,
) -> Option<Msgb> {
    let mut msg = start(MessageType::AssignmentFailure)?;
    gsm0808_enc_cause(&mut msg, cause.into()).ok()?;
    if let Some(rr_cause) = rr_cause {
        put_octet(&mut msg, ElementId::RrCause, rr_cause)?;
    }
    put_codecs(&mut msg, scl)?;
    finish(msg)
}

/// `gsm0808_create_paging2`. Of `chan_needed` only the low two bits count.
///
/// As in C, nothing checks the IMSI (TD-019): it takes the first 16 characters, and any that
/// isn't a hex digit as 0. C aborts for over 32.
pub fn gsm0808_create_paging2(
    imsi: &[u8],
    tmsi: Option<u32>,
    cil: &Gsm0808CellIdList2,
    chan_needed: Option<u8>,
) -> Option<Msgb> {
    let mut msg = start(MessageType::Paging)?;
    put_unchecked_imsi(&mut msg, imsi)?;
    if let Some(tmsi) = tmsi {
        msg.put_tlv(ElementId::Tmsi.code(), &tmsi.to_be_bytes())
            .ok()?;
    }
    gsm0808_enc_cell_id_list2(&mut msg, cil).ok()?;
    if let Some(chan_needed) = chan_needed {
        put_octet(&mut msg, ElementId::ChannelNeeded, chan_needed & 3)?;
    }
    finish(msg)
}

/// `gsm0808_create_common_id`. `None` is for an IMSI that isn't 6 to 15 decimal digits. C
/// cuts a longer one to 15 and sends what is another subscriber's (LB-081).
pub fn gsm0808_create_common_id(
    imsi: &[u8],
    selected_plmn_id: Option<&OsmoPlmnId>,
    last_used_eutran_plmn_id: Option<&OsmoPlmnId>,
) -> Option<Msgb> {
    let imsi = c_text(imsi);
    if imsi.len() > IMSI_DIGITS {
        return None;
    }
    let mut msg = start(MessageType::CommonId)?;
    let identity = OsmoMobileIdentity::with_digits(GSM_MI_TYPE_IMSI, imsi);
    let mut value = [0; GSM48_MID_MAX_SIZE];
    let rc = osmo_mobile_identity_encode_buf(Some(&mut value), Some(&identity), false);
    let len = usize::try_from(rc).ok()?;
    msg.put_tlv(ElementId::Imsi.code(), &value[..len]).ok()?;
    for (id, plmn) in [
        (ElementId::SelectedPlmnId, selected_plmn_id),
        (ElementId::LastUsedEutranPlmnId, last_used_eutran_plmn_id),
    ] {
        if let Some(plmn) = plmn {
            let mut bcd = [0; 3];
            osmo_plmn_to_bcd(&mut bcd, plmn);
            msg.put_tv_fixed(id.code(), &bcd).ok()?;
        }
    }
    finish(msg)
}

/// `gsm0808_prepend_dtap_header`: puts the header before the message in `msg`.
///
/// Fails for a message without 3 octets of headroom, for which C aborts, or of over 255
/// octets, for which C's length octet wraps (LB-078). `msg` then stays as it was.
pub fn gsm0808_prepend_dtap_header(msg: &mut Msgb, link_id: u8) -> Result<(), MsgbError> {
    push_header(msg, &[BssapType::Dtap.code(), link_id])
}

/// `gsm0808_create_dtap`: the layer 3 message, from its L3 header, with a DTAP header. C cuts
/// one of over 255 octets (LB-078).
pub fn gsm0808_create_dtap(msg_l3: &[u8], link_id: u8) -> Option<Msgb> {
    let mut msg = Msgb::with_headroom(SIZE, HEADROOM).ok()?;
    let len = u8::try_from(msg_l3.len()).ok()?;
    msg.put_slice(&[BssapType::Dtap.code(), link_id, len])
        .ok()?;
    msg.put_slice(msg_l3).ok()?;
    let offset = msg.data_offset();
    msg.set_layer_offset(3, Some(offset)).ok()?;
    Some(msg)
}

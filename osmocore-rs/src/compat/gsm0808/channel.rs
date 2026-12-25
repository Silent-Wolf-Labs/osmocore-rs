// SPDX-License-Identifier: GPL-3.0-or-later

//! C's functions for the elements that describe a channel: AoIP addresses, speech codecs,
//! the Channel Type, AMR configurations, encryption, the Call Identifier and LCLS.
//!
//! The functions say where they correct a C bug. The texts are `String`s, so none of them is
//! another call's, as with C's buffers (LB-074).

use std::borrow::Cow;
use std::fmt;
use std::net::SocketAddr;

use super::{EINVAL, LCLS_NA, gsm0808_lcls_config_name, gsm0808_lcls_control_name, value_string};
use crate::base::msgb::Msgb;
use crate::compat::gsm29205::{OsmoGcrParsed, gcr_octets, osmo_dec_gcr};
use crate::gsm::gsm0808::{
    AmrCodec, AmrConfigurations, AmrMode, AmrModes, AoipTransportAddress, CallIdentifier, Codec,
    ElementId, PermittedSpeech, SpeechCodecType,
};
use crate::gsm::tlv::{TlvError, TlvParsed};

const ENOENT: i32 = -2;
const EOVERFLOW: i32 = -75;
const ENOTSUP: i32 = -95;

/// `GSM0808_CHAN_SPEECH`.
pub const GSM0808_CHAN_SPEECH: u8 = 1;
/// `GSM0808_CHAN_DATA`.
pub const GSM0808_CHAN_DATA: u8 = 2;
/// `GSM0808_CHAN_SIGN`.
pub const GSM0808_CHAN_SIGN: u8 = 3;
/// `GSM0808_CHAN_SPEECH_CTM_TEXT_TELEPHONY`.
pub const GSM0808_CHAN_SPEECH_CTM_TEXT_TELEPHONY: u8 = 4;

/// `CH_TYPE_PERM_SPCH_MAXLEN`.
pub const CH_TYPE_PERM_SPCH_MAXLEN: usize = 9;
/// `ENCRY_INFO_KEY_MAXLEN`.
pub const ENCRY_INFO_KEY_MAXLEN: usize = 252;
/// `ENCRY_INFO_PERM_ALGO_MAXLEN`.
pub const ENCRY_INFO_PERM_ALGO_MAXLEN: usize = 8;

/// Why a Channel Type or Encryption Information element wasn't written. C aborts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChannelEncodeError {
    /// The struct has a value that C asserts it doesn't have.
    Invalid,
    /// The message has no room.
    Tlv(TlvError),
}

impl fmt::Display for ChannelEncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid => f.write_str("the element can't have these values"),
            Self::Tlv(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ChannelEncodeError {}

impl From<TlvError> for ChannelEncodeError {
    fn from(error: TlvError) -> Self {
        Self::Tlv(error)
    }
}

/// Appends an element and returns its length.
fn put_element(msg: &mut Msgb, id: ElementId, value: &[u8]) -> Result<u8, TlvError> {
    msg.put_tlv(id.code(), value)?;
    // No element here is longer than 255 octets with its header, but a codec list, whose
    // length C returns in an int.
    Ok((value.len() + 2) as u8)
}

/// `gsm0808_enc_aoip_trasp_addr`: returns the octets added, or 0 without room. C aborts for
/// an address that is neither IPv4 nor IPv6, which a [`SocketAddr`] always is.
pub fn gsm0808_enc_aoip_trasp_addr(msg: &mut Msgb, ss: &SocketAddr) -> u8 {
    let value = AoipTransportAddress(*ss).encode();
    if msg.tailroom() < value.len() as i32 + 2 {
        return 0;
    }
    put_element(msg, ElementId::AoipTransportLayerAddress, &value).unwrap_or(0)
}

/// `gsm0808_dec_aoip_trasp_addr`: returns the octets read, or -22 for a wrong length, which
/// clears the address unless the element is empty.
pub fn gsm0808_dec_aoip_trasp_addr(ss: &mut Option<SocketAddr>, elem: &[u8]) -> i32 {
    if elem.is_empty() {
        return EINVAL;
    }
    *ss = AoipTransportAddress::decode(elem)
        .ok()
        .map(|address| address.0);
    ss.map_or(EINVAL, |_| elem.len() as i32)
}

/// `gsm0808_dec_osmux_cid`: returns 1, or -22 for any other length.
pub fn gsm0808_dec_osmux_cid(cid: &mut u8, elem: &[u8]) -> i32 {
    let &[value] = elem else {
        return EINVAL;
    };
    *cid = value;
    1
}

/// `gsm0808_dec_call_id`: returns 4, or -22 for any other length.
pub fn gsm0808_dec_call_id(ci: &mut u32, elem: &[u8]) -> i32 {
    let Ok(value) = elem.try_into() else {
        return EINVAL;
    };
    *ci = CallIdentifier::decode(value).0;
    4
}

/// `struct gsm0808_speech_codec`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808SpeechCodec {
    /// Compressed speech over IP.
    pub fi: bool,
    /// PCM over IP.
    pub pi: bool,
    /// PCM over TDM.
    pub pt: bool,
    /// Tandem Free Operation.
    pub tf: bool,
    /// `enum gsm0808_speech_codec_type`, or any other octet.
    pub codec_type: u8,
    /// The configuration, with S0 to S15 in bits 0 to 15.
    pub cfg: u16,
}

/// Octets of configuration that follow a codec type, or `None` for an unknown type.
fn configuration_len(codec_type: u8) -> Option<usize> {
    Some(match SpeechCodecType::from_code(codec_type)? {
        SpeechCodecType::Fr1 | SpeechCodecType::Fr2 | SpeechCodecType::Hr1 => 0,
        SpeechCodecType::Fr4
        | SpeechCodecType::Fr5
        | SpeechCodecType::Hr4
        | SpeechCodecType::CsData => 1,
        SpeechCodecType::Fr3 | SpeechCodecType::Hr3 | SpeechCodecType::Hr6 => 2,
    })
}

/// The encoding of one codec, or `None` where C returns -22.
fn codec_octets(sc: &Gsm0808SpeechCodec) -> Option<Vec<u8>> {
    let len = configuration_len(sc.codec_type)?;
    let cfg = sc.cfg.to_le_bytes();
    if cfg[len..].iter().any(|octet| *octet != 0) {
        return None;
    }
    let flags =
        u8::from(sc.fi) << 7 | u8::from(sc.pi) << 6 | u8::from(sc.pt) << 5 | u8::from(sc.tf) << 4;
    let mut octets = match sc.codec_type {
        simple @ 0..0x0f => vec![flags | simple],
        extended => vec![flags | 0x0f, extended],
    };
    octets.extend(&cfg[..len]);
    Some(octets)
}

/// `gsm0808_enc_speech_codec2`: returns the octets added, or -22 for an unknown type or a
/// configuration longer than the type has.
///
/// On an error C leaves a part of the element in the message (TD-016). This leaves nothing.
pub fn gsm0808_enc_speech_codec2(msg: &mut Msgb, sc: &Gsm0808SpeechCodec) -> Result<i32, TlvError> {
    let Some(value) = codec_octets(sc) else {
        return Ok(EINVAL);
    };
    put_element(msg, ElementId::SpeechCodec, &value).map(i32::from)
}

/// `gsm0808_dec_speech_codec`: returns the octets read, or -22 for a codec that's cut off or
/// has an unknown type. What was read by then stays in `sc`, and octets after it are ignored.
pub fn gsm0808_dec_speech_codec(sc: &mut Gsm0808SpeechCodec, elem: &[u8]) -> i32 {
    let Some((&header, rest)) = elem.split_first() else {
        return EINVAL;
    };
    *sc = Gsm0808SpeechCodec::default();
    let (codec_type, rest) = match (header & 0x0f, rest) {
        (0x0f, []) => return EINVAL,
        (0x0f, [extended, rest @ ..]) => (*extended, rest),
        (simple, rest) => (simple, rest),
    };
    *sc = Gsm0808SpeechCodec {
        fi: header & 0x80 != 0,
        pi: header & 0x40 != 0,
        pt: header & 0x20 != 0,
        tf: header & 0x10 != 0,
        codec_type,
        cfg: 0,
    };
    let Some(configuration) = configuration_len(codec_type).and_then(|len| rest.get(..len)) else {
        return EINVAL;
    };
    let mut cfg = [0; 2];
    cfg[..configuration.len()].copy_from_slice(configuration);
    sc.cfg = u16::from_le_bytes(cfg);
    (elem.len() - rest.len() + configuration.len()) as i32
}

/// `gsm0808_enc_speech_codec_list2`: returns the octets added, -22 for a codec
/// [`gsm0808_enc_speech_codec2`] refuses, or -75 if they need over 255 octets. An error
/// leaves the message as it was, unlike in C (TD-016).
pub fn gsm0808_enc_speech_codec_list2(
    msg: &mut Msgb,
    scl: &[Gsm0808SpeechCodec],
) -> Result<i32, TlvError> {
    let mut value = Vec::new();
    for sc in scl {
        let Some(octets) = codec_octets(sc) else {
            return Ok(EINVAL);
        };
        value.extend(octets);
        if value.len() > 0xff {
            return Ok(EOVERFLOW);
        }
    }
    msg.put_tlv(ElementId::SpeechCodecList.code(), &value)?;
    Ok(value.len() as i32 + 2)
}

/// `gsm0808_dec_speech_codec_list`: returns the octets read. If a codec can't be read it
/// returns -22, and the list is empty.
pub fn gsm0808_dec_speech_codec_list(scl: &mut Vec<Gsm0808SpeechCodec>, elem: &[u8]) -> i32 {
    scl.clear();
    let mut rest = elem;
    while !rest.is_empty() {
        let mut sc = Gsm0808SpeechCodec::default();
        let Ok(len @ 1..) = usize::try_from(gsm0808_dec_speech_codec(&mut sc, rest)) else {
            scl.clear();
            return EINVAL;
        };
        scl.push(sc);
        rest = &rest[len..];
    }
    elem.len() as i32
}

/// `gsm0808_chan_type_to_speech_codec`: the codec type of a permitted speech version, or -22.
pub fn gsm0808_chan_type_to_speech_codec(perm_spch: u8) -> i32 {
    PermittedSpeech::from_code(perm_spch)
        .and_then(Codec::from_permitted_speech)
        .map_or(EINVAL, |codec| i32::from(codec.codec_type().code()))
}

/// `gsm0808_speech_codec_from_chan_type`: the codec of a permitted speech version, over IP
/// and with every configuration. Returns 0, or -22 with `sc` cleared.
pub fn gsm0808_speech_codec_from_chan_type(sc: &mut Gsm0808SpeechCodec, perm_spch: u8) -> i32 {
    *sc = Gsm0808SpeechCodec::default();
    let codec = PermittedSpeech::from_code(perm_spch).and_then(Codec::from_permitted_speech);
    let Some(codec) = codec else {
        return EINVAL;
    };
    sc.fi = true;
    sc.codec_type = codec.codec_type().code();
    sc.cfg = match codec {
        Codec::Amr(_, configurations) => configurations.0,
        Codec::AmrWb(_, configurations) => u16::from(configurations),
        _ => 0,
    };
    0
}

/// `struct gsm0808_channel_type`. Its `*_is_set` flags are the options here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808ChannelType {
    /// `GSM0808_CHAN_*`.
    pub ch_indctr: u8,
    /// `enum gsm0808_channel_type_rate`.
    pub ch_rate_type: u8,
    /// The permitted speech versions, which C has room for 9 of.
    pub perm_spch: Vec<u8>,
    /// Whether the data service is transparent.
    pub data_transparent: bool,
    /// The code of the data rate.
    pub data_rate: u8,
    /// The radio interface rates allowed.
    pub data_rate_allowed: Option<u8>,
    /// `enum gsm0808_channel_type_asym_pref`. It's written only with `data_rate_allowed`
    /// (TD-015).
    pub data_asym_pref: Option<u8>,
}

/// `gsm0808_enc_channel_type`: returns the octets added.
///
/// As in C, an element without speech versions is written, though
/// [`gsm0808_dec_channel_type`] refuses it (TD-015). C aborts for over 9 speech versions, an
/// unknown indicator, and a transparent service with allowed rates.
pub fn gsm0808_enc_channel_type(
    msg: &mut Msgb,
    ct: &Gsm0808ChannelType,
) -> Result<u8, ChannelEncodeError> {
    if ct.perm_spch.len() > CH_TYPE_PERM_SPCH_MAXLEN {
        return Err(ChannelEncodeError::Invalid);
    }
    let mut value = vec![ct.ch_indctr, ct.ch_rate_type];
    match ct.ch_indctr {
        GSM0808_CHAN_DATA => {
            let service = ct.data_rate | if ct.data_transparent { 0 } else { 0x40 };
            match (ct.data_rate_allowed, ct.data_asym_pref) {
                (None, _) => value.push(service),
                (Some(_), _) if ct.data_transparent => return Err(ChannelEncodeError::Invalid),
                (Some(allowed), None) => value.extend([service | 0x80, allowed]),
                (Some(allowed), Some(asymmetry)) => {
                    value.extend([service | 0x80, allowed | 0x80, asymmetry << 5]);
                }
            }
        }
        GSM0808_CHAN_SPEECH | GSM0808_CHAN_SPEECH_CTM_TEXT_TELEPHONY => {
            if let Some((last, others)) = ct.perm_spch.split_last() {
                value.extend(others.iter().map(|version| version | 0x80));
                value.push(*last);
            }
        }
        GSM0808_CHAN_SIGN => value.push(0),
        _ => return Err(ChannelEncodeError::Invalid),
    }
    Ok(put_element(msg, ElementId::ChannelType, &value)?)
}

/// `gsm0808_dec_channel_type`: returns the octets read. That leaves out the spare octet of a
/// signalling channel, and any additional octets.
///
/// Returns -22 for under 3 octets or a transparent service that's extended, -75 for a cut-off
/// element and -95 for an unknown indicator. Below 3 octets `ct` stays as it was, otherwise it
/// has what was read, but no speech versions.
///
/// Three C bugs are corrected: the asymmetry preference comes from its own bits (LB-069), the
/// ninth speech version is the last even if it says otherwise (LB-070), and additional octets
/// aren't an error (LB-071).
pub fn gsm0808_dec_channel_type(ct: &mut Gsm0808ChannelType, elem: &[u8]) -> i32 {
    let &[indicator, ch_rate_type, ref octets @ ..] = elem else {
        return EINVAL;
    };
    let &[first, ref extension @ ..] = octets else {
        return EINVAL;
    };
    *ct = Gsm0808ChannelType {
        ch_indctr: indicator & 0x0f,
        ch_rate_type,
        ..Gsm0808ChannelType::default()
    };
    match ct.ch_indctr {
        GSM0808_CHAN_DATA => {
            ct.data_transparent = first & 0x40 == 0;
            ct.data_rate = first & 0x3f;
            if first & 0x80 == 0 {
                return 3;
            }
            if ct.data_transparent {
                return EINVAL;
            }
            let Some(allowed) = extension.first() else {
                return EOVERFLOW;
            };
            ct.data_rate_allowed = Some(allowed & 0x7f);
            if allowed & 0x80 == 0 {
                return 4;
            }
            let Some(asymmetry) = extension.get(1) else {
                return EOVERFLOW;
            };
            ct.data_asym_pref = Some(asymmetry >> 5 & 3);
            5
        }
        GSM0808_CHAN_SPEECH | GSM0808_CHAN_SPEECH_CTM_TEXT_TELEPHONY => {
            let room = &octets[..octets.len().min(CH_TYPE_PERM_SPCH_MAXLEN)];
            let count = match room.iter().position(|octet| octet & 0x80 == 0) {
                Some(last) => last + 1,
                None if room.len() == CH_TYPE_PERM_SPCH_MAXLEN => room.len(),
                None => return EOVERFLOW,
            };
            ct.perm_spch = room[..count].iter().map(|octet| octet & 0x7f).collect();
            count as i32 + 2
        }
        GSM0808_CHAN_SIGN => 2,
        _ => ENOTSUP,
    }
}

fn hex(octets: &[u8], separator: &str) -> String {
    octets
        .iter()
        .map(|octet| format!("{octet:02x}{separator}"))
        .collect()
}

/// `gsm0808_channel_type_name`.
pub fn gsm0808_channel_type_name(ct: &Gsm0808ChannelType) -> String {
    format!(
        "ch_indctr=0x{:x} ch_rate_type=0x{:x} perm_spch={}",
        ct.ch_indctr,
        ct.ch_rate_type,
        hex(&ct.perm_spch, " ")
    )
}

/// `gsm0808_amr_modes_from_cfg`: the modes of configuration S`s_bit`, none for a reserved one
/// or a number over 15, for which C reads past its table.
pub fn gsm0808_amr_modes_from_cfg(full_rate: bool, s_bit: u8) -> u8 {
    let codec = if full_rate {
        AmrCodec::Fr
    } else {
        AmrCodec::Hr
    };
    AmrConfigurations::modes_of(s_bit, codec).map_or(0, |modes| modes.0)
}

/// `gsm0808_amr_mode_name`.
pub fn gsm0808_amr_mode_name(mode: u8) -> Cow<'static, str> {
    value_string(AmrMode::from_code(mode).map(AmrMode::name), mode)
}

/// `struct gsm48_multi_rate_conf`, with its `m4_75` to `m12_2` in one set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm48MultiRateConf {
    /// The version of the speech codec, 3 bits.
    pub ver: u8,
    /// Noise suppression control.
    pub nscb: bool,
    /// Whether `smod` says which mode comes first.
    pub icmi: bool,
    /// A spare bit.
    pub spare: bool,
    /// The mode that comes first, 2 bits.
    pub smod: u8,
    /// The modes.
    pub modes: AmrModes,
}

impl Gsm48MultiRateConf {
    /// The two octets of the C struct.
    pub const fn to_octets(self) -> [u8; 2] {
        [
            (self.ver & 7) << 5
                | (self.nscb as u8) << 4
                | (self.icmi as u8) << 3
                | (self.spare as u8) << 2
                | self.smod & 3,
            self.modes.0,
        ]
    }
}

/// `gsm0808_sc_cfg_from_gsm48_mr_cfg`: the configurations that the modes of `cfg` allow on a
/// full or half rate channel.
///
/// C also returns configurations with modes that `cfg` doesn't have (LB-075). Those are left
/// out here.
pub fn gsm0808_sc_cfg_from_gsm48_mr_cfg(cfg: &Gsm48MultiRateConf, fr: bool) -> u16 {
    let codec = if fr { AmrCodec::Fr } else { AmrCodec::Hr };
    AmrConfigurations::within(cfg.modes, codec).0
}

/// `gsm48_mr_cfg_from_gsm0808_sc_cfg`: the modes that these configurations select. Returns 0,
/// or -22 for none or over four, with the first four in `cfg`.
///
/// As in C, S8 to S15 don't count next to S0 to S7, but on their own C refuses them all
/// (LB-076), and this takes the valid ones. The modes are those for a full rate channel:
/// S1 has 12.2 kbit/s, which a half rate channel doesn't (TD-017).
pub fn gsm48_mr_cfg_from_gsm0808_sc_cfg(cfg: &mut Gsm48MultiRateConf, s15_s0: u16) -> i32 {
    let configurations = AmrConfigurations(s15_s0);
    let modes = configurations.all_modes(AmrCodec::Fr);
    let count = modes.len();
    *cfg = Gsm48MultiRateConf {
        ver: 1,
        icmi: true,
        modes,
        ..Gsm48MultiRateConf::default()
    };
    if count > 4 {
        // C takes the four of S1 first.
        cfg.modes = match AmrConfigurations::modes_of(1, AmrCodec::Fr) {
            Some(first) if s15_s0 & 2 != 0 => first,
            _ => modes.iter().take(4).collect(),
        };
    }
    if (1..=4).contains(&count) { 0 } else { EINVAL }
}

/// `struct gsm0808_encrypt_info`. Its `Debug` output doesn't show the key.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Gsm0808EncryptInfo {
    /// The permitted algorithms, as [`ChosenEncryptionAlgorithm`] codes, which C has room for
    /// 8 of.
    ///
    /// [`ChosenEncryptionAlgorithm`]: crate::gsm::gsm0808::ChosenEncryptionAlgorithm
    pub perm_algo: Vec<u8>,
    /// The key, which C has room for 252 octets of.
    pub key: Vec<u8>,
}

impl fmt::Debug for Gsm0808EncryptInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Gsm0808EncryptInfo")
            .field("perm_algo", &self.perm_algo)
            .field("key_len", &self.key.len())
            .finish_non_exhaustive()
    }
}

/// `gsm0808_enc_encrypt_info`: returns the octets added.
///
/// As in C, an element without algorithms or with a key that isn't 8 octets long is written,
/// though [`gsm0808_dec_encrypt_info`] refuses it (TD-015). C aborts for over 8 algorithms,
/// one that isn't 1 to 8, and a key over 252 octets.
pub fn gsm0808_enc_encrypt_info(
    msg: &mut Msgb,
    ei: &Gsm0808EncryptInfo,
) -> Result<u8, ChannelEncodeError> {
    if ei.key.len() > ENCRY_INFO_KEY_MAXLEN
        || ei.perm_algo.len() > ENCRY_INFO_PERM_ALGO_MAXLEN
        || ei.perm_algo.iter().any(|algo| !(1..=8).contains(algo))
    {
        return Err(ChannelEncodeError::Invalid);
    }
    let permitted = ei
        .perm_algo
        .iter()
        .fold(0, |set, algo| set | 1 << (algo - 1));
    let value = [&[permitted], ei.key.as_slice()].concat();
    Ok(put_element(msg, ElementId::EncryptionInformation, &value)?)
}

/// `gsm0808_dec_encrypt_info`: returns the octets read. Returns -22 for an empty element,
/// which leaves `ei` as it was, for no algorithms, which clears it, and for a key that isn't
/// 8 octets long, which leaves zeros of that length.
pub fn gsm0808_dec_encrypt_info(ei: &mut Gsm0808EncryptInfo, elem: &[u8]) -> i32 {
    let Some((&permitted, key)) = elem.split_first() else {
        return EINVAL;
    };
    *ei = Gsm0808EncryptInfo::default();
    if permitted == 0 {
        return EINVAL;
    }
    ei.perm_algo = (1..=8)
        .filter(|algo| permitted >> (algo - 1) & 1 == 1)
        .collect();
    if !matches!(key.len(), 0 | 8) {
        ei.key = vec![0; key.len()];
        return EINVAL;
    }
    ei.key = key.to_vec();
    elem.len() as i32
}

/// `gsm0808_enc_kc128`: returns the octets added.
pub fn gsm0808_enc_kc128(msg: &mut Msgb, kc128: &[u8; 16]) -> Result<i32, TlvError> {
    msg.put_tv_fixed(ElementId::Kc128.code(), kc128)?;
    Ok(17)
}

/// `gsm0808_dec_kc128`: returns 16, or -22 for any other length.
pub fn gsm0808_dec_kc128(kc128: &mut [u8; 16], elem: &[u8]) -> i32 {
    let Ok(key) = elem.try_into() else {
        return EINVAL;
    };
    *kc128 = key;
    16
}

/// `struct osmo_lcls`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OsmoLcls {
    /// `enum gsm0808_lcls_config`, or 0xff for none.
    pub config: u8,
    /// `enum gsm0808_lcls_control`, or 0xff for none.
    pub control: u8,
    /// The Global Call Reference, if it's available.
    pub gcr: OsmoGcrParsed,
    /// Whether the reference is available.
    pub gcr_available: bool,
    /// Whether correlation is needed.
    pub corr_needed: bool,
}

/// `gsm0808_enc_lcls`: returns the octets added.
///
/// It returns 0 for an invalid reference, having written nothing. C leaves a broken element
/// in the message and goes on (LB-073).
pub fn gsm0808_enc_lcls(msg: &mut Msgb, lcls: &OsmoLcls) -> Result<u8, TlvError> {
    let mut elements = Vec::new();
    if lcls.gcr_available {
        let Some(gcr) = gcr_octets(&lcls.gcr) else {
            return Ok(0);
        };
        elements.extend([ElementId::GlobalCallReference.code(), gcr.len() as u8]);
        elements.extend(gcr);
    }
    if lcls.config != LCLS_NA {
        elements.extend([ElementId::LclsConfiguration.code(), lcls.config]);
    }
    if lcls.control != LCLS_NA {
        elements.extend([ElementId::LclsConnectionStatusControl.code(), lcls.control]);
    }
    if !lcls.corr_needed {
        elements.push(ElementId::LclsCorrelationNotNeeded.code());
    }
    msg.put_slice(&elements)?;
    Ok(elements.len() as u8)
}

/// `gsm0808_dec_lcls`: returns the length of the Global Call Reference element, -22 if it's
/// missing or short, or -2 if it's broken. The other elements are read in any case.
///
/// C takes the spare bits of the configuration and control for part of the value (LB-072).
/// They are ignored here.
pub fn gsm0808_dec_lcls(lcls: &mut OsmoLcls, tp: &TlvParsed<'_>) -> i32 {
    /// `OSMO_GCR_MIN_LEN`.
    const GCR_MIN_LEN: usize = 13;
    let rc = match tp.get_min_len(ElementId::GlobalCallReference.code(), GCR_MIN_LEN) {
        None => EINVAL,
        Some(value) => match osmo_dec_gcr(&mut lcls.gcr, value) {
            ..0 => ENOENT,
            len => len + 2,
        },
    };
    let code = |id: ElementId| {
        tp.get_min_len(id.code(), 1)
            .map_or(LCLS_NA, |value| value[0] & 0x0f)
    };
    lcls.gcr_available = rc >= 0;
    lcls.config = code(ElementId::LclsConfiguration);
    lcls.control = code(ElementId::LclsConnectionStatusControl);
    lcls.corr_needed = !tp.is_present(ElementId::LclsCorrelationNotNeeded.code());
    rc
}

/// `osmo_lcls_dump`: the LCLS parameters other than the Global Call Reference.
pub fn osmo_lcls_dump(lcls: &OsmoLcls) -> String {
    format!(
        "LCLS Config: {}, Control: {}, Correlation-Needed: {}",
        gsm0808_lcls_config_name(lcls.config),
        gsm0808_lcls_control_name(lcls.control),
        u8::from(lcls.corr_needed)
    )
}

/// `osmo_gcr_dump`: the Global Call Reference. Without one it's empty, where C returns what
/// its static buffer had before (LB-074).
pub fn osmo_gcr_dump(lcls: &OsmoLcls) -> String {
    if !lcls.gcr_available {
        return String::new();
    }
    let gcr = &lcls.gcr;
    let net = &gcr.net[..usize::from(gcr.net_len).min(gcr.net.len())];
    format!(
        "GCR NetID 0x{}, Node 0x{:x}, CallRefID 0x{}",
        hex(net, ""),
        gcr.node,
        hex(&gcr.cr, "")
    )
}

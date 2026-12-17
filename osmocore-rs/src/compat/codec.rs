// SPDX-License-Identifier: GPL-3.0-or-later

//! C's helpers from `codec.h`. AMR: frame types as integers, the per-mode tables indexed
//! by frame type, bit reordering and parameter conversion with C's status codes, and the
//! RTP payload header with C's optional outputs. FR, EFR and HR: the silence and homing
//! frames, and SID checks that take a payload of any length, as C's do, with C's optional
//! BCI output. FR: the error concealment functions of `ecu.h`, with C's status codes.
//!
//! Three C bugs are corrected (LB-050 to LB-052 in the bug register): `osmo_amr_rtp_dec`
//! reads the SID mode indication least significant bit first and counts the header when
//! it checks the length, and the reordering functions reject a partial frame. The `sti`
//! output keeps C's 0 or 16 and frame types 9 to 14 keep C's empty frames (TD-006, TD-007).
//! The FR and EFR SID checks return `false` for an empty payload without reading it
//! (LB-053), and the EFR check accepts a payload two bytes short, as C does (TD-008).
//! An invalid SID frame starts or continues the ECU's comfort noise (LB-054).

use std::borrow::Cow;

use crate::codec::{
    AMR_SID_BITS, AmrFrameType, AmrMode, AmrParamSet, FrEcu, GSM_EFR_BYTES, GSM_FR_BYTES,
    GSM_HR_BYTES, SidClass,
};

const ENODEV: i32 = -19;
const EINVAL: i32 = -22;
const ENOTSUP: i32 = -95;

/// Frame type 8, AMR comfort noise.
pub const AMR_SID: i32 = 8;
/// Frame type 15, no data.
pub const AMR_NO_DATA: i32 = 15;
/// The Q bit of a severely damaged frame.
pub const AMR_BAD: i32 = 0;
/// The Q bit of a good frame.
pub const AMR_GOOD: i32 = 1;

/// A table indexed by frame type: each speech mode's bits, or with `params` its parameter
/// count, then `sid` for frame type 8 and zeros.
const fn per_frame_type(params: bool, sid: usize) -> [u8; 16] {
    let mut table = [0u8; 16];
    let mut index = 0;
    while index < 8 {
        let mode = AmrMode::ALL[index];
        table[index] = if params {
            AmrParamSet::Speech(mode).len()
        } else {
            mode.bits()
        } as u8;
        index += 1;
    }
    table[8] = sid as u8;
    table
}

/// `gsm690_bitlength`: bits of the AMR core frame for each frame type, 0 where it has
/// none.
pub const GSM690_BITLENGTH: [u8; 16] = per_frame_type(false, AMR_SID_BITS);
/// `osmo_amr_sbits_per_mode`: the speech encoder's s-bits for each frame type.
pub const OSMO_AMR_SBITS_PER_MODE: [u8; 16] = per_frame_type(false, AmrParamSet::Sid.s_bits());
/// `osmo_amr_params_per_mode`: codec parameters for each frame type.
pub const OSMO_AMR_PARAMS_PER_MODE: [u8; 16] = per_frame_type(true, AmrParamSet::Sid.len());

/// `osmo_amr_type_name`: C's name for the frame type, `unknown 0x..` for others.
pub fn osmo_amr_type_name(ft: i32) -> Cow<'static, str> {
    u8::try_from(ft)
        .ok()
        .and_then(AmrFrameType::from_index)
        .map(|frame_type| Cow::Borrowed(frame_type.name()))
        .unwrap_or_else(|| Cow::Owned(format!("unknown 0x{:x}", ft as u32)))
}

/// `osmo_amr_is_speech`: whether `ft` is one of the eight speech modes.
pub fn osmo_amr_is_speech(ft: i32) -> bool {
    (0..8).contains(&ft)
}

fn mode(amr_mode: i32) -> Option<AmrMode> {
    u8::try_from(amr_mode).ok().and_then(AmrMode::from_index)
}

/// Checks C's arguments for a reordering, giving the mode and its length or the status.
fn reordering(n_bits: u16, amr_mode: i32, lens: [usize; 2]) -> Result<(AmrMode, usize), i32> {
    let mode = mode(amr_mode).ok_or(ENODEV)?;
    let n = usize::from(n_bits);
    // A partial frame can't be reordered within `n_bits` positions (LB-052).
    if n != 0 && n != mode.bits() || lens.iter().any(|len| *len < n) {
        return Err(EINVAL);
    }
    Ok((mode, n))
}

/// `osmo_amr_s_to_d`: reorders a frame's s-bits in `input` into d-bits in `out`. Returns
/// `n_bits`, -19 for a mode outside 0 to 7, or -22 unless `n_bits` is 0 or the mode's
/// length. Rust also returns -22 for a slice shorter than `n_bits`.
pub fn osmo_amr_s_to_d(out: &mut [u8], input: &[u8], n_bits: u16, amr_mode: i32) -> i32 {
    match reordering(n_bits, amr_mode, [out.len(), input.len()]) {
        Ok((_, 0)) => 0,
        Ok((mode, n)) => {
            mode.s_to_d(&input[..n], &mut out[..n])
                .expect("checked length");
            i32::from(n_bits)
        }
        Err(status) => status,
    }
}

/// `osmo_amr_d_to_s`: reorders a frame's d-bits in `input` into s-bits in `out`, with the
/// results of [`osmo_amr_s_to_d`].
pub fn osmo_amr_d_to_s(out: &mut [u8], input: &[u8], n_bits: u16, amr_mode: i32) -> i32 {
    match reordering(n_bits, amr_mode, [out.len(), input.len()]) {
        Ok((_, 0)) => 0,
        Ok((mode, n)) => {
            mode.d_to_s(&input[..n], &mut out[..n])
                .expect("checked length");
            i32::from(n_bits)
        }
        Err(status) => status,
    }
}

fn param_set(mode: i32) -> Option<AmrParamSet> {
    u8::try_from(mode)
        .ok()
        .and_then(AmrFrameType::from_index)
        .and_then(AmrParamSet::from_frame_type)
}

/// `osmo_amr_param_to_sbits`: writes the parameters of frame type `mode`, 0 to 8, as
/// s-bits. Returns 0, or -22 for another mode. Rust also returns -22 for a slice shorter
/// than the mode needs.
pub fn osmo_amr_param_to_sbits(s_bits: &mut [u8], param: &[u16], mode: i32) -> i32 {
    match param_set(mode) {
        Some(set) if param.len() >= set.len() && s_bits.len() >= set.s_bits() => {
            set.to_s_bits(&param[..set.len()], &mut s_bits[..set.s_bits()])
                .expect("checked length");
            0
        }
        _ => EINVAL,
    }
}

/// `osmo_amr_sbits_to_param`: reads the parameters of frame type `mode`, 0 to 8, from
/// s-bits, with the results of [`osmo_amr_param_to_sbits`].
pub fn osmo_amr_sbits_to_param(param: &mut [u16], s_bits: &[u8], mode: i32) -> i32 {
    match param_set(mode) {
        Some(set) if param.len() >= set.len() && s_bits.len() >= set.s_bits() => {
            set.from_s_bits(&s_bits[..set.s_bits()], &mut param[..set.len()])
                .expect("checked length");
            0
        }
        _ => EINVAL,
    }
}

/// Bytes of the frame each frame type carries in an octet-aligned payload: C's
/// `amr_len_by_ft`, with none for frame types 9 to 15 (TD-007).
fn frame_bytes(ft: u8) -> usize {
    match AmrFrameType::from_index(ft) {
        Some(AmrFrameType::Speech(mode)) => mode.bytes(),
        Some(AmrFrameType::Sid) => AMR_SID_BITS.div_ceil(8),
        _ => 0,
    }
}

/// `osmo_amr_rtp_dec`: decodes the header of a single-frame octet-aligned payload of
/// `payload_len` bytes. Returns the payload's length or -22 for no payload or one
/// shorter than 2 bytes, and -95 for a compound payload or one too short for its frame
/// (LB-051). Each output given is set on success: `cmi` and `sti` to -1 unless it is a
/// SID frame, whose mode indication `cmi` reads least significant bit first (LB-050) and
/// whose STI `sti` gives as 0 or 16 (TD-006). Rust also returns -22 for a slice shorter
/// than `payload_len`.
#[allow(clippy::too_many_arguments)]
pub fn osmo_amr_rtp_dec(
    rtppayload: Option<&[u8]>,
    payload_len: i32,
    cmr: Option<&mut u8>,
    cmi: Option<&mut i8>,
    ft: Option<&mut i32>,
    bfi: Option<&mut i32>,
    sti: Option<&mut i8>,
) -> i32 {
    let Some(payload) = rtppayload else {
        return EINVAL;
    };
    let Ok(len) = usize::try_from(payload_len) else {
        return EINVAL;
    };
    if len < 2 || payload.len() < len {
        return EINVAL;
    }
    let payload = &payload[..len];
    if payload[1] & 0x80 != 0 {
        return ENOTSUP;
    }
    let frame_type = (payload[1] >> 3) & 0x0f;
    let total = 2 + frame_bytes(frame_type);
    if len < total {
        return ENOTSUP;
    }
    let sid = i32::from(frame_type) == AMR_SID;
    if let Some(ft) = ft {
        *ft = i32::from(frame_type);
    }
    if let Some(cmr) = cmr {
        *cmr = payload[0] >> 4;
    }
    if let Some(bfi) = bfi {
        *bfi = i32::from((payload[1] >> 2) & 1);
    }
    // The STI is d(35) and the mode indication d(36) to d(38), from its least significant
    // bit: bits 4, then 3 to 1, of the fifth frame byte.
    if let Some(cmi) = cmi {
        *cmi = if sid {
            ((payload[6] >> 3) & 1 | (payload[6] >> 1) & 2 | (payload[6] << 1) & 4) as i8
        } else {
            -1
        };
    }
    if let Some(sti) = sti {
        *sti = if sid { (payload[6] & 0x10) as i8 } else { -1 };
    }
    total as i32
}

/// `osmo_amr_rtp_enc`: writes the two header bytes of an octet-aligned payload: `cmr`,
/// then frame type `ft` with Q bit `bfi`, which C shifts in unchecked. Returns the length
/// of the payload with its frame, -22 for a CMR above 15 or -95 for a frame type above 15.
/// Rust also returns -22 for a slice shorter than the header.
pub fn osmo_amr_rtp_enc(payload: &mut [u8], cmr: u8, ft: i32, bfi: i32) -> i32 {
    if cmr > 15 {
        return EINVAL;
    }
    let Ok(frame_type @ 0..=15) = u8::try_from(ft) else {
        return ENOTSUP;
    };
    let Some(header) = payload.get_mut(..2) else {
        return EINVAL;
    };
    header[0] = cmr << 4;
    header[1] = frame_type << 3 | (bfi as u8) << 2;
    (2 + frame_bytes(frame_type)) as i32
}

/// SID flag 0, a speech frame.
pub const OSMO_GSM631_SID_CLASS_SPEECH: SidClass = SidClass::Speech;
/// SID flag 1, an invalid SID frame.
pub const OSMO_GSM631_SID_CLASS_INVALID: SidClass = SidClass::Invalid;
/// SID flag 2, a valid SID frame.
pub const OSMO_GSM631_SID_CLASS_VALID: SidClass = SidClass::Valid;

/// The FR silence frame of GSM 06.11.
pub const OSMO_GSM611_SILENCE_FRAME: [u8; GSM_FR_BYTES] = crate::codec::GSM611_SILENCE_FRAME;
/// The HR silence frame.
pub const OSMO_GSM620_SILENCE_FRAME: [u8; GSM_HR_BYTES] = crate::codec::GSM620_SILENCE_FRAME;
/// The HR decoder homing frame.
pub const OSMO_GSM620_HOMING_FRAME: [u8; GSM_HR_BYTES] = crate::codec::GSM620_HOMING_FRAME;
/// The EFR decoder homing frame.
pub const OSMO_GSM660_HOMING_FRAME: [u8; GSM_EFR_BYTES] = crate::codec::GSM660_HOMING_FRAME;

/// The first `N` bytes of `payload`, padded with zeros from `needed` bytes on: C's check
/// reads no further than `needed`, and returns `false` for a shorter payload.
fn checked_prefix<const N: usize>(payload: &[u8], needed: usize) -> Option<[u8; N]> {
    if payload.len() < needed {
        return None;
    }
    let mut frame = [0; N];
    let len = payload.len().min(N);
    frame[..len].copy_from_slice(&payload[..len]);
    Some(frame)
}

/// `osmo_fr_check_sid`: whether an RTP payload is a perfect FR SID frame. C's
/// `payload_len` is the slice's length. The SID field reaches the last byte, so a payload
/// shorter than 33 bytes returns `false`; an empty one isn't read (LB-053).
pub fn osmo_fr_check_sid(rtp_payload: &[u8]) -> bool {
    checked_prefix::<GSM_FR_BYTES>(rtp_payload, GSM_FR_BYTES)
        .is_some_and(|frame| crate::codec::fr_check_sid(&frame))
}

/// `osmo_efr_check_sid`: whether an RTP payload is a perfect EFR SID frame. As in C, a
/// payload of 29 or 30 bytes can pass, as the SID field ends in byte 28 (TD-008); an empty
/// one isn't read (LB-053).
pub fn osmo_efr_check_sid(rtp_payload: &[u8]) -> bool {
    checked_prefix::<GSM_EFR_BYTES>(rtp_payload, 29)
        .is_some_and(|frame| crate::codec::efr_check_sid(&frame))
}

/// `osmo_hr_check_sid`: whether a payload of at least 14 bytes holds the HR SID code word.
pub fn osmo_hr_check_sid(rtp_payload: &[u8]) -> bool {
    checked_prefix::<GSM_HR_BYTES>(rtp_payload, GSM_HR_BYTES)
        .is_some_and(|frame| crate::codec::hr_check_sid(&frame))
}

/// `osmo_fr_sid_classify`.
pub fn osmo_fr_sid_classify(rtp_payload: &[u8; GSM_FR_BYTES]) -> SidClass {
    crate::codec::fr_sid_classify(rtp_payload)
}

/// `osmo_efr_sid_classify`.
pub fn osmo_efr_sid_classify(rtp_payload: &[u8; GSM_EFR_BYTES]) -> SidClass {
    crate::codec::efr_sid_classify(rtp_payload)
}

/// `osmo_hr_sid_classify`: as [`crate::codec::hr_sid_classify`], but `bfi_from_bci` is
/// only ever set to `true`, and left alone otherwise.
pub fn osmo_hr_sid_classify(
    rtp_payload: &[u8; GSM_HR_BYTES],
    bci_flag: bool,
    bfi_from_bci: Option<&mut bool>,
) -> SidClass {
    let classified = crate::codec::hr_sid_classify(rtp_payload, bci_flag);
    if let Some(bfi) = bfi_from_bci
        && classified.bfi_from_bci
    {
        *bfi = true;
    }
    classified.class
}

/// `osmo_fr_is_any_sid`: whether the FR frame classifies as SID, valid or invalid.
pub fn osmo_fr_is_any_sid(rtp_payload: &[u8; GSM_FR_BYTES]) -> bool {
    osmo_fr_sid_classify(rtp_payload).is_sid()
}

/// `osmo_efr_is_any_sid`: whether the EFR frame classifies as SID, valid or invalid.
pub fn osmo_efr_is_any_sid(rtp_payload: &[u8; GSM_EFR_BYTES]) -> bool {
    osmo_efr_sid_classify(rtp_payload).is_sid()
}

/// `osmo_fr_sid_preen`.
pub fn osmo_fr_sid_preen(rtp_payload: &mut [u8; GSM_FR_BYTES]) -> bool {
    crate::codec::fr_sid_preen(rtp_payload)
}

/// `osmo_efr_sid_preen`.
pub fn osmo_efr_sid_preen(rtp_payload: &mut [u8; GSM_EFR_BYTES]) -> bool {
    crate::codec::efr_sid_preen(rtp_payload)
}

/// `osmo_fr_sid_reset`.
pub fn osmo_fr_sid_reset(rtp_payload: &mut [u8; GSM_FR_BYTES]) {
    crate::codec::fr_sid_reset(rtp_payload);
}

/// `osmo_efr_sid_reset`.
pub fn osmo_efr_sid_reset(rtp_payload: &mut [u8; GSM_EFR_BYTES]) {
    crate::codec::efr_sid_reset(rtp_payload);
}

/// `osmo_hr_sid_reset`.
pub fn osmo_hr_sid_reset(rtp_payload: &mut [u8; GSM_HR_BYTES]) {
    crate::codec::hr_sid_reset(rtp_payload);
}

/// Half rate, for which C has no ECU.
pub const OSMO_ECU_CODEC_HR: i32 = 0;
/// Full rate.
pub const OSMO_ECU_CODEC_FR: i32 = 1;
/// Enhanced full rate, for which C has no ECU.
pub const OSMO_ECU_CODEC_EFR: i32 = 2;
/// AMR, for which C has no ECU.
pub const OSMO_ECU_CODEC_AMR: i32 = 3;

/// `struct osmo_ecu_state`: an ECU from [`osmo_ecu_init`]. Dropping it takes the place of
/// `osmo_ecu_destroy`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsmoEcuState(FrEcu);

/// `osmo_ecu_init`: an ECU for `codec`, or `None` where C has none, which without
/// `osmo_ecu_register` is every codec but [`OSMO_ECU_CODEC_FR`].
pub fn osmo_ecu_init(codec: i32) -> Option<OsmoEcuState> {
    (codec == OSMO_ECU_CODEC_FR).then(|| OsmoEcuState(FrEcu::new()))
}

/// `osmo_ecu_frame_in`: takes a received frame. C's `frame_bytes` is the slice's length.
/// Always returns 0, as C does, and ignores a frame with `bfi` set, of another length than
/// 33 bytes or without the `0xd` signature.
pub fn osmo_ecu_frame_in(st: &mut OsmoEcuState, bfi: bool, frame: &[u8]) -> i32 {
    if !bfi && let Ok(frame) = frame.try_into() {
        st.0.frame_in(frame);
    }
    0
}

/// `osmo_ecu_frame_out`: writes the substitute for a bad frame and returns its length, 33.
/// Rust returns -22 for a slice shorter than that, with the ECU unchanged.
pub fn osmo_ecu_frame_out(st: &mut OsmoEcuState, frame_out: &mut [u8]) -> i32 {
    let Some(out) = frame_out.get_mut(..GSM_FR_BYTES) else {
        return EINVAL;
    };
    out.copy_from_slice(&st.0.frame_out());
    GSM_FR_BYTES as i32
}

/// `osmo_ecu_is_dtx_pause`.
pub fn osmo_ecu_is_dtx_pause(st: &OsmoEcuState) -> bool {
    st.0.is_dtx_pause()
}

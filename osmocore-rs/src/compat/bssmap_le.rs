// SPDX-License-Identifier: GPL-3.0-or-later

//! C's functions from `bssmap_le.h` for the elements that BSSMAP-LE (3GPP TS 49.031) shares
//! with BSSMAP: the Location Type and the LCS Cause. The rest of BSSMAP-LE isn't there yet.
//!
//! The decoders return 0 or -22, without C's `struct osmo_bssmap_le_err`, whose text is for a
//! log. These C bugs are corrected (`docs/libosmocore-bugs.md`): a Location Type that's an
//! error is cleared (LB-096), additional octets are ignored (LB-097), and the positioning
//! methods with GANSS are known (LB-098).
//!
//! `msgb_put` aborts in C when a message has no room. The encoders return an error instead,
//! having written nothing.

use crate::base::msgb::{Msgb, MsgbError};
use crate::gsm::gsm0808::{ElementId, LcsCauseCode, LocationType};
use crate::gsm::tlv::TlvError;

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

// SPDX-License-Identifier: GPL-3.0-or-later

//! C's builders of the location services messages from `gsm0808_lcs.h`, with the same headroom,
//! L3 header and `None` as those of the [connection messages](super::gsm0808_create_ass2).
//!
//! `gsm0808_enc_lcs_cause` isn't here: libosmogsm doesn't export it.

use super::message::{finish, put_value, start};
use crate::base::msgb::Msgb;
use crate::compat::bssmap_le::{
    BssmapLeLocationType, LcsCauseIe, lcs_cause_value, osmo_bssmap_le_ie_enc_location_type,
};
use crate::compat::gad::{GadRaw, osmo_gad_raw_write};
use crate::compat::gsm48::{GSM_MI_TYPE_IMSI, OsmoMobileIdentity, osmo_mobile_identity_encode_buf};
use crate::gsm::gsm0808::{ElementId, MessageType};

/// `struct gsm0808_perform_location_request`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808PerformLocationRequest {
    /// What the request is for.
    pub location_type: BssmapLeLocationType,
    /// The subscriber. Anything but an IMSI is left out (TD-024).
    pub imsi: OsmoMobileIdentity,
}

/// `gsm0808_create_perform_location_request`. It can't have the client type and quality of
/// service that a request for a location needs (TD-024).
pub fn gsm0808_create_perform_location_request(
    params: &Gsm0808PerformLocationRequest,
) -> Option<Msgb> {
    let mut msg = start(MessageType::PerformLocationRequest)?;
    osmo_bssmap_le_ie_enc_location_type(&mut msg, &params.location_type).ok()?;
    if params.imsi.mi_type == GSM_MI_TYPE_IMSI {
        let mut value = [0; 9];
        let len = osmo_mobile_identity_encode_buf(Some(&mut value), Some(&params.imsi), false);
        let value = &value[..usize::try_from(len).ok()?];
        put_value(&mut msg, ElementId::Imsi, value)?;
    }
    finish(msg)
}

/// `struct gsm0808_perform_location_response`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808PerformLocationResponse {
    /// Where the mobile station is.
    pub location_estimate: Option<GadRaw>,
    /// Why the request failed.
    pub lcs_cause: LcsCauseIe,
}

/// `gsm0808_create_perform_location_response`. `None` for an area of unknown shape or a polygon
/// of under 3 points. C gives a high accuracy point with uncertainty ellipse 3 octets too many
/// (LB-094).
pub fn gsm0808_create_perform_location_response(
    params: &Gsm0808PerformLocationResponse,
) -> Option<Msgb> {
    let mut msg = start(MessageType::PerformLocationResponse)?;
    if let Some(area) = &params.location_estimate {
        let mut value = Msgb::new(area.len()).ok()?;
        if osmo_gad_raw_write(&mut value, area).ok()? < 0 {
            return None;
        }
        put_value(&mut msg, ElementId::LocationEstimate, value.data())?;
    }
    if params.lcs_cause.present {
        let value = lcs_cause_value(&params.lcs_cause);
        put_value(&mut msg, ElementId::LcsCause, &value)?;
    }
    finish(msg)
}

/// `gsm0808_create_perform_location_abort`. It has the cause even if that's not `present`.
pub fn gsm0808_create_perform_location_abort(lcs_cause: &LcsCauseIe) -> Option<Msgb> {
    let mut msg = start(MessageType::PerformLocationAbort)?;
    put_value(&mut msg, ElementId::LcsCause, &lcs_cause_value(lcs_cause))?;
    finish(msg)
}

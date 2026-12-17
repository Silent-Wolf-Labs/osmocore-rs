// SPDX-License-Identifier: GPL-3.0-or-later

//! Speech codec frames, the counterpart of libosmocodec's `src/codec`: the frame sizes
//! and bit orders that GSM 05.03 channel coding needs for full rate ([`GSM610_BITORDER`]),
//! enhanced full rate ([`GSM660_BITORDER`]) and half rate ([`GSM620_UNVOICED_BITORDER`]
//! and [`GSM620_VOICED_BITORDER`]), and adaptive multi-rate (AMR) frames: modes and frame
//! types, bit orders, codec parameters, decoder homing frames and RTP payloads.
//!
//! ```
//! use osmocore_rs::codec::{GSM610_BITORDER, GSM_FR_BYTES};
//! assert_eq!(GSM_FR_BYTES, 33);
//! // Channel coding takes serial bit 0 first.
//! assert_eq!(GSM610_BITORDER[0], 0);
//! ```

mod gsm610;
mod gsm620;
mod gsm660;
mod gsm690;

pub use gsm610::{GSM_FR_BYTES, GSM610_BITORDER};
pub use gsm620::{GSM_HR_BYTES, GSM620_UNVOICED_BITORDER, GSM620_VOICED_BITORDER};
pub use gsm660::{GSM_EFR_BYTES, GSM660_BITORDER};
pub use gsm690::{
    AMR_DHF_4_75, AMR_DHF_5_15, AMR_DHF_5_90, AMR_DHF_6_70, AMR_DHF_7_40, AMR_DHF_7_95,
    AMR_DHF_10_2, AMR_DHF_12_2, AMR_MAX_BYTES, AMR_RTP_HEADER_BYTES, AMR_SID_BITS, AMR_SID_BYTES,
    AMR_SID_PARAMETER_BITS, AmrCmr, AmrFrame, AmrFrameType, AmrLengthError, AmrMode, AmrParamSet,
    AmrRtpError, AmrRtpFrame, AmrRtpPayload, AmrSidFrame, GSM690_4_75_BITORDER,
    GSM690_5_15_BITORDER, GSM690_5_90_BITORDER, GSM690_6_70_BITORDER, GSM690_7_40_BITORDER,
    GSM690_7_95_BITORDER, GSM690_10_2_BITORDER, GSM690_12_2_BITORDER, amr_rtp_decode,
};

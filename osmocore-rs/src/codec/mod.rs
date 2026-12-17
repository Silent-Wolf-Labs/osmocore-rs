// SPDX-License-Identifier: GPL-3.0-or-later

//! Speech codec frames, the counterpart of libosmocodec's `src/codec`: the frame sizes
//! and bit orders that GSM 05.03 channel coding needs for full rate ([`GSM610_BITORDER`]),
//! enhanced full rate ([`GSM660_BITORDER`]) and half rate ([`GSM620_UNVOICED_BITORDER`]
//! and [`GSM620_VOICED_BITORDER`]); their silence and decoder homing frames and comfort
//! noise (SID) frame handling; full rate error concealment ([`FrEcu`]); and adaptive
//! multi-rate (AMR) frames: modes and frame types, bit orders, codec parameters, decoder
//! homing frames and RTP payloads.
//!
//! ```
//! use osmocore_rs::codec::{GSM610_BITORDER, GSM_FR_BYTES};
//! assert_eq!(GSM_FR_BYTES, 33);
//! // Channel coding takes serial bit 0 first.
//! assert_eq!(GSM610_BITORDER[0], 0);
//! ```

mod ecu;
mod gsm610;
mod gsm620;
mod gsm660;
mod gsm690;
mod sid;

pub use ecu::FrEcu;
pub use gsm610::{
    FrField, GSM_FR_BYTES, GSM610_BITORDER, GSM611_SILENCE_FRAME, fr_check_sid, fr_sid_classify,
    fr_sid_preen, fr_sid_reset,
};
pub use gsm620::{
    GSM_HR_BYTES, GSM620_HOMING_FRAME, GSM620_SILENCE_FRAME, GSM620_UNVOICED_BITORDER,
    GSM620_VOICED_BITORDER, HrSidClassification, hr_check_sid, hr_sid_classify, hr_sid_reset,
};
pub use gsm660::{
    GSM_EFR_BYTES, GSM660_BITORDER, GSM660_HOMING_FRAME, efr_check_sid, efr_sid_classify,
    efr_sid_preen, efr_sid_reset,
};
pub use gsm690::{
    AMR_DHF_4_75, AMR_DHF_5_15, AMR_DHF_5_90, AMR_DHF_6_70, AMR_DHF_7_40, AMR_DHF_7_95,
    AMR_DHF_10_2, AMR_DHF_12_2, AMR_MAX_BYTES, AMR_RTP_HEADER_BYTES, AMR_SID_BITS, AMR_SID_BYTES,
    AMR_SID_PARAMETER_BITS, AmrCmr, AmrFrame, AmrFrameType, AmrLengthError, AmrMode, AmrParamSet,
    AmrRtpError, AmrRtpFrame, AmrRtpPayload, AmrSidFrame, GSM690_4_75_BITORDER,
    GSM690_5_15_BITORDER, GSM690_5_90_BITORDER, GSM690_6_70_BITORDER, GSM690_7_40_BITORDER,
    GSM690_7_95_BITORDER, GSM690_10_2_BITORDER, GSM690_12_2_BITORDER, amr_rtp_decode,
};
pub use sid::SidClass;

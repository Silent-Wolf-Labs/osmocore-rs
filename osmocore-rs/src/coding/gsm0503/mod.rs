// SPDX-License-Identifier: GPL-3.0-or-later

//! GSM 05.03 (3GPP TS 45.003) channel coding.
//!
//! [`xcch_encode`] turns a 23-byte SACCH, SDCCH or BCCH frame into four bursts of
//! unpacked bits, and [`xcch_decode`] recovers the frame from soft bits. Soft bits run
//! from -127 to 127: positive means 0, negative means 1 and 0 means unknown.
//!
//! ```
//! use osmocore_rs::coding::gsm0503::{xcch_decode, xcch_encode};
//! let frame = [0x2b; 23];
//! let soft = xcch_encode(&frame).map(|bit| if bit == 0 { 127 } else { -127 });
//! let decoded = xcch_decode(&soft);
//! assert_eq!(decoded.data, Some(frame));
//! assert_eq!(decoded.bit_errors, 0);
//! ```
//!
//! [`tch_fr_encode`] codes an FR or EFR speech frame, or a stolen FACCH frame, into
//! half of eight bursts, and [`tch_fr_decode`] decodes it again. [`tch_hr_encode`] and
//! [`tch_hr_decode`] do the same for HR speech on four bursts and FACCH/H on six.
//!
//! [`tch_afs_encode`] and [`tch_afs_decode`] code AMR speech in any [`AmrMode`] of a
//! channel's [`AmrCodecSet`] on the same eight bursts, with its in-band codec mode data,
//! FACCH/F and, through [`detect_afs_dtx_frame`], the DTX blocks. [`tch_ahs_encode`] and
//! [`tch_ahs_decode`] do the same at half rate, for the modes up to 7.95 kbit/s, with
//! FACCH/H and [`detect_ahs_dtx_frame`].
//!
//! [`tch_csd_encode`] and [`tch_csd_decode`] code the circuit switched data channels
//! TCH/F14.4, TCH/F9.6, TCH/F4.8, TCH/H4.8 and TCH/H2.4, each block spread over 22
//! bursts, and [`tch_f24_encode`] and [`tch_f24_decode`] TCH/F2.4 on eight.
//!
//! [`pdtch_encode`] and [`pdtch_decode`] code GPRS PDTCH blocks, CS-1 to CS-4.
//! [`pdtch_egprs_encode`] encodes a downlink EGPRS block, MCS-1 to MCS-9, and
//! [`pdtch_egprs_decode`] decodes an uplink one.
//!
//! [`rach_encode`] and [`rach_decode`] code the 8-bit and 11-bit access bursts with the
//! cell's [`Bsic`], and [`sch_encode`] and [`sch_decode`] the synchronisation burst.
//!
//! [`Gsm0503Code`] gives every convolutional code the channels use, and the `*_CRC*`
//! constants their parity codes.
//!
//! ```
//! use osmocore_rs::base::conv;
//! use osmocore_rs::coding::gsm0503::Gsm0503Code;
//! let code = Gsm0503Code::TchFr.code();
//! let mut coded = vec![0; code.output_capacity().unwrap()];
//! assert_eq!(conv::encode(code, &[1; 185], &mut coded), Ok(378));
//! ```

/// No block or frame of the channel has this many bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockLengthError(pub usize);

impl std::fmt::Display for BlockLengthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "no block of this channel has {} bytes", self.0)
    }
}

impl std::error::Error for BlockLengthError {}

mod amr;
mod amr_dtx;
mod codes;
mod csd;
mod egprs;
mod interleaving;
mod mapping;
mod parity;
mod pdtch;
mod rach;
mod sch;
mod tables;
mod tch_afs;
mod tch_ahs;
mod tch_fr;
mod tch_hr;
mod xcch;

pub use amr::{
    AMR_MAX_BYTES, AMR_SID_BYTES, AmrCodecId, AmrCodecSet, AmrFrame, AmrInBandPhase, AmrMode,
    AmrSidFrame,
};
pub use amr_dtx::{AmrDtxDetection, AmrDtxFrame, detect_afs_dtx_frame, detect_ahs_dtx_frame};
pub use codes::Gsm0503Code;
pub use csd::{
    CsdDataError, CsdDecoded, CsdFrame, CsdRate, TCH_CSD_BURSTS, TCH_CSD_BURSTS_BITS,
    TCH_CSD_INTERLEAVED_BITS, TCH_F24_DATA_BITS, TchF24Decoded, tch_csd_decode, tch_csd_encode,
    tch_f24_decode, tch_f24_encode,
};
pub use egprs::{
    EGPRS_BURSTS_BITS, EgprsBlockError, EgprsBursts, EgprsDecodeError, EgprsDecoded,
    EgprsDownlinkBlock, Mcs, pdtch_egprs_decode, pdtch_egprs_encode,
};
pub use interleaving::{
    tch_f96_deinterleave, tch_f96_interleave, tch_fr_deinterleave, tch_fr_interleave,
    tch_hr_deinterleave, tch_hr_interleave, xcch_deinterleave, xcch_interleave,
};
pub use mapping::{tch_burst_map, tch_burst_unmap, xcch_burst_map, xcch_burst_unmap};
pub use parity::{
    AMR_CRC6, AMR_CRC14, CS234_CRC16, FIRE_CRC40, MCS_CRC8_HDR, MCS_CRC12, RACH_CRC6, SCH_CRC10,
    TCH_EFR_CRC8, TCH_FR_CRC3,
};
pub use pdtch::{
    CodingScheme, PDTCH_BURSTS_BITS, PdtchBlock, PdtchDecoded, pdtch_decode, pdtch_encode,
};
pub use rach::{Bsic, RACH_BURST_BITS, RachDecoded, RachFormat, rach_decode, rach_encode};
pub use sch::{SCH_BURST_BITS, SCH_INFO_BITS, SCH_INFO_BYTES, sch_decode, sch_encode};
pub use tables::TCH_HR_INTERLEAVING;
pub use tch_afs::{
    TCH_AFS_IN_BAND, TchAfsBlock, TchAfsDecoded, TchAfsFrame, tch_afs_decode, tch_afs_encode,
};
pub use tch_ahs::{
    TCH_AHS_IN_BAND, TchAhsBlock, TchAhsDecoded, TchAhsFrame, TchAhsModeError, tch_ahs_decode,
    tch_ahs_encode,
};
pub use tch_fr::{
    FrBitOrder, TCH_BURST_BITS, TCH_BURST_DATA_BITS, TCH_FR_BURSTS_BITS, TCH_FR_CODED_BITS,
    TCH_FR_INTERLEAVED_BITS, TchFrCodec, TchFrDecoded, TchFrFrame, tch_fr_decode, tch_fr_encode,
    tch_fr_facch_decode, tch_fr_facch_encode,
};
pub use tch_hr::{
    GSM_HR_BYTES_RTP_RFC5993, TCH_HR_BURSTS_BITS, TCH_HR_CODED_BITS, TCH_HR_INTERLEAVED_BITS,
    TchHrDecoded, TchHrFrame, tch_hr_decode, tch_hr_encode, tch_hr_facch_decode,
    tch_hr_facch_encode,
};
pub use xcch::{
    XCCH_BURST_BITS, XCCH_BURST_DATA_BITS, XCCH_BURSTS_BITS, XCCH_CODED_BITS, XCCH_L2_BYTES,
    XCCH_STEALING_FLAG_OFFSETS, XcchDecoded, xcch_code, xcch_decode, xcch_encode,
};

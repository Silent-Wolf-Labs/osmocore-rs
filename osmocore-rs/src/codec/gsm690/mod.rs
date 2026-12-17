// SPDX-License-Identifier: GPL-3.0-or-later

//! GSM 06.90 adaptive multi-rate (AMR) frames: the frame types of 3GPP TS 26.101, the
//! reordering between the speech encoder's s-bits and the core frame's d-bits, codec
//! parameters, decoder homing frames and the octet-aligned RTP payload of RFC 4867.

mod frame;
mod rtp;
mod tables;

pub use frame::{
    AMR_MAX_BYTES, AMR_SID_BYTES, AMR_SID_PARAMETER_BITS, AmrFrame, AmrMode, AmrSidFrame,
};
pub use rtp::{
    AMR_RTP_HEADER_BYTES, AmrCmr, AmrRtpError, AmrRtpFrame, AmrRtpPayload, amr_rtp_decode,
};
pub use tables::{
    AMR_DHF_4_75, AMR_DHF_5_15, AMR_DHF_5_90, AMR_DHF_6_70, AMR_DHF_7_40, AMR_DHF_7_95,
    AMR_DHF_10_2, AMR_DHF_12_2, GSM690_4_75_BITORDER, GSM690_5_15_BITORDER, GSM690_5_90_BITORDER,
    GSM690_6_70_BITORDER, GSM690_7_40_BITORDER, GSM690_7_95_BITORDER, GSM690_10_2_BITORDER,
    GSM690_12_2_BITORDER,
};

/// Bits of an AMR comfort noise (SID) core frame: the 35 parameter bits, the SID type
/// indicator and the 3-bit mode indication (3GPP TS 26.101 table 3).
pub const AMR_SID_BITS: usize = 39;

/// A frame type of 3GPP TS 26.101 table 1a, C's `enum osmo_amr_type`. Values 12 to 14 are
/// reserved and have no variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmrFrameType {
    /// Speech in one of the eight AMR modes, frame types 0 to 7.
    Speech(AmrMode),
    /// AMR comfort noise (SID), frame type 8.
    Sid,
    /// GSM-EFR comfort noise, frame type 9.
    GsmEfrSid,
    /// TDMA-EFR (IS-641) comfort noise, frame type 10.
    TdmaEfrSid,
    /// PDC-EFR comfort noise, frame type 11.
    PdcEfrSid,
    /// No data, frame type 15.
    NoData,
}

impl AmrFrameType {
    /// The frame type with index `index`, or `None` for a reserved index or one above 15.
    pub const fn from_index(index: u8) -> Option<Self> {
        Some(match index {
            0..=7 => Self::Speech(AmrMode::ALL[index as usize]),
            8 => Self::Sid,
            9 => Self::GsmEfrSid,
            10 => Self::TdmaEfrSid,
            11 => Self::PdcEfrSid,
            15 => Self::NoData,
            _ => return None,
        })
    }

    /// The frame type index, 0 to 11 or 15.
    pub const fn index(self) -> u8 {
        match self {
            Self::Speech(mode) => mode.index(),
            Self::Sid => 8,
            Self::GsmEfrSid => 9,
            Self::TdmaEfrSid => 10,
            Self::PdcEfrSid => 11,
            Self::NoData => 15,
        }
    }

    /// Whether the frame carries speech.
    pub const fn is_speech(self) -> bool {
        matches!(self, Self::Speech(_))
    }

    /// Bits of the AMR core frame: the mode's bits for speech, [`AMR_SID_BITS`] for SID
    /// and none for no data. The EFR comfort noise frames belong to their own codecs and
    /// have no AMR core frame, so they give `None`.
    pub const fn core_bits(self) -> Option<usize> {
        match self {
            Self::Speech(mode) => Some(mode.bits()),
            Self::Sid => Some(AMR_SID_BITS),
            Self::NoData => Some(0),
            Self::GsmEfrSid | Self::TdmaEfrSid | Self::PdcEfrSid => None,
        }
    }

    /// The name libosmocore gives the frame type.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Speech(AmrMode::Mr475) => "AMR 4,75 kbits/s",
            Self::Speech(AmrMode::Mr515) => "AMR 5,15 kbit/s",
            Self::Speech(AmrMode::Mr59) => "AMR 5,90 kbit/s",
            Self::Speech(AmrMode::Mr67) => "AMR 6,70 kbit/s (PDC-EFR)",
            Self::Speech(AmrMode::Mr74) => "AMR 7,40 kbit/s (TDMA-EFR)",
            Self::Speech(AmrMode::Mr795) => "AMR 7,95 kbit/s",
            Self::Speech(AmrMode::Mr102) => "AMR 10,2 kbit/s",
            Self::Speech(AmrMode::Mr122) => "AMR 12,2 kbit/s (GSM-EFR)",
            Self::Sid => "AMR SID",
            Self::GsmEfrSid => "GSM-EFR SID",
            Self::TdmaEfrSid => "TDMA-EFR SID",
            Self::PdcEfrSid => "PDC-EFR SID",
            Self::NoData => "No Data/NA",
        }
    }
}

/// A buffer of the wrong length for an AMR frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AmrLengthError {
    /// The length the frame needs.
    pub expected: usize,
    /// The length given.
    pub actual: usize,
}

impl std::fmt::Display for AmrLengthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "expected {} AMR entries, got {}",
            self.expected, self.actual
        )
    }
}

impl std::error::Error for AmrLengthError {}

fn check_len(expected: usize, actual: usize) -> Result<(), AmrLengthError> {
    if expected == actual {
        Ok(())
    } else {
        Err(AmrLengthError { expected, actual })
    }
}

impl AmrMode {
    /// The mode's bit order of 3GPP TS 26.101 annex B: d(j) is s(`bit_order()[j]` + 1).
    pub const fn bit_order(self) -> &'static [u16] {
        match self {
            Self::Mr475 => &GSM690_4_75_BITORDER,
            Self::Mr515 => &GSM690_5_15_BITORDER,
            Self::Mr59 => &GSM690_5_90_BITORDER,
            Self::Mr67 => &GSM690_6_70_BITORDER,
            Self::Mr74 => &GSM690_7_40_BITORDER,
            Self::Mr795 => &GSM690_7_95_BITORDER,
            Self::Mr102 => &GSM690_10_2_BITORDER,
            Self::Mr122 => &GSM690_12_2_BITORDER,
        }
    }

    /// The mode's decoder homing frame of 3GPP TS 26.073 table 9, as codec parameters.
    /// [`AmrParamSet::to_s_bits`] and [`AmrMode::s_to_d`] turn it into a core frame.
    pub const fn decoder_homing_frame(self) -> &'static [u16] {
        match self {
            Self::Mr475 => &AMR_DHF_4_75,
            Self::Mr515 => &AMR_DHF_5_15,
            Self::Mr59 => &AMR_DHF_5_90,
            Self::Mr67 => &AMR_DHF_6_70,
            Self::Mr74 => &AMR_DHF_7_40,
            Self::Mr795 => &AMR_DHF_7_95,
            Self::Mr102 => &AMR_DHF_10_2,
            Self::Mr122 => &AMR_DHF_12_2,
        }
    }

    /// Reorders a frame's s-bits, in the order the speech encoder produces them, into
    /// d-bits, most important first (3GPP TS 26.101 4.2.1). Both slices hold one bit per
    /// byte and must be [`AmrMode::bits`] long; nothing is written otherwise.
    pub fn s_to_d(self, s_bits: &[u8], d_bits: &mut [u8]) -> Result<(), AmrLengthError> {
        check_len(self.bits(), s_bits.len())?;
        check_len(self.bits(), d_bits.len())?;
        for (d, &s) in d_bits.iter_mut().zip(self.bit_order()) {
            *d = s_bits[usize::from(s)];
        }
        Ok(())
    }

    /// Reorders a frame's d-bits back into s-bits, the inverse of [`AmrMode::s_to_d`].
    pub fn d_to_s(self, d_bits: &[u8], s_bits: &mut [u8]) -> Result<(), AmrLengthError> {
        check_len(self.bits(), d_bits.len())?;
        check_len(self.bits(), s_bits.len())?;
        for (&d, &s) in d_bits.iter().zip(self.bit_order()) {
            s_bits[usize::from(s)] = d;
        }
        Ok(())
    }
}

/// The parameters of a frame the AMR speech encoder produces: speech in one of the eight
/// modes, or comfort noise. Each parameter is a group of s-bits, most significant first,
/// as the reference code of 3GPP TS 26.073 holds them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmrParamSet {
    /// Speech in a mode.
    Speech(AmrMode),
    /// Comfort noise (SID): 35 bits in five parameters.
    Sid,
}

impl AmrParamSet {
    /// The parameter set of a frame type, or `None` unless it is AMR speech or SID.
    pub const fn from_frame_type(frame_type: AmrFrameType) -> Option<Self> {
        match frame_type {
            AmrFrameType::Speech(mode) => Some(Self::Speech(mode)),
            AmrFrameType::Sid => Some(Self::Sid),
            _ => None,
        }
    }

    /// The bits of each parameter, in order.
    pub const fn widths(self) -> &'static [u8] {
        use tables::*;
        match self {
            Self::Speech(AmrMode::Mr475) => &PARAM_BITS_4_75,
            Self::Speech(AmrMode::Mr515) => &PARAM_BITS_5_15,
            Self::Speech(AmrMode::Mr59) => &PARAM_BITS_5_90,
            Self::Speech(AmrMode::Mr67) => &PARAM_BITS_6_70,
            Self::Speech(AmrMode::Mr74) => &PARAM_BITS_7_40,
            Self::Speech(AmrMode::Mr795) => &PARAM_BITS_7_95,
            Self::Speech(AmrMode::Mr102) => &PARAM_BITS_10_2,
            Self::Speech(AmrMode::Mr122) => &PARAM_BITS_12_2,
            Self::Sid => &PARAM_BITS_SID,
        }
    }

    /// The number of parameters.
    pub const fn len(self) -> usize {
        self.widths().len()
    }

    /// Whether the set has no parameters, which none has.
    pub const fn is_empty(self) -> bool {
        self.widths().is_empty()
    }

    /// The number of s-bits: the mode's bits for speech, [`AMR_SID_PARAMETER_BITS`] for
    /// comfort noise, which leaves out the STI and the mode indication.
    pub const fn s_bits(self) -> usize {
        match self {
            Self::Speech(mode) => mode.bits(),
            Self::Sid => AMR_SID_PARAMETER_BITS,
        }
    }

    /// Writes `params` as s-bits, one bit per byte, each parameter's bits most significant
    /// first. A parameter's bits beyond its width are left out. `params` must be
    /// [`AmrParamSet::len`] long and `s_bits` [`AmrParamSet::s_bits`] long.
    pub fn to_s_bits(self, params: &[u16], s_bits: &mut [u8]) -> Result<(), AmrLengthError> {
        check_len(self.len(), params.len())?;
        check_len(self.s_bits(), s_bits.len())?;
        let mut bits = s_bits.iter_mut();
        for (&param, &width) in params.iter().zip(self.widths()) {
            for bit in (0..width).rev() {
                *bits.next().expect("widths sum to the s-bits") = ((param >> bit) & 1) as u8;
            }
        }
        Ok(())
    }

    /// Reads parameters from s-bits, the inverse of [`AmrParamSet::to_s_bits`]. A byte
    /// counts as a 1 bit unless it is zero.
    pub fn from_s_bits(self, s_bits: &[u8], params: &mut [u16]) -> Result<(), AmrLengthError> {
        check_len(self.s_bits(), s_bits.len())?;
        check_len(self.len(), params.len())?;
        let mut bits = s_bits.iter();
        for (param, &width) in params.iter_mut().zip(self.widths()) {
            *param = (0..width).fold(0, |value, _| {
                value << 1 | u16::from(*bits.next().expect("widths sum to the s-bits") != 0)
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_orders_are_permutations_of_their_modes() {
        for mode in AmrMode::ALL {
            let mut order = mode.bit_order().to_vec();
            order.sort_unstable();
            assert!(order.iter().enumerate().all(|(i, &s)| usize::from(s) == i));
        }
    }

    #[test]
    fn parameter_widths_sum_to_the_s_bits() {
        let sets = AmrMode::ALL.map(AmrParamSet::Speech);
        for set in sets.into_iter().chain([AmrParamSet::Sid]) {
            let total: usize = set.widths().iter().map(|&w| usize::from(w)).sum();
            assert_eq!(total, set.s_bits(), "{set:?}");
        }
        for mode in AmrMode::ALL {
            assert_eq!(
                mode.decoder_homing_frame().len(),
                AmrParamSet::Speech(mode).len()
            );
        }
    }

    #[test]
    fn frame_type_indexes_round_trip() {
        for index in 0..=255 {
            let frame_type = AmrFrameType::from_index(index);
            assert_eq!(
                frame_type.is_some(),
                matches!(index, 0..=11 | 15),
                "{index}"
            );
            if let Some(frame_type) = frame_type {
                assert_eq!(frame_type.index(), index);
            }
        }
    }

    #[test]
    fn reordering_rejects_wrong_lengths() {
        let mut d = [0u8; 95];
        assert_eq!(
            AmrMode::Mr475.s_to_d(&[0; 94], &mut d),
            Err(AmrLengthError {
                expected: 95,
                actual: 94
            })
        );
        assert_eq!(
            AmrMode::Mr475.d_to_s(&[0; 95], &mut [0; 96]),
            Err(AmrLengthError {
                expected: 95,
                actual: 96
            })
        );
    }
}

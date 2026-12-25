// SPDX-License-Identifier: GPL-3.0-or-later

//! The Speech Codec and Speech Codec List elements.

use std::fmt;

use super::{AmrCodec, AmrConfigurations, PermittedSpeech, SpeechCodecType};

/// The codec type that stands for one in the next octet.
const EXTENSION: u8 = 0x0f;

/// Why a speech codec couldn't be encoded or decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SpeechCodecError {
    /// The value ends before the codec does.
    Truncated,
    /// A codec type that isn't assigned. How long such a codec is isn't known, so what
    /// follows it can't be read either.
    UnknownType(u8),
    /// The codecs are longer than the 255 octets an element can have.
    TooLong,
}

impl fmt::Display for SpeechCodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("speech codec is too short"),
            Self::UnknownType(code) => write!(f, "unknown speech codec type {code:#x}"),
            Self::TooLong => f.write_str("speech codecs don't fit an element"),
        }
    }
}

impl std::error::Error for SpeechCodecError {}

/// A codec type of wideband AMR.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmrWbCodec {
    /// FR_AMR-WB, full rate speech version 5.
    Fr,
    /// OFR_AMR-WB, full rate speech version 4.
    Ofr,
    /// OHR_AMR-WB, half rate speech version 4.
    Ohr,
}

impl AmrWbCodec {
    /// The configurations that aren't reserved, S0 to S7 in bits 0 to 7: S0 for each, and S2
    /// and S4 for OFR_AMR-WB.
    pub const fn configurations(self) -> u8 {
        match self {
            Self::Fr | Self::Ohr => 0x01,
            Self::Ofr => 0x15,
        }
    }
}

/// A codec type with its configurations (3GPP TS 48.008 3.2.2.103).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Codec {
    /// GSM_FR.
    Fr1,
    /// GSM_HR.
    Hr1,
    /// GSM_EFR.
    Fr2,
    /// Narrowband AMR.
    Amr(AmrCodec, AmrConfigurations),
    /// Wideband AMR, with its configurations S0 to S7 of 3GPP TS 26.103 table 5.7-1 in bits
    /// 0 to 7.
    AmrWb(AmrWbCodec, u8),
    /// Circuit switched data, with the redundancy levels supported besides level 1.
    CsData {
        /// Two successive data blocks in each RTP packet.
        redundancy_2: bool,
        /// Three successive data blocks in each RTP packet.
        redundancy_3: bool,
    },
}

impl Codec {
    /// The codec type.
    pub const fn codec_type(self) -> SpeechCodecType {
        match self {
            Self::Fr1 => SpeechCodecType::Fr1,
            Self::Hr1 => SpeechCodecType::Hr1,
            Self::Fr2 => SpeechCodecType::Fr2,
            Self::Amr(AmrCodec::Fr, _) => SpeechCodecType::Fr3,
            Self::Amr(AmrCodec::Hr, _) => SpeechCodecType::Hr3,
            Self::Amr(AmrCodec::Ohr, _) => SpeechCodecType::Hr6,
            Self::AmrWb(AmrWbCodec::Fr, _) => SpeechCodecType::Fr5,
            Self::AmrWb(AmrWbCodec::Ofr, _) => SpeechCodecType::Fr4,
            Self::AmrWb(AmrWbCodec::Ohr, _) => SpeechCodecType::Hr4,
            Self::CsData { .. } => SpeechCodecType::CsData,
        }
    }

    /// The codec type of a permitted speech version, with every configuration it can have.
    /// `None` for half rate version 2, which isn't defined.
    pub const fn from_permitted_speech(speech: PermittedSpeech) -> Option<Self> {
        const fn amr(codec: AmrCodec) -> Codec {
            Codec::Amr(codec, codec.configurations())
        }
        const fn amr_wb(codec: AmrWbCodec) -> Codec {
            Codec::AmrWb(codec, codec.configurations())
        }
        Some(match speech {
            PermittedSpeech::Fr1 => Self::Fr1,
            PermittedSpeech::Hr1 => Self::Hr1,
            PermittedSpeech::Fr2 => Self::Fr2,
            PermittedSpeech::Hr2 => return None,
            PermittedSpeech::Fr3 => amr(AmrCodec::Fr),
            PermittedSpeech::Hr3 => amr(AmrCodec::Hr),
            PermittedSpeech::Hr6 => amr(AmrCodec::Ohr),
            PermittedSpeech::Fr4 => amr_wb(AmrWbCodec::Ofr),
            PermittedSpeech::Fr5 => amr_wb(AmrWbCodec::Fr),
            PermittedSpeech::Hr4 => amr_wb(AmrWbCodec::Ohr),
        })
    }
}

/// A codec with the A interface types it's supported, preferred or used on (3GPP TS 48.008
/// 3.2.2.103 and 3.2.2.104).
///
/// In a Speech Codec element for the codec used or chosen, exactly one of the three types is
/// set. An MSC may put several AMR codecs into that element, so read one from an MSC as a
/// [`SpeechCodecList`].
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{AmrCodec, AmrConfigurations, Codec, SpeechCodec};
///
/// let codec = SpeechCodec {
///     full_ip: true,
///     pcm_over_ip: false,
///     pcm_over_tdm: false,
///     tfo: false,
///     codec: Codec::Amr(AmrCodec::Fr, AmrConfigurations(1 << 1)),
/// };
/// assert_eq!(codec.encode(), [0x83, 0x02, 0x00]);
/// assert_eq!(SpeechCodec::decode(&[0x83, 0x02, 0x00]), Ok(codec));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SpeechCodec {
    /// FI: compressed speech over IP. Reserved for [`Codec::CsData`].
    pub full_ip: bool,
    /// PI: PCM, or circuit switched data, over IP.
    pub pcm_over_ip: bool,
    /// PT: PCM, or circuit switched data, over TDM.
    pub pcm_over_tdm: bool,
    /// TF: Tandem Free Operation. It counts only with PCM, and is reserved for
    /// [`Codec::CsData`].
    pub tfo: bool,
    /// The codec type and its configurations.
    pub codec: Codec,
}

impl SpeechCodec {
    /// Whether an A interface type is set. The specification says to ignore a codec without
    /// one.
    pub const fn is_valid(&self) -> bool {
        self.full_ip || self.pcm_over_ip || self.pcm_over_tdm
    }

    /// The encoding, of 1 to 3 octets. Reserved configurations and flags are left out.
    pub fn encode(&self) -> Vec<u8> {
        let data = matches!(self.codec, Codec::CsData { .. });
        let flags = u8::from(self.full_ip && !data) << 7
            | u8::from(self.pcm_over_ip) << 6
            | u8::from(self.pcm_over_tdm) << 5
            | u8::from(self.tfo && !data) << 4;
        let code = self.codec.codec_type().code();
        let mut octets = if code < EXTENSION {
            vec![flags | code]
        } else {
            vec![flags | EXTENSION, code]
        };
        match self.codec {
            Codec::Fr1 | Codec::Hr1 | Codec::Fr2 => {}
            Codec::Amr(codec, configurations) => {
                octets.extend(configurations.valid(codec).0.to_le_bytes());
            }
            Codec::AmrWb(codec, configurations) => {
                octets.push(configurations & codec.configurations());
            }
            Codec::CsData {
                redundancy_2,
                redundancy_3,
            } => octets.push(u8::from(redundancy_2) << 7 | u8::from(redundancy_3) << 6),
        }
        octets
    }

    /// Reads the first codec of an element's value. Reserved configurations stay as they are.
    pub fn decode(value: &[u8]) -> Result<Self, SpeechCodecError> {
        Self::split(value).map(|(codec, _)| codec)
    }

    /// The first codec and what follows it.
    fn split(value: &[u8]) -> Result<(Self, &[u8]), SpeechCodecError> {
        fn next(value: &[u8]) -> Result<(u8, &[u8]), SpeechCodecError> {
            let (octet, rest) = value.split_first().ok_or(SpeechCodecError::Truncated)?;
            Ok((*octet, rest))
        }
        let (header, mut rest) = next(value)?;
        let mut code = header & 0x0f;
        if code == EXTENSION {
            (code, rest) = next(rest)?;
        }
        let codec_type =
            SpeechCodecType::from_code(code).ok_or(SpeechCodecError::UnknownType(code))?;
        let mut octet = || {
            let (octet, after) = next(rest)?;
            rest = after;
            Ok(octet)
        };
        let mut amr = |codec| {
            let configurations = u16::from_le_bytes([octet()?, octet()?]);
            Ok(Codec::Amr(codec, AmrConfigurations(configurations)))
        };
        let codec = match codec_type {
            SpeechCodecType::Fr1 => Codec::Fr1,
            SpeechCodecType::Hr1 => Codec::Hr1,
            SpeechCodecType::Fr2 => Codec::Fr2,
            SpeechCodecType::Fr3 => amr(AmrCodec::Fr)?,
            SpeechCodecType::Hr3 => amr(AmrCodec::Hr)?,
            SpeechCodecType::Hr6 => amr(AmrCodec::Ohr)?,
            SpeechCodecType::Fr5 => Codec::AmrWb(AmrWbCodec::Fr, octet()?),
            SpeechCodecType::Fr4 => Codec::AmrWb(AmrWbCodec::Ofr, octet()?),
            SpeechCodecType::Hr4 => Codec::AmrWb(AmrWbCodec::Ohr, octet()?),
            SpeechCodecType::CsData => {
                let levels = octet()?;
                Codec::CsData {
                    redundancy_2: levels & 0x80 != 0,
                    redundancy_3: levels & 0x40 != 0,
                }
            }
        };
        let codec = Self {
            full_ip: header & 0x80 != 0,
            pcm_over_ip: header & 0x40 != 0,
            pcm_over_tdm: header & 0x20 != 0,
            tfo: header & 0x10 != 0,
            codec,
        };
        Ok((codec, rest))
    }
}

/// The codecs of a Speech Codec List element (3GPP TS 48.008 3.2.2.103). An MSC lists the
/// codecs it prefers first, and a BSS those it supports in any order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SpeechCodecList(pub Vec<SpeechCodec>);

impl SpeechCodecList {
    /// The element's value. A list may be empty.
    pub fn encode(&self) -> Result<Vec<u8>, SpeechCodecError> {
        let value: Vec<u8> = self.0.iter().flat_map(SpeechCodec::encode).collect();
        if value.len() > 255 {
            return Err(SpeechCodecError::TooLong);
        }
        Ok(value)
    }

    /// Reads an element's value, with codecs that aren't [valid](SpeechCodec::is_valid).
    pub fn decode(mut value: &[u8]) -> Result<Self, SpeechCodecError> {
        let mut codecs = Vec::new();
        while !value.is_empty() {
            let (codec, rest) = SpeechCodec::split(value)?;
            codecs.push(codec);
            value = rest;
        }
        Ok(Self(codecs))
    }
}

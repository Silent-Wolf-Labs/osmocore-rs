// SPDX-License-Identifier: GPL-3.0-or-later

//! The Channel Type element.

use std::fmt;

use super::PermittedSpeech;

/// The speech versions an element has room for, in octets 5 to 5h.
const MAX_SPEECH_VERSIONS: usize = 9;
/// The bit that says that another octet follows.
const EXTENSION: u8 = 0x80;

/// Why a Channel Type couldn't be encoded or decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ChannelTypeError {
    /// The value ends early, or its last octet says that another follows.
    Truncated,
    /// A reserved speech or data indicator.
    Indicator(u8),
    /// A channel rate and type that's reserved for this indicator.
    Rate(u8),
    /// No known speech version among those permitted, the first of which is this.
    SpeechVersion(u8),
    /// This many speech versions, which isn't 1 to 9.
    SpeechVersions(usize),
    /// A data rate that doesn't fit 6 bits.
    DataRate(u8),
    /// This many traffic channels, which isn't 1 to 8.
    TrafficChannels(u8),
    /// A transparent service with allowed radio interface rates.
    TransparentExtended,
}

impl fmt::Display for ChannelTypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("channel type is too short"),
            Self::Indicator(code) => write!(f, "reserved speech or data indicator {code}"),
            Self::Rate(code) => write!(f, "reserved channel rate and type {code:#x}"),
            Self::SpeechVersion(code) => write!(f, "unknown speech version {code:#x}"),
            Self::SpeechVersions(count) => write!(f, "{count} speech versions, not 1 to 9"),
            Self::DataRate(code) => write!(f, "data rate {code:#x} doesn't fit 6 bits"),
            Self::TrafficChannels(count) => write!(f, "{count} traffic channels, not 1 to 8"),
            Self::TransparentExtended => {
                f.write_str("transparent service with allowed radio interface rates")
            }
        }
    }
}

impl std::error::Error for ChannelTypeError {}

codes! {
    /// The channels allowed for a speech call. A preference between speech versions is in
    /// their order.
    pub enum SpeechChannelRate {
        0x08 Full = "full rate",
        0x09 Half = "half rate",
        0x0a FullPreferred = "full rate preferred",
        0x0b HalfPreferred = "half rate preferred",
        0x0f BySpeechVersion = "by speech version",
        0x1a FullPreferredNoChange = "full rate preferred, no change",
        0x1b HalfPreferredNoChange = "half rate preferred, no change",
        0x1f BySpeechVersionNoChange = "by speech version, no change",
    }
}

codes! {
    /// The channels allowed for signalling.
    pub enum SignallingChannelRate {
        0x00 Any = "SDCCH, full or half rate",
        0x01 Sdcch = "SDCCH",
        0x02 SdcchOrFull = "SDCCH or full rate",
        0x03 SdcchOrHalf = "SDCCH or half rate",
        0x08 Full = "full rate",
        0x09 Half = "half rate",
        0x0a FullPreferred = "full rate preferred",
        0x0b HalfPreferred = "half rate preferred",
        0x1a FullPreferredNoChange = "full rate preferred, no change",
        0x1b HalfPreferredNoChange = "half rate preferred, no change",
    }
}

/// The channels allowed for a data call. "No change" is for after the first allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DataChannelRate {
    /// One full rate channel.
    Full,
    /// One half rate channel.
    Half,
    /// One channel of either rate, preferably full.
    FullPreferred,
    /// One channel of either rate, preferably half.
    HalfPreferred,
    /// As `FullPreferred`, with no change.
    FullPreferredNoChange,
    /// As `HalfPreferred`, with no change.
    HalfPreferredNoChange,
    /// Full rate channels in a multislot configuration.
    Multislot {
        /// The most traffic channels, 1 to 8.
        max_channels: u8,
        /// Whether their number and rates may change after the first allocation.
        changes_allowed: bool,
    },
}

impl DataChannelRate {
    fn code(self) -> Result<u8, ChannelTypeError> {
        Ok(match self {
            Self::Full => 0x08,
            Self::Half => 0x09,
            Self::FullPreferred => 0x0a,
            Self::HalfPreferred => 0x0b,
            Self::FullPreferredNoChange => 0x1a,
            Self::HalfPreferredNoChange => 0x1b,
            Self::Multislot {
                max_channels: count @ 1..=8,
                changes_allowed,
            } => (if changes_allowed { 0x20 } else { 0x30 }) | (count - 1),
            Self::Multislot { max_channels, .. } => {
                return Err(ChannelTypeError::TrafficChannels(max_channels));
            }
        })
    }

    fn from_code(code: u8) -> Result<Self, ChannelTypeError> {
        Ok(match code {
            0x08 => Self::Full,
            0x09 => Self::Half,
            0x0a => Self::FullPreferred,
            0x0b => Self::HalfPreferred,
            0x1a => Self::FullPreferredNoChange,
            0x1b => Self::HalfPreferredNoChange,
            0x20..=0x27 | 0x30..=0x37 => Self::Multislot {
                max_channels: (code & 7) + 1,
                changes_allowed: code < 0x30,
            },
            _ => return Err(ChannelTypeError::Rate(code)),
        })
    }
}

codes! {
    /// The data rate of a transparent service on one traffic channel, in kbit/s.
    pub enum TransparentRate {
        0x10 R9k6 = "9.6",
        0x11 R4k8 = "4.8",
        0x12 R2k4 = "2.4",
        0x13 R1k2 = "1.2",
        0x14 R600 = "0.6",
        0x15 R1200And75 = "1.2/0.075",
        0x18 R14k4 = "14.4",
        0x39 R28k8 = "28.8",
        0x3a R32k = "32.0",
    }
}

codes! {
    /// The radio interface rate of a non-transparent service on one traffic channel, in
    /// kbit/s.
    pub enum NonTransparentRate {
        0x00 R12kOr6k = "12.0 on full rate, 6.0 on half rate",
        0x10 R12k = "12.0",
        0x11 R6k = "6.0",
        0x18 R14k5 = "14.5",
        0x31 R29k = "29.0",
        0x34 R43k5 = "43.5",
    }
}

codes! {
    /// The user rate of a transparent service in a multislot configuration, in kbit/s.
    pub enum MultislotTransparentRate {
        0x10 R9k6 = "9.6",
        0x11 R32k = "32",
        0x18 R14k4 = "14.4",
        0x19 R19k2 = "19.2",
        0x1a R28k8 = "28.8",
        0x1b R38k4 = "38.4",
        0x1c R48k = "48",
        0x1d R56k = "56",
        0x1e R56kBitTransparent = "56, bit transparent",
        0x1f R64kBitTransparent = "64, bit transparent",
    }
}

codes! {
    /// The total radio interface rate of a non-transparent service in a multislot
    /// configuration, in kbit/s. It depends on the rate of each channel.
    pub enum MultislotNonTransparentRate {
        0x10 R12k = "12.0",
        0x11 R18k = "18.0/14.5",
        0x12 R24k = "24.0",
        0x13 R36k = "36.0/29.0",
        0x14 R48k = "48.0/43.5",
        0x16 R58k = "58",
    }
}

codes! {
    /// Which direction should have the higher rate.
    pub enum AsymmetryPreference {
        0x00 NotApplicable = "symmetric",
        0x01 Uplink = "uplink biased",
        0x02 Downlink = "downlink biased",
    }
}

/// The radio interface rates a non-transparent service may use on each channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AllowedRates {
    /// The sum of the constants for the rates allowed.
    pub rates: u8,
    /// The preferred asymmetry. Without one, symmetry is presumed.
    pub asymmetry: Option<AsymmetryPreference>,
}

impl AllowedRates {
    /// 6.0 kbit/s, TCH/F4.8.
    pub const R6K: u8 = 0x01;
    /// 12.0 kbit/s, TCH/F9.6.
    pub const R12K: u8 = 0x02;
    /// 14.5 kbit/s, TCH/F14.4.
    pub const R14K5: u8 = 0x08;
    /// 29.0 kbit/s, TCH/F28.8.
    pub const R29K: u8 = 0x10;
    /// 32.0 kbit/s, TCH/F32.0.
    pub const R32K: u8 = 0x20;
    /// 43.5 kbit/s, TCH/F43.2.
    pub const R43K5: u8 = 0x40;

    /// Every rate, without the spare bit.
    const ALL: u8 = 0x7b;
}

/// A data service. The meaning of `rate` depends on the channels: with
/// [`DataChannelRate::Multislot`] it's a [`MultislotTransparentRate`] or
/// [`MultislotNonTransparentRate`], otherwise a [`TransparentRate`] or
/// [`NonTransparentRate`]. Decoding doesn't check it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DataService {
    /// A transparent service.
    Transparent {
        /// The code of the data rate.
        rate: u8,
    },
    /// A non-transparent service.
    NonTransparent {
        /// The code of the radio interface rate that's wanted.
        rate: u8,
        /// The rates allowed, if the element says.
        allowed: Option<AllowedRates>,
    },
}

/// The value of a Channel Type element (3GPP TS 48.008 3.2.2.11): what an MSC asks a BSS to
/// allocate.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{ChannelType, PermittedSpeech, SpeechChannelRate};
///
/// let channel = ChannelType::Speech {
///     rate: SpeechChannelRate::HalfPreferred,
///     versions: vec![PermittedSpeech::Hr3, PermittedSpeech::Fr3],
///     ctm: false,
/// };
/// let value = [0x01, 0x0b, 0xa5, 0x21];
/// assert_eq!(channel.encode().unwrap(), value);
/// assert_eq!(ChannelType::decode(&value), Ok(channel));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ChannelType {
    /// A speech call.
    Speech {
        /// The channels allowed.
        rate: SpeechChannelRate,
        /// The speech versions permitted, 1 to 9 of them, with the preferred first.
        versions: Vec<PermittedSpeech>,
        /// Whether the call has CTM text telephony.
        ctm: bool,
    },
    /// A data call.
    Data {
        /// The channels allowed.
        rate: DataChannelRate,
        /// The service.
        service: DataService,
    },
    /// Signalling only.
    Signalling(SignallingChannelRate),
}

impl ChannelType {
    /// The element's value, of 3 to 11 octets.
    pub fn encode(&self) -> Result<Vec<u8>, ChannelTypeError> {
        Ok(match self {
            Self::Speech {
                rate,
                versions,
                ctm,
            } => {
                let (last, others) = versions
                    .split_last()
                    .filter(|_| versions.len() <= MAX_SPEECH_VERSIONS)
                    .ok_or(ChannelTypeError::SpeechVersions(versions.len()))?;
                let mut value = vec![if *ctm { 4 } else { 1 }, rate.code()];
                value.extend(others.iter().map(|version| version.code() | EXTENSION));
                value.push(last.code());
                value
            }
            Self::Data { rate, service } => {
                let mut value = vec![2, rate.code()?];
                let (DataService::Transparent { rate } | DataService::NonTransparent { rate, .. }) =
                    *service;
                if rate > 0x3f {
                    return Err(ChannelTypeError::DataRate(rate));
                }
                match *service {
                    DataService::Transparent { .. } => value.push(rate),
                    DataService::NonTransparent { allowed: None, .. } => value.push(0x40 | rate),
                    DataService::NonTransparent {
                        allowed: Some(allowed),
                        ..
                    } => {
                        value.push(EXTENSION | 0x40 | rate);
                        let rates = allowed.rates & AllowedRates::ALL;
                        match allowed.asymmetry {
                            None => value.push(rates),
                            Some(asymmetry) => {
                                value.extend([EXTENSION | rates, asymmetry.code() << 5]);
                            }
                        }
                    }
                }
                value
            }
            Self::Signalling(rate) => vec![3, rate.code(), 0],
        })
    }

    /// Reads an element's value. Speech versions that aren't known are left out, unless
    /// there are no others, and so is a reserved asymmetry preference. Additional octets and
    /// spare bits are ignored.
    pub fn decode(value: &[u8]) -> Result<Self, ChannelTypeError> {
        let &[indicator, rate, ref octets @ ..] = value else {
            return Err(ChannelTypeError::Truncated);
        };
        let &[first, ..] = octets else {
            return Err(ChannelTypeError::Truncated);
        };
        let unknown_rate = ChannelTypeError::Rate(rate);
        match indicator & 0x0f {
            indicator @ (1 | 4) => {
                let rate = SpeechChannelRate::from_code(rate).ok_or(unknown_rate)?;
                let last = octets
                    .iter()
                    .take(MAX_SPEECH_VERSIONS)
                    .position(|octet| octet & EXTENSION == 0);
                // The last octet there is room for ends the list, whatever it says.
                let count = match last {
                    Some(last) => last + 1,
                    None if octets.len() >= MAX_SPEECH_VERSIONS => MAX_SPEECH_VERSIONS,
                    None => return Err(ChannelTypeError::Truncated),
                };
                let versions: Vec<_> = octets[..count]
                    .iter()
                    .filter_map(|octet| PermittedSpeech::from_code(octet & !EXTENSION))
                    .collect();
                if versions.is_empty() {
                    return Err(ChannelTypeError::SpeechVersion(first & !EXTENSION));
                }
                Ok(Self::Speech {
                    rate,
                    versions,
                    ctm: indicator == 4,
                })
            }
            2 => Ok(Self::Data {
                rate: DataChannelRate::from_code(rate)?,
                service: DataService::decode(octets)?,
            }),
            3 => SignallingChannelRate::from_code(rate)
                .map(Self::Signalling)
                .ok_or(unknown_rate),
            indicator => Err(ChannelTypeError::Indicator(indicator)),
        }
    }
}

impl DataService {
    /// Reads octets 5 to 5b.
    fn decode(octets: &[u8]) -> Result<Self, ChannelTypeError> {
        let octet = |index| {
            octets
                .get(index)
                .copied()
                .ok_or(ChannelTypeError::Truncated)
        };
        let first = octet(0)?;
        let rate = first & 0x3f;
        let extended = first & EXTENSION != 0;
        if first & 0x40 == 0 {
            return if extended {
                Err(ChannelTypeError::TransparentExtended)
            } else {
                Ok(Self::Transparent { rate })
            };
        }
        if !extended {
            return Ok(Self::NonTransparent {
                rate,
                allowed: None,
            });
        }
        let rates = octet(1)?;
        let asymmetry = if rates & EXTENSION != 0 {
            AsymmetryPreference::from_code(octet(2)? >> 5 & 3)
        } else {
            None
        };
        Ok(Self::NonTransparent {
            rate,
            allowed: Some(AllowedRates {
                rates: rates & AllowedRates::ALL,
                asymmetry,
            }),
        })
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later

//! The Chosen Channel and Current Channel Type elements. libosmocore leaves their octets to
//! its callers.

codes! {
    /// The channel of a Chosen Channel or Current Channel Type.
    pub enum AllocatedChannel {
        0x00 None = "none",
        0x01 Sdcch = "SDCCH",
        0x04 Full8 = "8 full rate TCHs",
        0x08 Full1 = "1 full rate TCH",
        0x09 Half = "1 half rate TCH",
        0x0a Full2 = "2 full rate TCHs",
        0x0b Full3 = "3 full rate TCHs",
        0x0c Full4 = "4 full rate TCHs",
        0x0d Full5 = "5 full rate TCHs",
        0x0e Full6 = "6 full rate TCHs",
        0x0f Full7 = "7 full rate TCHs",
    }
}

codes! {
    /// The channel mode of a Chosen Channel. The data rates are those on the radio interface
    /// in kbit/s, downlink first where they differ.
    pub enum ChosenChannelMode {
        0x00 None = "no indication",
        0x01 Data29k = "data, 29.0",
        0x02 Data32k = "data, 32.0",
        0x03 Data43k5 = "data, 43.5",
        0x04 Data43k5And14k5 = "data, 43.5/14.5",
        0x05 Data29kAnd14k5 = "data, 29.0/14.5",
        0x06 Data43k5And29k = "data, 43.5/29.0",
        0x07 Data14k5And43k5 = "data, 14.5/43.5",
        0x08 Signalling = "signalling only",
        0x09 Speech = "speech",
        0x0a Data14k5And29k = "data, 14.5/29.0",
        0x0b Data12k = "data, 12.0",
        0x0c Data6k = "data, 6.0",
        0x0d Data3k6 = "data, 3.6",
        0x0e Data14k5 = "data, 14.5",
        0x0f Data29kAnd43k5 = "data, 29.0/43.5",
    }
}

codes! {
    /// The channel mode of a Current Channel Type, which has other codes than that of a
    /// Chosen Channel. The data rates are those on the radio interface in kbit/s, downlink
    /// first where they differ.
    pub enum CurrentChannelMode {
        0x00 Signalling = "signalling only",
        0x01 Speech = "speech",
        0x02 Data43k5And14k5 = "data, 43.5/14.5",
        0x03 Data12k = "data, 12.0",
        0x04 Data6k = "data, 6.0",
        0x05 Data3k6 = "data, 3.6",
        0x06 Data14k5 = "data, 14.5",
        0x07 Data29k = "data, 29.0",
        0x08 Data32k = "data, 32.0",
        0x09 Data43k5 = "data, 43.5",
        0x0a Data29kAnd14k5 = "data, 29.0/14.5",
        0x0b Data43k5And29k = "data, 43.5/29.0",
        0x0c Data14k5And43k5 = "data, 14.5/43.5",
        0x0d Data14k5And29k = "data, 14.5/29.0",
        0x0e Data29kAnd43k5 = "data, 29.0/43.5",
    }
}

/// The value of a Chosen Channel element (3GPP TS 48.008 3.2.2.33): the channel a BSS
/// allocated.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{AllocatedChannel, ChosenChannel, ChosenChannelMode};
///
/// let channel = ChosenChannel::new(ChosenChannelMode::Speech, AllocatedChannel::Half);
/// assert_eq!(channel.0, 0x99);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChosenChannel(pub u8);

impl ChosenChannel {
    /// A channel in this mode.
    pub const fn new(mode: ChosenChannelMode, channel: AllocatedChannel) -> Self {
        Self(mode.code() << 4 | channel.code())
    }

    /// The mode.
    pub const fn mode(self) -> Option<ChosenChannelMode> {
        ChosenChannelMode::from_code(self.0 >> 4)
    }

    /// The channel, or `None` for a reserved code. [`AllocatedChannel::None`] is for a group
    /// call without one.
    pub const fn channel(self) -> Option<AllocatedChannel> {
        AllocatedChannel::from_code(self.0 & 0x0f)
    }
}

/// The value of a Current Channel Type 1 element (3GPP TS 48.008 3.2.2.49): the channel a
/// mobile station has before a handover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CurrentChannelType1(pub u8);

impl CurrentChannelType1 {
    /// A channel in this mode.
    pub const fn new(mode: CurrentChannelMode, channel: AllocatedChannel) -> Self {
        Self(mode.code() << 4 | channel.code())
    }

    /// The mode. For an unknown one, assume that the mode is to be changed.
    pub const fn mode(self) -> Option<CurrentChannelMode> {
        CurrentChannelMode::from_code(self.0 >> 4)
    }

    /// The channel. For an unknown one, assume that the channel is to be changed.
    pub const fn channel(self) -> Option<AllocatedChannel> {
        current_channel(self.0)
    }
}

/// The value of a Current Channel Type 2 field element (3GPP TS 48.008 3.2.3.2), the mode
/// before the channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CurrentChannelType2(pub [u8; 2]);

impl CurrentChannelType2 {
    /// A channel in this mode. This element has no codes for data above 14.5 kbit/s or at
    /// different rates: those say that no information is provided.
    pub const fn new(mode: CurrentChannelMode, channel: AllocatedChannel) -> Self {
        Self([mode.code(), channel.code()])
    }

    /// The mode, or `None` if no information is provided.
    pub const fn mode(self) -> Option<CurrentChannelMode> {
        match self.0[0] & 0x0f {
            code @ (0 | 1 | 3..=6) => CurrentChannelMode::from_code(code),
            _ => None,
        }
    }

    /// The channel, or `None` if no information is provided.
    pub const fn channel(self) -> Option<AllocatedChannel> {
        current_channel(self.0[1])
    }
}

/// The channel in the low bits, of which 0 is reserved in a Current Channel Type.
const fn current_channel(octet: u8) -> Option<AllocatedChannel> {
    match octet & 0x0f {
        0 => None,
        code => AllocatedChannel::from_code(code),
    }
}

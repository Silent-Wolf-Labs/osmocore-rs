// SPDX-License-Identifier: GPL-3.0-or-later

//! The elements of voice group calls (VGCS) and voice broadcast calls (VBS).

use std::fmt;

codes! {
    /// The priority of a voice group or broadcast call (3GPP TS 24.008 table 10.5.8).
    ///
    /// Level A is the highest, then B, then 0 to 4.
    pub enum CallPriority {
        0x00 None = "none",
        0x01 Level4 = "level 4",
        0x02 Level3 = "level 3",
        0x03 Level2 = "level 2",
        0x04 Level1 = "level 1",
        0x05 Level0 = "level 0",
        0x06 LevelB = "level B",
        0x07 LevelA = "level A",
    }
}

codes! {
    /// How soon a group call needs its channel (3GPP TS 48.008 3.2.2.52).
    pub enum AssignmentRequirement {
        0x00 DelayAllowed = "delay allowed",
        0x01 Immediate = "immediate until the end of the call",
        0x02 ImmediateOnDemand = "immediate, with release on demand",
    }
}

codes! {
    /// The priority of a talker in a voice group call (3GPP TS 48.008 3.2.2.89).
    pub enum TalkerPriority {
        0x00 Normal = "normal",
        0x01 Privileged = "privileged",
        0x02 Emergency = "emergency",
    }
}

codes! {
    /// The state of a group call in a cell (3GPP TS 48.008 3.2.2.94).
    pub enum GroupCallCellStatus {
        0x00 Established = "established",
        0x01 ToBeEstablished = "to be established",
        0x02 ReleasedNoUser = "released, no user",
        0x03 NotEstablished = "not established",
    }
}

/// Why an element of a group call couldn't be encoded or decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum GroupCallError {
    /// The value ends too early.
    Truncated,
    /// A group or broadcast call reference of over 27 bits.
    Reference(u32),
    /// A group cipher key number over 15.
    CipherKey(u8),
    /// A priority level that isn't 1 to 14, or 15 for no priority.
    PriorityLevel(u8),
    /// A data identifier over 15.
    DataIdentifier(u8),
    /// A talker identity of this many bits, not 1 to 136, or with octets for another number.
    TalkerIdentityBits(usize),
    /// An MSISDN of this many digits, over 20.
    MsisdnDigits(usize),
}

impl fmt::Display for GroupCallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("group call element is too short"),
            Self::Reference(number) => {
                write!(f, "group call reference {number} has over 27 bits")
            }
            Self::CipherKey(number) => write!(f, "group cipher key number {number} is over 15"),
            Self::PriorityLevel(level) => write!(f, "priority level {level} isn't 1 to 15"),
            Self::DataIdentifier(number) => write!(f, "data identifier {number} is over 15"),
            Self::TalkerIdentityBits(bits) => {
                write!(f, "talker identity can't have {bits} bits")
            }
            Self::MsisdnDigits(digits) => write!(f, "MSISDN of {digits} digits, over 20"),
        }
    }
}

impl std::error::Error for GroupCallError {}

/// Whether anybody can talk in a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GroupCallService {
    /// A voice broadcast call (VBS): only its originator talks.
    Broadcast,
    /// A voice group call (VGCS).
    Group,
}

/// The value of a Group Call Reference element (3GPP TS 48.008 3.2.2.55): a Descriptive
/// group or broadcast call reference (3GPP TS 24.008 10.5.1.9) without its identifier.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{CallPriority, GroupCallReference, GroupCallService};
///
/// let call = GroupCallReference {
///     reference: 0x1234,
///     service: GroupCallService::Group,
///     acknowledgement: false,
///     priority: CallPriority::Level0,
///     cipher_key: 3,
/// };
/// let value = call.encode()?;
/// assert_eq!(value, [0x00, 0x02, 0x46, 0x95, 0x30]);
/// assert_eq!(GroupCallReference::decode(&value)?, call);
/// # Ok::<(), osmocore_rs::gsm::gsm0808::GroupCallError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GroupCallReference {
    /// The number of the call, of 27 bits.
    pub reference: u32,
    /// The kind of call.
    pub service: GroupCallService,
    /// Whether the mobile stations have to acknowledge the call.
    pub acknowledgement: bool,
    /// The priority.
    pub priority: CallPriority,
    /// The number of the group cipher key, 1 to 15, or 0 for no ciphering.
    pub cipher_key: u8,
}

impl GroupCallReference {
    /// The element's value.
    pub const fn encode(&self) -> Result<[u8; 5], GroupCallError> {
        if self.reference >= 1 << 27 {
            return Err(GroupCallError::Reference(self.reference));
        }
        if self.cipher_key > 15 {
            return Err(GroupCallError::CipherKey(self.cipher_key));
        }
        let [a, b, c, low] = (self.reference << 5).to_be_bytes();
        let service = matches!(self.service, GroupCallService::Group) as u8;
        let flags = service << 4 | (self.acknowledgement as u8) << 3 | self.priority.code();
        Ok([a, b, c, low | flags, self.cipher_key << 4])
    }

    /// Reads the element's value. It ignores the spare bits and octets after the fifth.
    pub fn decode(value: &[u8]) -> Result<Self, GroupCallError> {
        let [a, b, c, d, e] = *value.first_chunk().ok_or(GroupCallError::Truncated)?;
        Ok(Self {
            reference: u32::from_be_bytes([a, b, c, d]) >> 5,
            service: if d & 0x10 != 0 {
                GroupCallService::Group
            } else {
                GroupCallService::Broadcast
            },
            acknowledgement: d & 0x08 != 0,
            priority: CallPriority::from_code(d & 7).expect("every value of 3 bits is assigned"),
            cipher_key: e >> 4,
        })
    }
}

/// The value of a Priority element (3GPP TS 48.008 3.2.2.18): that of a request for a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RequestPriority {
    /// Whether the request may preempt a connection.
    pub preempts: bool,
    /// The level, from 1, the highest, to 14. 15 is for no priority.
    pub level: u8,
    /// Whether the request may wait in a queue.
    pub queuing: bool,
    /// Whether another request may preempt the connection.
    pub preemptible: bool,
}

impl RequestPriority {
    /// The element's octet.
    pub const fn encode(&self) -> Result<u8, GroupCallError> {
        if self.level == 0 || self.level > 15 {
            return Err(GroupCallError::PriorityLevel(self.level));
        }
        Ok((self.preempts as u8) << 6
            | self.level << 2
            | (self.queuing as u8) << 1
            | self.preemptible as u8)
    }

    /// Reads the element's value. It ignores the spare bit and octets after the first. Level 0
    /// is reserved, but can be there.
    pub fn decode(value: &[u8]) -> Result<Self, GroupCallError> {
        let octet = *value.first().ok_or(GroupCallError::Truncated)?;
        Ok(Self {
            preempts: octet & 0x40 != 0,
            level: octet >> 2 & 0x0f,
            queuing: octet & 2 != 0,
            preemptible: octet & 1 != 0,
        })
    }
}

/// The value of a VGCS Feature Flags element (3GPP TS 48.008 3.2.2.88): the options for a call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct VgcsFeatureFlags {
    /// Talker priority.
    pub talker_priority: bool,
    /// The cells share an A interface circuit. A BSS must not set this.
    pub circuit_sharing: bool,
    /// The cells share an A interface link. A BSS must not set this.
    pub link_sharing: bool,
    /// The BSS establishes the call again after it's lost.
    pub reestablishment: bool,
    /// The talker has a dedicated channel.
    pub talker_channel: bool,
}

impl VgcsFeatureFlags {
    /// The element's octet.
    pub const fn encode(&self) -> u8 {
        self.talker_priority as u8
            | (self.circuit_sharing as u8) << 1
            | (self.link_sharing as u8) << 2
            | (self.reestablishment as u8) << 3
            | (self.talker_channel as u8) << 4
    }

    /// Reads the element's value. It ignores the spare bits and octets after the first.
    pub fn decode(value: &[u8]) -> Result<Self, GroupCallError> {
        let octet = *value.first().ok_or(GroupCallError::Truncated)?;
        Ok(Self {
            talker_priority: octet & 1 != 0,
            circuit_sharing: octet & 2 != 0,
            link_sharing: octet & 4 != 0,
            reestablishment: octet & 8 != 0,
            talker_channel: octet & 0x10 != 0,
        })
    }
}

/// The value of a Data Identity element (3GPP TS 48.008 3.2.2.99, 3GPP TS 44.018 10.5.2.73):
/// what application data is and who gets it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DataIdentity {
    /// Whether this confirms data, instead of being new data.
    pub confirmation: bool,
    /// The number of the data, or of the data it confirms, up to 15.
    pub identifier: u8,
    /// Whether the talkers and listeners get it.
    pub to_talkers_and_listeners: bool,
    /// Whether the dispatchers get it.
    pub to_dispatchers: bool,
    /// Whether the network application gets it.
    pub to_network_application: bool,
}

impl DataIdentity {
    /// The element's octet.
    pub const fn encode(&self) -> Result<u8, GroupCallError> {
        if self.identifier > 15 {
            return Err(GroupCallError::DataIdentifier(self.identifier));
        }
        Ok((self.to_talkers_and_listeners as u8) << 7
            | (self.to_dispatchers as u8) << 6
            | (self.to_network_application as u8) << 5
            | self.identifier << 1
            | self.confirmation as u8)
    }

    /// Reads the element's value. It ignores octets after the first.
    pub fn decode(value: &[u8]) -> Result<Self, GroupCallError> {
        let octet = *value.first().ok_or(GroupCallError::Truncated)?;
        Ok(Self {
            confirmation: octet & 1 != 0,
            identifier: octet >> 1 & 0x0f,
            to_talkers_and_listeners: octet & 0x80 != 0,
            to_dispatchers: octet & 0x40 != 0,
            to_network_application: octet & 0x20 != 0,
        })
    }
}

/// The value of a Talker Identity element (3GPP TS 48.008 3.2.2.91): 1 to 136 bits about the
/// current talker.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::TalkerIdentity;
///
/// let talker = TalkerIdentity::new(&[0x12, 0x34, 0x50], 20)?;
/// assert_eq!(talker.encode(), [0x04, 0x12, 0x34, 0x50]);
/// assert_eq!(TalkerIdentity::decode(&[0x04, 0x12, 0x34, 0x50])?, talker);
/// # Ok::<(), osmocore_rs::gsm::gsm0808::GroupCallError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TalkerIdentity {
    octets: Vec<u8>,
    bits: usize,
}

impl TalkerIdentity {
    /// The most octets an identity has.
    pub const MAX_OCTETS: usize = 17;

    /// The first `bits` bits of `octets`, from the most significant bit of the first octet.
    /// There must be just enough octets for them. The bits left over in the last one are kept,
    /// and should be 0.
    pub fn new(octets: &[u8], bits: usize) -> Result<Self, GroupCallError> {
        if bits == 0 || octets.len() > Self::MAX_OCTETS || octets.len() != bits.div_ceil(8) {
            return Err(GroupCallError::TalkerIdentityBits(bits));
        }
        Ok(Self {
            octets: octets.to_vec(),
            bits,
        })
    }

    /// The octets.
    pub fn octets(&self) -> &[u8] {
        &self.octets
    }

    /// How many bits of them count.
    pub const fn bits(&self) -> usize {
        self.bits
    }

    /// The element's value.
    pub fn encode(&self) -> Vec<u8> {
        let filler = self.octets.len() * 8 - self.bits;
        [&[filler as u8], self.octets.as_slice()].concat()
    }

    /// Reads the element's value. It ignores the spare bits and octets after the 17 of the
    /// longest identity.
    pub fn decode(value: &[u8]) -> Result<Self, GroupCallError> {
        let (filler, octets) = value.split_first().ok_or(GroupCallError::Truncated)?;
        let octets = &octets[..octets.len().min(Self::MAX_OCTETS)];
        if octets.is_empty() {
            return Err(GroupCallError::Truncated);
        }
        Self::new(octets, octets.len() * 8 - usize::from(filler & 7))
    }
}

/// The value of a VSTK_RAND Information element (3GPP TS 48.008 3.2.2.83): the 36-bit random
/// number that the ciphering keys of a group call are made with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VstkRand(u64);

impl VstkRand {
    /// The number, or `None` if it has over 36 bits.
    pub const fn new(number: u64) -> Option<Self> {
        if number < 1 << 36 {
            Some(Self(number))
        } else {
            None
        }
    }

    /// The number.
    pub const fn number(self) -> u64 {
        self.0
    }

    /// The element's value.
    pub const fn encode(self) -> [u8; 5] {
        let [_, _, _, a, b, c, d, e] = (self.0 << 4).to_be_bytes();
        [a, b, c, d, e]
    }

    /// Reads the element's value. It ignores the spare bits and octets after the fifth.
    pub fn decode(value: &[u8]) -> Result<Self, GroupCallError> {
        let [a, b, c, d, e] = *value.first_chunk().ok_or(GroupCallError::Truncated)?;
        Ok(Self(u64::from_be_bytes([0, 0, 0, a, b, c, d, e]) >> 4))
    }
}

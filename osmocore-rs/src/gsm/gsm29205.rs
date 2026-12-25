// SPDX-License-Identifier: GPL-3.0-or-later

//! The Global Call Reference of 3GPP TS 29.205, which identifies a call across networks so
//! that a BSS can switch it locally (LCLS). BSSMAP carries it in the Global Call Reference
//! element (3GPP TS 48.008 3.2.2.115).

use std::fmt;

/// Octets of the encoding besides the network ID: three lengths, the node ID and the call
/// reference ID.
const FIXED_OCTETS: usize = 3 + 2 + 5;

/// Why a Global Call Reference couldn't be built or decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GcrError {
    /// The input ends before the Global Call Reference does.
    Truncated,
    /// A network ID of this many octets, which isn't 3 to 5.
    NetworkIdLength(usize),
    /// A node ID of this many octets, which isn't 2.
    NodeIdLength(u8),
    /// A call reference ID of this many octets, which isn't 5.
    CallReferenceIdLength(u8),
}

impl fmt::Display for GcrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("Global Call Reference is too short"),
            Self::NetworkIdLength(len) => write!(f, "network ID of {len} octets, not 3 to 5"),
            Self::NodeIdLength(len) => write!(f, "node ID of {len} octets, not 2"),
            Self::CallReferenceIdLength(len) => {
                write!(f, "call reference ID of {len} octets, not 5")
            }
        }
    }
}

impl std::error::Error for GcrError {}

/// A Global Call Reference (3GPP TS 29.205 table B.2.1.9.1).
///
/// ```
/// use osmocore_rs::gsm::gsm29205::GlobalCallReference;
///
/// let gcr = GlobalCallReference::new(&[0x51, 0x52, 0x53], 0xdead, [1, 2, 3, 4, 5]).unwrap();
/// let bytes = gcr.encode();
/// assert_eq!(bytes, [3, 0x51, 0x52, 0x53, 2, 0xde, 0xad, 5, 1, 2, 3, 4, 5]);
/// assert_eq!(GlobalCallReference::decode(&bytes), Ok(gcr));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlobalCallReference {
    /// The network ID, with zeros after it.
    network_id: [u8; 5],
    network_id_len: u8,
    node_id: u16,
    call_reference_id: [u8; 5],
}

impl GlobalCallReference {
    /// A reference to the call `call_reference_id` of the node `node_id` in the network
    /// `network_id`, which is 3 to 5 octets long.
    pub fn new(
        network_id: &[u8],
        node_id: u16,
        call_reference_id: [u8; 5],
    ) -> Result<Self, GcrError> {
        if !(3..=5).contains(&network_id.len()) {
            return Err(GcrError::NetworkIdLength(network_id.len()));
        }
        let mut padded = [0; 5];
        padded[..network_id.len()].copy_from_slice(network_id);
        Ok(Self {
            network_id: padded,
            network_id_len: network_id.len() as u8,
            node_id,
            call_reference_id,
        })
    }

    /// The network that generated the reference.
    pub fn network_id(&self) -> &[u8] {
        &self.network_id[..usize::from(self.network_id_len)]
    }

    /// The node within that network.
    pub const fn node_id(&self) -> u16 {
        self.node_id
    }

    /// The call within that node.
    pub const fn call_reference_id(&self) -> [u8; 5] {
        self.call_reference_id
    }

    /// Octets of the encoding, 13 to 15.
    pub const fn encoded_len(&self) -> usize {
        FIXED_OCTETS + self.network_id_len as usize
    }

    /// The encoding, each part after its length.
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.encoded_len());
        bytes.push(self.network_id_len);
        bytes.extend_from_slice(self.network_id());
        bytes.push(2);
        bytes.extend_from_slice(&self.node_id.to_be_bytes());
        bytes.push(5);
        bytes.extend_from_slice(&self.call_reference_id);
        bytes
    }

    /// Reads a Global Call Reference from the start of `bytes`. Octets after it are ignored.
    pub fn decode(bytes: &[u8]) -> Result<Self, GcrError> {
        let (&network_id_len, rest) = bytes.split_first().ok_or(GcrError::Truncated)?;
        let network_id_len = usize::from(network_id_len);
        if !(3..=5).contains(&network_id_len) {
            return Err(GcrError::NetworkIdLength(network_id_len));
        }
        let (network_id, rest) = rest
            .split_at_checked(network_id_len)
            .ok_or(GcrError::Truncated)?;
        let &[node_len, node_high, node_low, call_len, a, b, c, d, e, ..] = rest else {
            return Err(GcrError::Truncated);
        };
        if node_len != 2 {
            return Err(GcrError::NodeIdLength(node_len));
        }
        if call_len != 5 {
            return Err(GcrError::CallReferenceIdLength(call_len));
        }
        let node_id = u16::from_be_bytes([node_high, node_low]);
        Self::new(network_id, node_id, [a, b, c, d, e])
    }
}

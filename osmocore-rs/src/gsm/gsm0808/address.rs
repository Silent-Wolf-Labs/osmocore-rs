// SPDX-License-Identifier: GPL-3.0-or-later

//! The AoIP Transport Layer Address and Call Identifier elements, which identify a call on an
//! A interface over IP.

use super::ElementLengthError;
use std::net::{IpAddr, SocketAddr};

/// The value of an AoIP Transport Layer Address element (3GPP TS 48.008 3.2.2.102): where
/// one end receives a call's RTP.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::AoipTransportAddress;
///
/// let address = AoipTransportAddress("192.0.2.1:4000".parse().unwrap());
/// assert_eq!(address.encode(), [192, 0, 2, 1, 0x0f, 0xa0]);
/// assert_eq!(AoipTransportAddress::decode(&address.encode()), Ok(address));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AoipTransportAddress(pub SocketAddr);

impl AoipTransportAddress {
    /// The element's value: 6 octets for IPv4, 18 for IPv6. The flow information and scope
    /// of an IPv6 address have no place in it.
    pub fn encode(&self) -> Vec<u8> {
        let mut value = match self.0.ip() {
            IpAddr::V4(ip) => ip.octets().to_vec(),
            IpAddr::V6(ip) => ip.octets().to_vec(),
        };
        value.extend(self.0.port().to_be_bytes());
        value
    }

    /// Reads an element's value. Its length tells IPv4 from IPv6, so any but 6 and
    /// 18 octets are an error.
    pub fn decode(value: &[u8]) -> Result<Self, ElementLengthError> {
        let error = ElementLengthError(value.len());
        let (ip, port) = value.split_last_chunk().ok_or(error)?;
        let ip = if let Ok(ip) = <[u8; 4]>::try_from(ip) {
            IpAddr::from(ip)
        } else {
            IpAddr::from(<[u8; 16]>::try_from(ip).map_err(|_| error)?)
        };
        Ok(Self(SocketAddr::new(ip, u16::from_be_bytes(*port))))
    }
}

/// The value of a Call Identifier element (3GPP TS 48.008 3.2.2.105), which an MSC gives
/// each call over IP. Its octets start with the least significant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CallIdentifier(pub u32);

impl CallIdentifier {
    /// The element's value.
    pub const fn encode(self) -> [u8; 4] {
        self.0.to_le_bytes()
    }

    /// Reads an element's value.
    pub const fn decode(value: [u8; 4]) -> Self {
        Self(u32::from_le_bytes(value))
    }
}

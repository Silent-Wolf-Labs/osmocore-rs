// SPDX-License-Identifier: GPL-3.0-or-later

//! The Diagnostics element.

use super::ElementLengthError;
use std::fmt;

/// The octet of a received message an error was found in, counted from 1 for the message
/// type. 0 is undetermined, and 0xfd to 0xff are the octets of the BSSAP header (3GPP
/// TS 48.008 3.2.2.32). `Display` describes it as libosmocore does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ErrorOctet(pub u8);

impl fmt::Display for ErrorOctet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            0 => "Error location not determined",
            1 => {
                "The first octet of the message received (i.e. the message type) was found \
                 erroneous (unknown)"
            }
            0xfd => "The first octet of the BSSAP header (Discrimination) was found erroneous",
            0xfe => "(DTAP only) The DLCI (second) octet of the BSSAP header was found erroneous",
            0xff => "The last octet of the BSSAP header (length indicator) was found erroneous",
            octet => {
                return write!(
                    f,
                    "The {octet} octet of the message received was found erroneous"
                );
            }
        })
    }
}

/// The most significant bit, from 1 to 8, of the field an error was found in. 0 is no
/// particular part of the octet, and larger values are reserved. `Display` describes it as
/// libosmocore does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ErrorBit(pub u8);

impl fmt::Display for ErrorBit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            0 => f.write_str("No particular part of the octet is indicated"),
            bit @ 1..=8 => write!(
                f,
                "An error was provoked by the field whose most significant bit is in bit \
                 position {bit}"
            ),
            _ => f.write_str("Reserved value"),
        }
    }
}

/// The value of a Diagnostics element (3GPP TS 48.008 3.2.2.32), in which a receiver
/// returns a message it found an error in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diagnostics<'a> {
    /// The octet the error was found in.
    pub octet: ErrorOctet,
    /// The field within that octet.
    pub bit: ErrorBit,
    /// The message with the error, as far as the sender returned it.
    pub message: &'a [u8],
}

impl<'a> Diagnostics<'a> {
    /// Reads the element's value, which is an error if it's too short for the error pointer.
    /// The error pointer's four spare bits are ignored.
    pub fn decode(value: &'a [u8]) -> Result<Self, ElementLengthError> {
        let [octet, bit, message @ ..] = value else {
            return Err(ElementLengthError(value.len()));
        };
        Ok(Self {
            octet: ErrorOctet(*octet),
            bit: ErrorBit(bit & 0x0f),
            message,
        })
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later

//! DTAP, the layer 3 messages that pass between an MSC and a mobile station.

use super::builder::{MessageError, with_header};
use super::{BssapType, DlciSapi};

/// A data link connection identifier (DLCI, GSM 08.06 6.3.2): the radio
/// link of a message. Bits 1 to 3 have its SAPI, and bits 7 and 8 can name the channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Dlci(pub u8);

impl Dlci {
    /// The SAPI, or `None` if it isn't one that GSM uses.
    pub const fn sapi(self) -> Option<DlciSapi> {
        DlciSapi::from_code(self.0 & 7)
    }
}

impl From<DlciSapi> for Dlci {
    fn from(sapi: DlciSapi) -> Self {
        Self(sapi.code())
    }
}

/// A DTAP message (GSM 08.06 6.3.2): a layer 3 message with the link it's for.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{DlciSapi, Dtap};
///
/// let dtap = Dtap {
///     dlci: DlciSapi::Sms.into(),
///     message: vec![0x09, 0x04],
/// };
/// assert_eq!(dtap.encode()?, [0x01, 0x03, 0x02, 0x09, 0x04]);
/// # Ok::<(), osmocore_rs::gsm::gsm0808::MessageError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dtap {
    /// The link.
    pub dlci: Dlci,
    /// The layer 3 message, of up to 255 octets.
    pub message: Vec<u8>,
}

impl Dtap {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        with_header(&[BssapType::Dtap.code(), self.dlci.0], &self.message)
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later

//! Writing a message's elements and the BSSAP header, and why that can fail.

use std::fmt;

use super::{
    AoipTransportAddress, BssapType, Cause, CellIdentifierError, ChannelTypeError, ElementId,
    EncryptionInformationError, MessageType, SpeechCodecError, SpeechCodecList,
};
use crate::gsm::auth::Kc128;

/// Why a message couldn't be encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageError {
    /// The message has this many octets after its header, whose length octet counts up to 255.
    TooLong(usize),
    /// None of the elements is there, though the message needs at least one.
    NoElement,
    /// A5/4 is permitted, but there's no Kc128 for it.
    MissingKc128,
    /// Classmark 2 information of this many octets, not 2 or 3.
    Classmark2Length(usize),
    /// Classmark 3 information of this many octets, not 1 to 32.
    Classmark3Length(usize),
    /// The cell identifiers.
    Cells(CellIdentifierError),
    /// The speech codecs.
    Codecs(SpeechCodecError),
    /// The channel type.
    ChannelType(ChannelTypeError),
    /// The encryption information.
    Encryption(EncryptionInformationError),
}

impl fmt::Display for MessageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong(len) => write!(f, "message of {len} octets, over 255"),
            Self::NoElement => f.write_str("message needs at least one of its elements"),
            Self::MissingKc128 => f.write_str("A5/4 is permitted without a Kc128"),
            Self::Classmark2Length(len) => write!(f, "classmark 2 of {len} octets, not 2 or 3"),
            Self::Classmark3Length(len) => write!(f, "classmark 3 of {len} octets, not 1 to 32"),
            Self::Cells(error) => error.fmt(f),
            Self::Codecs(error) => error.fmt(f),
            Self::ChannelType(error) => error.fmt(f),
            Self::Encryption(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for MessageError {}

impl From<CellIdentifierError> for MessageError {
    fn from(error: CellIdentifierError) -> Self {
        Self::Cells(error)
    }
}

impl From<SpeechCodecError> for MessageError {
    fn from(error: SpeechCodecError) -> Self {
        Self::Codecs(error)
    }
}

impl From<ChannelTypeError> for MessageError {
    fn from(error: ChannelTypeError) -> Self {
        Self::ChannelType(error)
    }
}

impl From<EncryptionInformationError> for MessageError {
    fn from(error: EncryptionInformationError) -> Self {
        Self::Encryption(error)
    }
}

/// A BSSMAP message without its header.
pub(super) struct Elements(Vec<u8>);

impl Elements {
    pub(super) fn new(message: MessageType) -> Self {
        Self(vec![message.code()])
    }

    /// An element that is only its identifier, if `present`.
    pub(super) fn flag(mut self, id: ElementId, present: bool) -> Self {
        if present {
            self.0.push(id.code());
        }
        self
    }

    /// An element of fixed length, if there's a value.
    pub(super) fn fixed<const N: usize>(mut self, id: ElementId, value: Option<[u8; N]>) -> Self {
        if let Some(value) = value {
            self.0.push(id.code());
            self.0.extend(value);
        }
        self
    }

    /// An element with a length octet, if there's a value. One too long for that octet makes
    /// the message too long for its own, so [`finish`](Self::finish) refuses it.
    pub(super) fn variable<V: AsRef<[u8]>>(mut self, id: ElementId, value: Option<V>) -> Self {
        if let Some(value) = value {
            let value = value.as_ref();
            self.0.extend([id.code(), value.len() as u8]);
            self.0.extend(value);
        }
        self
    }

    /// Elements that are encoded already.
    pub(super) fn encoded(mut self, elements: &[u8]) -> Self {
        self.0.extend(elements);
        self
    }

    pub(super) fn cause(self, cause: Cause) -> Self {
        self.variable(ElementId::Cause, Some(cause.encode()))
    }

    pub(super) fn address(self, address: Option<&AoipTransportAddress>) -> Self {
        let value = address.map(AoipTransportAddress::encode);
        self.variable(ElementId::AoipTransportLayerAddress, value)
    }

    pub(super) fn codecs(self, codecs: Option<&SpeechCodecList>) -> Result<Self, MessageError> {
        let value = codecs.map(SpeechCodecList::encode).transpose()?;
        Ok(self.variable(ElementId::SpeechCodecList, value))
    }

    pub(super) fn kc128(self, key: Option<&Kc128>) -> Self {
        self.fixed(ElementId::Kc128, key.map(|key| *key.as_bytes()))
    }

    /// The message with its BSSAP header.
    pub(super) fn finish(self) -> Result<Vec<u8>, MessageError> {
        with_header(&[BssapType::Management.code()], &self.0)
    }
}

/// Puts the start of a BSSAP header and the length octet before `message`.
pub(super) fn with_header(header: &[u8], message: &[u8]) -> Result<Vec<u8>, MessageError> {
    let len = u8::try_from(message.len()).map_err(|_| MessageError::TooLong(message.len()))?;
    Ok([header, &[len], message].concat())
}

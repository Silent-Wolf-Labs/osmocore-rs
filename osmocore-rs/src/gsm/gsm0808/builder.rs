// SPDX-License-Identifier: GPL-3.0-or-later

//! Writing a message's elements and the BSSAP header, and why that can fail.

use std::fmt;

use super::{
    AoipTransportAddress, BssapType, Cause, CellIdentifierError, ChannelTypeError, ChosenChannel,
    ChosenEncryptionAlgorithm, ElementId, EncryptionInformation, EncryptionInformationError,
    GroupCallError, LclsBssStatus, LocationError, MessageType, PermittedSpeech, SpeechCodec,
    SpeechCodecError, SpeechCodecList,
};
use crate::gsm::auth::Kc128;

/// Why a message couldn't be encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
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
    /// An element of a group call.
    GroupCall(GroupCallError),
    /// An element of location services.
    Location(LocationError),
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
            Self::GroupCall(error) => error.fmt(f),
            Self::Location(error) => error.fmt(f),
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

impl From<GroupCallError> for MessageError {
    fn from(error: GroupCallError) -> Self {
        Self::GroupCall(error)
    }
}

impl From<LocationError> for MessageError {
    fn from(error: LocationError) -> Self {
        Self::Location(error)
    }
}

/// Defines messages that have only a cause.
macro_rules! cause_messages {
    ($($(#[$meta:meta])* $name:ident,)*) => {$(
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name {
            /// Why.
            pub cause: Cause,
        }

        impl $name {
            /// The message with its BSSAP header.
            pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
                Elements::new(MessageType::$name).cause(self.cause).finish()
            }
        }
    )*};
}

pub(super) use cause_messages;

/// Defines messages without elements.
macro_rules! plain_messages {
    ($($(#[$meta:meta])* $name:ident,)*) => {$(
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $name;

        impl $name {
            /// The message with its BSSAP header.
            pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
                Elements::new(MessageType::$name).finish()
            }
        }
    )*};
}

pub(super) use plain_messages;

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

    pub(super) fn rr_cause(self, cause: Option<u8>) -> Self {
        self.fixed(ElementId::RrCause, cause.map(|cause| [cause]))
    }

    pub(super) fn channel(self, channel: Option<ChosenChannel>) -> Self {
        self.fixed(ElementId::ChosenChannel, channel.map(|channel| [channel.0]))
    }

    pub(super) fn algorithm(self, algorithm: Option<ChosenEncryptionAlgorithm>) -> Self {
        self.fixed(
            ElementId::ChosenEncryptionAlgorithm,
            algorithm.map(|algorithm| [algorithm.code()]),
        )
    }

    pub(super) fn speech_version(self, version: Option<PermittedSpeech>) -> Self {
        self.fixed(
            ElementId::SpeechVersion,
            version.map(|version| [version.code()]),
        )
    }

    pub(super) fn lcls_status(self, status: Option<LclsBssStatus>) -> Self {
        self.fixed(
            ElementId::LclsBssStatus,
            status.map(|status| [status.code()]),
        )
    }

    /// The Encryption Information. A5/4 needs a Kc128, whose element is further on in the
    /// messages that have both.
    pub(super) fn encryption(
        self,
        encryption: &EncryptionInformation,
        kc128: Option<&Kc128>,
    ) -> Result<Self, MessageError> {
        let a5_4 = ChosenEncryptionAlgorithm::A5_4;
        if encryption.permitted.contains(a5_4) && kc128.is_none() {
            return Err(MessageError::MissingKc128);
        }
        Ok(self.variable(ElementId::EncryptionInformation, Some(encryption.encode()?)))
    }

    pub(super) fn classmark2(self, value: &[u8]) -> Result<Self, MessageError> {
        match value.len() {
            2..=3 => Ok(self.variable(ElementId::ClassmarkInformationType2, Some(value))),
            len => Err(MessageError::Classmark2Length(len)),
        }
    }

    pub(super) fn classmark3(self, value: Option<&[u8]>) -> Result<Self, MessageError> {
        match value.map_or(1, <[u8]>::len) {
            1..=32 => Ok(self.variable(ElementId::ClassmarkInformationType3, value)),
            len => Err(MessageError::Classmark3Length(len)),
        }
    }

    pub(super) fn address(self, address: Option<&AoipTransportAddress>) -> Self {
        let value = address.map(AoipTransportAddress::encode);
        self.variable(ElementId::AoipTransportLayerAddress, value)
    }

    pub(super) fn codecs(self, codecs: Option<&SpeechCodecList>) -> Result<Self, MessageError> {
        let value = codecs.map(SpeechCodecList::encode).transpose()?;
        Ok(self.variable(ElementId::SpeechCodecList, value))
    }

    pub(super) fn codec(self, codec: Option<&SpeechCodec>) -> Self {
        self.variable(ElementId::SpeechCodec, codec.map(SpeechCodec::encode))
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

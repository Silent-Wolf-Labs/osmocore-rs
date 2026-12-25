// SPDX-License-Identifier: GPL-3.0-or-later

//! BSSMAP, the protocol between a BSC and an MSC on the A interface (GSM 08.08, now 3GPP
//! TS 48.008).
//!
//! This module has the protocol's message types, its information elements with their
//! formats, the Cause, Diagnostics and Cell Identifier elements, cell identifier lists, the
//! elements that describe a channel (speech codecs, the Channel Type, encryption, AoIP
//! addresses and LCLS), those of voice group and broadcast calls and of location services, and
//! the names libosmocore gives codes. It builds the messages about a connection, for handovers,
//! for group calls and for location services, and DTAP: each is a struct, such as [`AssignmentRequest`], whose `encode` gives the octets
//! with their BSSAP header. The optional elements are those libosmocore can send, and those
//! TS 48.008 wants with them.
//!
//! A message parses with [`BSSMAP_ELEMENTS`] and the [`tlv`](crate::gsm::tlv) functions:
//!
//! ```
//! use osmocore_rs::gsm::gsm0808::{
//!     BSSMAP_ELEMENTS, Cause, CauseCode, Diagnostics, ElementId, MessageType,
//! };
//! use osmocore_rs::gsm::tlv::parse;
//!
//! // A CONFUSION message, without its BSSAP header.
//! let message = [0x26, 0x04, 0x01, 0x52, 0x1f, 0x05, 0x01, 0x00, 0x00, 0x01, 0x25];
//! assert_eq!(MessageType::from_code(message[0]), Some(MessageType::Confusion));
//!
//! let (elements, _) = parse(&BSSMAP_ELEMENTS, &message[1..], [None, None]).unwrap();
//! let cause = Cause::decode(elements.get(ElementId::Cause.code()).unwrap()).unwrap();
//! assert_eq!(cause.code(), Some(CauseCode::InformationElementOrFieldMissing));
//!
//! let diagnostic = elements.get(ElementId::Diagnostic.code()).unwrap();
//! let diagnostics = Diagnostics::decode(diagnostic).unwrap();
//! assert_eq!(diagnostics.message, [0x00, 0x01, 0x25]);
//! ```

/// Defines an enum of one-octet codes with their names.
macro_rules! codes {
    ($(#[$meta:meta])* pub enum $name:ident {
        $($code:literal $variant:ident = $text:literal,)*
    }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u8)]
        pub enum $name {
            $(#[doc = concat!("`", stringify!($code), "`, ", $text, ".")] $variant = $code,)*
        }

        impl $name {
            /// Every value, in the order of their codes.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];

            /// The value with this code, or `None` if the code isn't assigned.
            pub const fn from_code(code: u8) -> Option<Self> {
                match code {
                    $($code => Some(Self::$variant),)*
                    _ => None,
                }
            }

            /// The code on the wire.
            pub const fn code(self) -> u8 {
                self as u8
            }

            /// The name. It's the one libosmocore has, if it names these codes.
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)*
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.pad(self.name())
            }
        }
    };
}

pub(super) use codes;

/// Defines an enum of element identifiers with their formats and the clauses that give them.
macro_rules! definitions {
    ($(#[$meta:meta])* pub enum $name:ident {
        $($code:literal $variant:ident $kind:ident $(($len:literal))? $clause:literal,)*
    }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u8)]
        pub enum $name {
            $(#[doc = concat!("`", stringify!($code), "` (", $clause, ").")] $variant = $code,)*
        }

        impl $name {
            /// Every identifier, in the order of their codes.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];

            /// The identifier with this code, or `None` if the code isn't assigned.
            pub const fn from_code(code: u8) -> Option<Self> {
                match code {
                    $($code => Some(Self::$variant),)*
                    _ => None,
                }
            }

            /// The code on the wire, the element's tag.
            pub const fn code(self) -> u8 {
                self as u8
            }

            /// The element's format.
            pub const fn def(self) -> TlvDef {
                match self {
                    $(Self::$variant => definitions!(@def $kind $($len)?),)*
                }
            }
        }
    };
    (@def t) => { TlvDef::new(TlvType::T) };
    (@def tv) => { TlvDef::new(TlvType::Tv) };
    (@def tlv) => { TlvDef::new(TlvType::Tlv) };
    (@def fixed $len:literal) => { TlvDef::fixed($len) };
}

/// An element's value has a number of octets, given here, that the element can't have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ElementLengthError(pub usize);

impl std::fmt::Display for ElementLengthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the element can't have {} octets", self.0)
    }
}

impl std::error::Error for ElementLengthError {}

mod address;
mod amr;
mod assignment;
mod builder;
mod cause;
mod cell_id;
mod cell_id_segment;
mod channel;
mod channel_type;
mod connection;
mod diagnostics;
mod dtap;
mod elements;
mod encryption;
mod group_call;
mod group_call_messages;
mod handover;
mod lcls;
mod location;
mod message;
mod speech_codec;
mod values;

pub use address::{AoipTransportAddress, CallIdentifier};
pub use amr::{AmrCodec, AmrConfigurations, AmrMode, AmrModes};
pub use assignment::{
    AssignmentComplete, AssignmentFailure, AssignmentRequest, CircuitIdentityCode,
};
pub use builder::MessageError;
pub use cause::{Cause, CauseClass, CauseCode, CauseError};
pub use cell_id::{CellIdentifier, CellIdentifierError, CellIdentifierKind, CellIdentifierList};
pub use cell_id_segment::{CellIdentifierListSegment, SegmentCells};
pub use channel::{
    AllocatedChannel, ChosenChannel, ChosenChannelMode, CurrentChannelMode, CurrentChannelType1,
    CurrentChannelType2,
};
pub use channel_type::{
    AllowedRates, AsymmetryPreference, ChannelType, ChannelTypeError, DataChannelRate, DataService,
    MultislotNonTransparentRate, MultislotTransparentRate, NonTransparentRate,
    SignallingChannelRate, SpeechChannelRate, TransparentRate,
};
pub use connection::{
    ChannelNeeded, CipherModeCommand, CipherModeComplete, CipherModeReject, ClassmarkRequest,
    ClassmarkUpdate, ClearCommand, ClearComplete, ClearRequest, CommonId,
    CompleteLayer3Information, LclsConnectControl, LclsConnectControlAck, LclsNotification, Paging,
    Reset, ResetAcknowledge, SapiNReject,
};
pub use diagnostics::{Diagnostics, ErrorBit, ErrorOctet};
pub use dtap::{Dlci, Dtap};
pub use elements::{BSSMAP_ELEMENTS, ElementId, FIELD_ELEMENTS, FieldElementId};
pub use encryption::{EncryptionInformation, EncryptionInformationError, PermittedAlgorithms};
pub use group_call::{
    AssignmentRequirement, CallPriority, DataIdentity, GroupCallCellStatus, GroupCallError,
    GroupCallReference, GroupCallService, RequestPriority, TalkerIdentity, TalkerPriority,
    VgcsFeatureFlags, VstkRand,
};
pub use group_call_messages::{
    CircuitPool, NotificationData, RejectedTalker, UplinkApplicationData, UplinkRejectCommand,
    UplinkReleaseCommand, UplinkReleaseIndication, UplinkRequest, UplinkRequestAcknowledge,
    UplinkRequestConfirmation, UplinkSeizedCommand, VgcsAdditionalInformation, VgcsSms,
    VgcsVbsAreaCellInfo, VgcsVbsAssignmentFailure, VgcsVbsAssignmentRequest,
    VgcsVbsAssignmentResult, VgcsVbsAssignmentStatus, VgcsVbsQueuingIndication, VgcsVbsSetup,
    VgcsVbsSetupAck, VgcsVbsSetupRefuse,
};
pub use handover::{
    ExtraInformation, HandoverClassmark, HandoverCommand, HandoverComplete, HandoverDetect,
    HandoverFailure, HandoverPerformed, HandoverRequest, HandoverRequestAcknowledge,
    HandoverRequired, HandoverRequiredReject, HandoverSucceeded, OldBssToNewBssInformation,
};
pub use lcls::Lcls;
pub use location::{
    AltitudeRequest, LcsCause, LcsCauseCode, LcsClientCode, LcsClientType, LocationError,
    LocationType, PerformLocationAbort, PerformLocationRequest, PerformLocationResponse,
    PositioningMethod, QualityOfService, ResponseTime,
};
pub use message::{BssapType, DlciSapi, MessageType};
pub use speech_codec::{AmrWbCodec, Codec, SpeechCodec, SpeechCodecError, SpeechCodecList};
pub use values::{
    ChosenEncryptionAlgorithm, LclsBssStatus, LclsConfiguration, LclsConnectionStatusControl,
    PermittedSpeech, SpeechCodecType,
};

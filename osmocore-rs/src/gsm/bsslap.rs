// SPDX-License-Identifier: GPL-3.0-or-later

//! BSSLAP, the protocol in which a BSC tells a Serving Mobile Location Centre (SMLC) what it
//! knows about where a mobile station is, such as its timing advance (3GPP TS 48.071).
//! BSSMAP-LE (3GPP TS 49.031) carries its messages between the two, on the Lb interface.
//!
//! [`Message`] has the messages that libosmocore has, with their mandatory elements. Decoding
//! checks the format of optional elements and leaves them out. They, and the messages for the
//! MS and U-TDOA positioning methods, parse with [`BSSLAP_ELEMENTS`] and the
//! [`tlv`](crate::gsm::tlv) functions.
//!
//! ```
//! use osmocore_rs::gsm::bsslap::{BSSLAP_ELEMENTS, CauseCode, ElementId, Message, TaResponse};
//! use osmocore_rs::gsm::tlv::parse;
//!
//! let response = Message::TaResponse(TaResponse { cell_identity: 0x1234, timing_advance: 42 });
//! assert_eq!(response.encode(), [0x02, 0x09, 0x12, 0x34, 0x01, 0x2a]);
//!
//! // An Abort, and a TA Layer3 with a Measurement Report.
//! let abort = Message::Abort(CauseCode::InterBssHandover.into());
//! assert_eq!(Message::decode(&[0x0c, 0x18, 0x06])?, abort);
//!
//! let with_report = [0x0d, 0x01, 0x2a, 0x14, 0x02, 0x55, 0xaa];
//! assert_eq!(Message::decode(&with_report)?, Message::TaLayer3 { timing_advance: 42 });
//! let (elements, _) = parse(&BSSLAP_ELEMENTS, &with_report[1..], [None, None])?;
//! assert_eq!(elements.get(ElementId::MeasurementReport.code()), Some(&[0x55, 0xaa][..]));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use std::fmt;

use super::gsm48::{CHANNEL_DESCRIPTION_BYTES, ChannelDescription};
use super::gsm0808::{LcsCauseCode, codes};
use super::tlv::{TlvDef, TlvDefinition, TlvError, TlvParsed, TlvType, parse};

codes! {
    /// A BSSLAP message type (3GPP TS 48.071 5.1).
    pub enum MessageType {
        0x01 TaRequest = "TA Request",
        0x02 TaResponse = "TA Response",
        0x0a Reject = "Reject",
        0x0b Reset = "Reset",
        0x0c Abort = "Abort",
        0x0d TaLayer3 = "TA Layer3",
        0x0f MsPositionCommand = "MS Position Command",
        0x10 MsPositionResponse = "MS Position Response",
        0x11 UTdoaRequest = "U-TDOA Request",
        0x12 UTdoaResponse = "U-TDOA Response",
    }
}

codes! {
    /// A cause the specification assigns (3GPP TS 48.071 5.14).
    pub enum CauseCode {
        0x00 Congestion = "Congestion",
        0x01 ChannelModeNotSupported = "Channel Mode not supported",
        0x02 PositioningProcedureNotSupported = "Positioning procedure not supported",
        0x03 OtherRadioEventFailure = "Failure for other radio related events",
        0x04 IntraBssHandover = "Intra-BSS handover",
        0x05 SupervisionTimerExpired = "Supervision Timer Expired",
        0x06 InterBssHandover = "Inter-BSS handover",
        0x07 LossOfSignallingConnection = "Loss of signalling connection to MS",
        0x08 IncorrectServingCellIdentity = "Incorrect serving cell identity",
        0x09 BssapLeSegmentationError = "BSSAP-LE Segmentation error",
        0x0a ConcurrentPositioningNotEnabled = "Concurrent Positioning Procedure not enabled",
    }
}

codes! {
    /// A BSSLAP information element identifier (3GPP TS 48.071 table 5.1).
    pub enum ElementId {
        0x01 TimingAdvance = "Timing Advance",
        0x09 CellIdentity = "Cell Identity",
        0x10 ChannelDescription = "Channel Description",
        0x14 MeasurementReport = "Measurement Report",
        0x18 Cause = "Cause",
        0x19 RrlpFlag = "RRLP Flag",
        0x1b Rrlp = "RRLP",
        0x1c CellIdentityList = "Cell Identity List",
        0x1d EnhancedMeasurementReport = "Enhanced Measurement Report",
        0x1e LocationAreaCode = "Location Area Code",
        0x21 FrequencyList = "Frequency List",
        0x22 MsPower = "MS Power",
        0x23 DeltaTimer = "Delta Timer",
        0x24 ServingCellIdentifier = "Serving Cell Identifier",
        0x25 EncryptionKey = "Encryption Key",
        0x26 CipherModeSetting = "Cipher Mode Setting",
        0x27 ChannelMode = "Channel Mode",
        0x28 MultiRateConfiguration = "MultiRate Configuration",
        0x29 PollingRepetition = "Polling Repetition",
        0x2a PacketChannelDescription = "Packet Channel Description",
        0x2b Tlli = "TLLI",
        0x2c Tfi = "TFI",
        0x2d TbfStartingTime = "TBF Starting Time",
        0x2e PowerUpStartingTime = "Powerup Starting Time",
        0x2f LongEncryptionKey = "Long Encryption Key",
        0x30 ConcurrentPositioningFlag = "Concurrent Positioning Flag",
    }
}

impl ElementId {
    /// The element's format, from its figure in 3GPP TS 48.071 clause 5.
    pub const fn def(self) -> TlvDef {
        match self {
            Self::TimingAdvance
            | Self::Cause
            | Self::RrlpFlag
            | Self::MsPower
            | Self::DeltaTimer
            | Self::CipherModeSetting
            | Self::ChannelMode
            | Self::PollingRepetition
            | Self::Tfi
            | Self::ConcurrentPositioningFlag => TlvDef::new(TlvType::Tv),
            Self::CellIdentity
            | Self::LocationAreaCode
            | Self::TbfStartingTime
            | Self::PowerUpStartingTime => TlvDef::fixed(2),
            Self::ChannelDescription => TlvDef::fixed(3),
            Self::PacketChannelDescription | Self::Tlli => TlvDef::fixed(4),
            Self::EncryptionKey => TlvDef::fixed(8),
            Self::LongEncryptionKey => TlvDef::fixed(16),
            Self::MeasurementReport
            | Self::CellIdentityList
            | Self::EnhancedMeasurementReport
            | Self::FrequencyList
            | Self::ServingCellIdentifier
            | Self::MultiRateConfiguration => TlvDef::new(TlvType::Tlv),
            Self::Rrlp => TlvDef::new(TlvType::Tl16v),
        }
    }
}

/// The formats of BSSLAP elements, for the functions in [`tlv`](crate::gsm::tlv). The message
/// type comes before the elements.
pub static BSSLAP_ELEMENTS: TlvDefinition = {
    let mut definition = TlvDefinition::new();
    let mut i = 0;
    while i < ElementId::ALL.len() {
        definition.set(ElementId::ALL[i].code(), ElementId::ALL[i].def());
        i += 1;
    }
    definition
};

/// The value of a Cause element: a [`CauseCode`], or in a received message perhaps one that
/// the specification doesn't assign.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cause(u8);

impl Cause {
    /// The cause, or `None` if the specification doesn't assign it.
    pub const fn code(self) -> Option<CauseCode> {
        CauseCode::from_code(self.0)
    }

    /// The octet on the wire.
    pub const fn octet(self) -> u8 {
        self.0
    }
}

impl From<CauseCode> for Cause {
    fn from(code: CauseCode) -> Self {
        Self(code.code())
    }
}

impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.code() {
            Some(code) => code.fmt(f),
            None => write!(f, "unknown cause {:#04x}", self.0),
        }
    }
}

/// Why a message couldn't be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BsslapError {
    /// There is no message type.
    Empty,
    /// [`Message`] doesn't have this message type.
    UnsupportedMessage(u8),
    /// The elements of this message can't be told apart.
    Elements(MessageType, TlvError),
    /// This message lacks a mandatory element.
    Missing(MessageType, ElementId),
}

impl BsslapError {
    /// The cause to answer a location request with that failed because of this error.
    pub const fn lcs_cause(self) -> LcsCauseCode {
        match self {
            Self::Missing(..) => LcsCauseCode::DataMissing,
            _ => LcsCauseCode::Unspecified,
        }
    }
}

impl fmt::Display for BsslapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("BSSLAP message is empty"),
            Self::UnsupportedMessage(code) => {
                write!(f, "unsupported BSSLAP message type {code:#04x}")
            }
            Self::Elements(message, error) => write!(f, "BSSLAP {message}: {error}"),
            Self::Missing(message, element) => write!(f, "BSSLAP {message} without {element}"),
        }
    }
}

impl std::error::Error for BsslapError {}

/// What a [TA Response](Message::TaResponse) says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TaResponse {
    /// The serving cell.
    pub cell_identity: u16,
    /// The timing advance in bit periods. Above 63 it's the access delay the BTS measured, in
    /// a cell with extended range.
    pub timing_advance: u8,
}

/// What a [Reset](Message::Reset) says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Reset {
    /// The serving cell.
    pub cell_identity: u16,
    /// The timing advance, as in a [`TaResponse`].
    pub timing_advance: u8,
    /// The channel the mobile station is on.
    pub channel: ChannelDescription,
    /// Why the earlier answers no longer hold.
    pub cause: Cause,
}

/// A BSSLAP message (3GPP TS 48.071 4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Message {
    /// The SMLC asks for the timing advance.
    TaRequest,
    /// The BSC's answer to a [`TaRequest`](Self::TaRequest).
    TaResponse(TaResponse),
    /// The BSC can't do what the SMLC asked for.
    Reject(Cause),
    /// What the BSC answered no longer holds, for example after a handover.
    Reset(Reset),
    /// The SMLC has to give up on the positioning procedure.
    Abort(Cause),
    /// The timing advance, along with a request for a location.
    TaLayer3 {
        /// The timing advance, as in a [`TaResponse`].
        timing_advance: u8,
    },
}

impl Message {
    /// The message's type.
    pub const fn message_type(&self) -> MessageType {
        match self {
            Self::TaRequest => MessageType::TaRequest,
            Self::TaResponse(_) => MessageType::TaResponse,
            Self::Reject(_) => MessageType::Reject,
            Self::Reset(_) => MessageType::Reset,
            Self::Abort(_) => MessageType::Abort,
            Self::TaLayer3 { .. } => MessageType::TaLayer3,
        }
    }

    /// The octets of the message, for the APDU element of a BSSMAP-LE message.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![self.message_type().code()];
        let mut put = |element: ElementId, value: &[u8]| {
            out.push(element.code());
            out.extend(value);
        };
        match self {
            Self::TaRequest => {}
            Self::TaResponse(response) => {
                put(
                    ElementId::CellIdentity,
                    &response.cell_identity.to_be_bytes(),
                );
                put(ElementId::TimingAdvance, &[response.timing_advance]);
            }
            Self::Reject(cause) | Self::Abort(cause) => put(ElementId::Cause, &[cause.0]),
            Self::Reset(reset) => {
                put(ElementId::CellIdentity, &reset.cell_identity.to_be_bytes());
                put(ElementId::TimingAdvance, &[reset.timing_advance]);
                put(ElementId::ChannelDescription, &reset.channel.to_bytes());
                put(ElementId::Cause, &[reset.cause.0]);
            }
            Self::TaLayer3 { timing_advance } => put(ElementId::TimingAdvance, &[*timing_advance]),
        }
        out
    }

    /// Reads a message. The elements can have any order, and the first of a kind counts.
    /// Octets after a TA Request, which has no elements, are ignored.
    ///
    /// An element that the specification doesn't have is an error, since nothing says where
    /// it ends.
    pub fn decode(octets: &[u8]) -> Result<Self, BsslapError> {
        let (&code, rest) = octets.split_first().ok_or(BsslapError::Empty)?;
        let message = MessageType::from_code(code).ok_or(BsslapError::UnsupportedMessage(code))?;
        let elements = || {
            parse(&BSSLAP_ELEMENTS, rest, [None, None])
                .map(|(parsed, _)| Elements { message, parsed })
                .map_err(|error| BsslapError::Elements(message, error))
        };
        Ok(match message {
            MessageType::TaRequest => Self::TaRequest,
            MessageType::TaResponse => {
                let elements = elements()?;
                Self::TaResponse(TaResponse {
                    cell_identity: elements.cell_identity()?,
                    timing_advance: elements.timing_advance()?,
                })
            }
            MessageType::Reject => Self::Reject(elements()?.cause()?),
            MessageType::Reset => {
                let elements = elements()?;
                Self::Reset(Reset {
                    cell_identity: elements.cell_identity()?,
                    timing_advance: elements.timing_advance()?,
                    channel: elements.channel()?,
                    cause: elements.cause()?,
                })
            }
            MessageType::Abort => Self::Abort(elements()?.cause()?),
            MessageType::TaLayer3 => Self::TaLayer3 {
                timing_advance: elements()?.timing_advance()?,
            },
            MessageType::MsPositionCommand
            | MessageType::MsPositionResponse
            | MessageType::UTdoaRequest
            | MessageType::UTdoaResponse => return Err(BsslapError::UnsupportedMessage(code)),
        })
    }
}

/// The elements of a message that is being decoded.
struct Elements<'a> {
    message: MessageType,
    parsed: TlvParsed<'a>,
}

impl Elements<'_> {
    /// The value of a mandatory element, whose format has `N` octets.
    fn get<const N: usize>(&self, element: ElementId) -> Result<[u8; N], BsslapError> {
        self.parsed
            .get(element.code())
            .and_then(|value| value.try_into().ok())
            .ok_or(BsslapError::Missing(self.message, element))
    }

    fn cell_identity(&self) -> Result<u16, BsslapError> {
        self.get(ElementId::CellIdentity).map(u16::from_be_bytes)
    }

    fn timing_advance(&self) -> Result<u8, BsslapError> {
        self.get(ElementId::TimingAdvance).map(|[octet]| octet)
    }

    fn channel(&self) -> Result<ChannelDescription, BsslapError> {
        self.get::<CHANNEL_DESCRIPTION_BYTES>(ElementId::ChannelDescription)
            .map(|octets| ChannelDescription::from_bytes(&octets))
    }

    fn cause(&self) -> Result<Cause, BsslapError> {
        self.get(ElementId::Cause).map(|[octet]| Cause(octet))
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later

//! BSSMAP-LE, the protocol in which a BSC asks a Serving Mobile Location Centre (SMLC) where a
//! mobile station is, on the Lb interface (3GPP TS 49.031).
//!
//! [`Message`] has the messages that libosmocore has, with the elements it has, and encodes and
//! decodes them with their BSSAP-LE header. Decoding checks the format of other elements and
//! leaves them out. They, and the elements of other messages, parse with
//! [`BSSMAP_LE_ELEMENTS`] and the [`tlv`](crate::gsm::tlv) functions.
//!
//! ```
//! use osmocore_rs::gsm::bsslap;
//! use osmocore_rs::gsm::bssmap_le::{Message, PerformLocationRequest};
//! use osmocore_rs::gsm::gsm0808::{CellIdentifier, LcsClientCode, LocationType};
//! use osmocore_rs::gsm::gsm23003::LacCi;
//!
//! let cell = CellIdentifier::LacCi(LacCi { lac: 23, ci: 42 });
//! let mut request = PerformLocationRequest::new(LocationType::CurrentLocation, cell);
//! request.client_type = Some(LcsClientCode::EmergencyServices.into());
//! request.apdu = Some(bsslap::Message::TaLayer3 { timing_advance: 1 });
//! let message = Message::PerformLocationRequest(request);
//! assert_eq!(
//!     message.to_string(),
//!     "BSSMAP-LE PERFORM LOCATION REQUEST with BSSLAP TA Layer3"
//! );
//!
//! let octets = message.encode()?;
//! assert_eq!(octets[..6], [0x00, 0x15, 0x2b, 0x44, 0x01, 0x00]);
//! assert_eq!(Message::decode(&octets)?, message);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use std::fmt;

use super::bsslap::{self, BsslapError};
use super::gad::{Area, AreaError};
use super::gsm48::{Imei, Imsi, MobileIdentity, MobileIdentityError};
use super::gsm0808::{
    self, CauseError, CellIdentifier, CellIdentifierError, CellIdentifierKind, LcsCause,
    LcsCauseCode, LcsClientType, LocationError, LocationType, QualityOfService, codes,
};
use super::tlv::{TlvDef, TlvDefinition, TlvError, TlvParsed, TlvType, parse};

/// The discriminator of a BSSMAP-LE message in its BSSAP-LE header (3GPP TS 49.031 8.3.6).
pub const DISCRIMINATOR: u8 = 0;

codes! {
    /// A BSSMAP-LE message type (3GPP TS 49.031 table 10.1), with the name it has there.
    pub enum MessageType {
        0x20 AssistanceInformationRequest = "ASSISTANCE INFORMATION REQUEST",
        0x21 AssistanceInformationResponse = "ASSISTANCE INFORMATION RESPONSE",
        0x2a ConnectionOrientedInformation = "CONNECTION ORIENTED INFORMATION",
        0x2b PerformLocationRequest = "PERFORM LOCATION REQUEST",
        0x2d PerformLocationResponse = "PERFORM LOCATION RESPONSE",
        0x2e PerformLocationAbort = "PERFORM LOCATION ABORT",
        0x2f PerformLocationInformation = "PERFORM LOCATION INFORMATION",
        0x30 Reset = "RESET",
        0x31 ResetAcknowledge = "RESET ACKNOWLEDGE",
        0x3a ConnectionlessInformation = "CONNECTIONLESS INFORMATION",
    }
}

codes! {
    /// A BSSMAP-LE information element identifier (3GPP TS 49.031 table 10.2).
    pub enum ElementId {
        0x00 Imsi = "IMSI",
        0x04 Cause = "Cause",
        0x05 CellIdentifier = "Cell Identifier",
        0x13 ClassmarkInformationType3 = "Classmark Information Type 3",
        0x21 ChosenChannel = "Chosen Channel",
        0x3e LcsQos = "LCS QoS",
        0x41 RequestedGanssAssistanceData = "Requested GANSS Assistance Data",
        0x43 LcsPriority = "LCS Priority",
        0x44 LocationType = "Location Type",
        0x45 GeographicLocation = "Geographic Location",
        0x46 PositioningData = "Positioning Data",
        0x47 LcsCause = "LCS Cause",
        0x48 LcsClientType = "LCS Client Type",
        0x49 Apdu = "APDU",
        0x4a NetworkElementIdentity = "Network Element Identity",
        0x4b RequestedGpsAssistanceData = "Requested GPS Assistance Data",
        0x4c DecipheringKeys = "Deciphering Keys",
        0x4d ReturnErrorRequest = "Return Error Request",
        0x4e ReturnErrorCause = "Return Error Cause",
        0x4f Segmentation = "Segmentation",
        0x50 LcsCapability = "LCS Capability",
        0x51 PacketMeasurementReport = "Packet Measurement Report",
        0x52 CellIdentityList = "Cell Identity List",
        0x55 VelocityData = "Velocity Data",
        0x80 Imei = "IMEI",
        0x82 GanssLocationType = "GANSS Location Type",
        0x83 GanssPositioningData = "GANSS Positioning Data",
        0x84 BssMultilaterationCapability = "BSS Multilateration Capability",
        0x85 CellInformationList = "Cell Information List",
        0x86 BtsReceptionAccuracyLevel = "BTS Reception Accuracy Level",
        0x87 MultilaterationPositioningMethod = "Multilateration Positioning Method",
        0x88 MultilaterationTimingAdvance = "Multilateration Timing Advance",
        0x89 MsSyncAccuracy = "MS Sync Accuracy",
        0x8a ShortIdSet = "Short ID Set",
        0x8b RandomIdSet = "Random ID Set",
        0x8c ShortBssId = "Short BSS ID",
        0x8d RandomId = "Random ID",
        0x8e ShortId = "Short ID",
        0x8f CoverageClass = "Coverage Class",
        0x90 MtaAccessSecurityRequired = "MTA Access Security Required",
    }
}

impl ElementId {
    /// The element's format, from its figure in 3GPP TS 49.031 clause 10. Some tables of
    /// clause 9 give a length octet to multilateration elements that have no room for one.
    pub const fn def(self) -> TlvDef {
        match self {
            Self::BssMultilaterationCapability
            | Self::BtsReceptionAccuracyLevel
            | Self::MultilaterationPositioningMethod
            | Self::MsSyncAccuracy
            | Self::ShortBssId
            | Self::ShortId
            | Self::CoverageClass => TlvDef::new(TlvType::Tv),
            Self::MultilaterationTimingAdvance | Self::RandomId => TlvDef::fixed(2),
            Self::RandomIdSet => TlvDef::fixed(18),
            Self::Apdu => TlvDef::new(TlvType::Tl16v),
            _ => TlvDef::new(TlvType::Tlv),
        }
    }
}

/// The formats of BSSMAP-LE elements, for the functions in [`tlv`](crate::gsm::tlv). The BSSAP-LE
/// header and the message type come before the elements.
pub static BSSMAP_LE_ELEMENTS: TlvDefinition = {
    let mut definition = TlvDefinition::new();
    let mut i = 0;
    while i < ElementId::ALL.len() {
        definition.set(ElementId::ALL[i].code(), ElementId::ALL[i].def());
        i += 1;
    }
    definition
};

codes! {
    /// The protocol of the message in an APDU element (3GPP TS 49.031 10.3). [`Message`] has
    /// only BSSLAP.
    pub enum ApduProtocol {
        0x01 Bsslap = "BSSLAP",
        0x02 Llp = "LLP",
        0x03 Smlcpp = "SMLCPP",
    }
}

/// The value of an LCS Priority element (3GPP TS 49.031 10.15, LCS-Priority in 3GPP TS 29.002).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LcsPriority {
    /// The highest priority, 0.
    Highest,
    /// Normal priority, 1. All other values count as this one.
    Normal,
}

impl LcsPriority {
    /// The octet on the wire.
    pub const fn code(self) -> u8 {
        match self {
            Self::Highest => 0,
            Self::Normal => 1,
        }
    }

    /// The priority of this octet.
    pub const fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Highest,
            _ => Self::Normal,
        }
    }
}

/// Why the value of an element couldn't be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ElementError {
    /// The cause of a [reset](Message::Reset).
    Cause(CauseError),
    /// The cell.
    Cell(CellIdentifierError),
    /// An element of location services, or one that is empty.
    Location(LocationError),
    /// The area.
    Area(AreaError),
    /// An IMSI or IMEI.
    Identity(MobileIdentityError),
    /// The APDU isn't of BSSLAP. This is the code of its [`ApduProtocol`].
    Protocol(u8),
    /// The BSSLAP message in an APDU.
    Bsslap(BsslapError),
}

impl fmt::Display for ElementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cause(error) => error.fmt(f),
            Self::Cell(error) => error.fmt(f),
            Self::Location(error) => error.fmt(f),
            Self::Area(error) => error.fmt(f),
            Self::Identity(error) => error.fmt(f),
            Self::Protocol(code) => write!(f, "unsupported APDU protocol {code}"),
            Self::Bsslap(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ElementError {}

/// Why a message couldn't be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BssmapLeError {
    /// The message ends before its header, or before the length the header gives.
    Truncated,
    /// The header has another discriminator than [`DISCRIMINATOR`].
    Discriminator(u8),
    /// There is no message type.
    Empty,
    /// [`Message`] doesn't have this message type.
    UnsupportedMessage(u8),
    /// The elements of this message can't be told apart.
    Elements(MessageType, TlvError),
    /// This message lacks a mandatory element.
    Missing(MessageType, ElementId),
    /// An element of this message has a wrong value.
    Element(MessageType, ElementId, ElementError),
}

impl BssmapLeError {
    /// The cause to answer a location request with that failed because of this error.
    pub const fn lcs_cause(self) -> LcsCauseCode {
        match self {
            Self::Missing(..) => LcsCauseCode::DataMissing,
            _ => LcsCauseCode::Unspecified,
        }
    }
}

impl fmt::Display for BssmapLeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("BSSAP-LE message is too short"),
            Self::Discriminator(code) => {
                write!(f, "unsupported BSSAP-LE discriminator {code:#04x}")
            }
            Self::Empty => f.write_str("BSSMAP-LE message is empty"),
            Self::UnsupportedMessage(code) => {
                write!(f, "unsupported BSSMAP-LE message type {code:#04x}")
            }
            Self::Elements(message, error) => write!(f, "BSSMAP-LE {message}: {error}"),
            Self::Missing(message, element) => {
                write!(f, "BSSMAP-LE {message} without {element}")
            }
            Self::Element(message, element, error) => {
                write!(f, "BSSMAP-LE {message}: {element}: {error}")
            }
        }
    }
}

impl std::error::Error for BssmapLeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Elements(_, error) => Some(error),
            Self::Element(_, _, error) => Some(error),
            _ => None,
        }
    }
}

/// Why a [`PerformLocationRequest`] couldn't be encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RequestError {
    /// A request for the [current location](LocationType::CurrentLocation) needs a client type.
    MissingClientType,
    /// The cell isn't a CGI or a LAC-CI.
    Cell(CellIdentifierKind),
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingClientType => {
                f.write_str("request for a location without an LCS client type")
            }
            Self::Cell(kind) => {
                write!(f, "location request with a cell of kind {}", kind.code())
            }
        }
    }
}

impl std::error::Error for RequestError {}

/// What a [Perform Location Request](Message::PerformLocationRequest) says (3GPP TS 49.031 9.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PerformLocationRequest {
    /// What the request is for.
    pub location_type: LocationType,
    /// The cell of the mobile station. To encode it, it has to be a CGI or a LAC-CI.
    pub cell: CellIdentifier,
    /// Who wants to know. A request for the current location must have it, but one without it
    /// is decoded.
    pub client_type: Option<LcsClientType>,
    /// The priority of the request.
    pub priority: Option<LcsPriority>,
    /// How exact and how soon.
    pub quality_of_service: Option<QualityOfService>,
    /// A [TA Layer3](bsslap::Message::TaLayer3) message with the timing advance, if the BSC
    /// knows it.
    pub apdu: Option<bsslap::Message>,
    /// The subscriber, if known.
    pub imsi: Option<Imsi>,
    /// The mobile station, if known.
    pub imei: Option<Imei>,
}

impl PerformLocationRequest {
    /// A request without any optional element.
    pub const fn new(location_type: LocationType, cell: CellIdentifier) -> Self {
        Self {
            location_type,
            cell,
            client_type: None,
            priority: None,
            quality_of_service: None,
            apdu: None,
            imsi: None,
            imei: None,
        }
    }

    fn check(&self) -> Result<(), RequestError> {
        if self.location_type == LocationType::CurrentLocation && self.client_type.is_none() {
            return Err(RequestError::MissingClientType);
        }
        match self.cell.kind() {
            CellIdentifierKind::Cgi | CellIdentifierKind::LacCi => Ok(()),
            kind => Err(RequestError::Cell(kind)),
        }
    }
}

/// A BSSMAP-LE message (3GPP TS 49.031 clause 9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// The sender lost what it knew about all transactions, for this reason.
    Reset(gsm0808::Cause),
    /// The answer to a [`Reset`](Self::Reset).
    ResetAcknowledge,
    /// The BSC asks for a location, or for help to find it.
    PerformLocationRequest(PerformLocationRequest),
    /// The SMLC's answer: where the mobile station is, `None` if what was asked for isn't a
    /// location, or why the request failed.
    PerformLocationResponse(Result<Option<Area>, LcsCause>),
    /// The BSC no longer wants an answer.
    PerformLocationAbort(LcsCause),
    /// A BSSLAP message between the two, about a request that has no answer yet.
    ConnectionOrientedInformation(bsslap::Message),
}

impl Message {
    /// The message's type.
    pub const fn message_type(&self) -> MessageType {
        match self {
            Self::Reset(_) => MessageType::Reset,
            Self::ResetAcknowledge => MessageType::ResetAcknowledge,
            Self::PerformLocationRequest(_) => MessageType::PerformLocationRequest,
            Self::PerformLocationResponse(_) => MessageType::PerformLocationResponse,
            Self::PerformLocationAbort(_) => MessageType::PerformLocationAbort,
            Self::ConnectionOrientedInformation(_) => MessageType::ConnectionOrientedInformation,
        }
    }

    /// The BSSLAP message inside, if there is one.
    pub const fn apdu(&self) -> Option<&bsslap::Message> {
        match self {
            Self::PerformLocationRequest(request) => request.apdu.as_ref(),
            Self::ConnectionOrientedInformation(apdu) => Some(apdu),
            _ => None,
        }
    }

    /// The octets of the message with its BSSAP-LE header. Only a Perform Location Request can
    /// fail.
    pub fn encode(&self) -> Result<Vec<u8>, RequestError> {
        let mut out = Builder(vec![DISCRIMINATOR, 0, self.message_type().code()]);
        match self {
            Self::Reset(cause) => out.put(ElementId::Cause, &cause.encode()),
            Self::ResetAcknowledge => {}
            Self::PerformLocationRequest(request) => {
                request.check()?;
                out.put(ElementId::LocationType, &request.location_type.encode());
                out.put(ElementId::CellIdentifier, &request.cell.encode());
                if let Some(client) = request.client_type {
                    out.put(ElementId::LcsClientType, &[client.octet()]);
                }
                if let Some(priority) = request.priority {
                    out.put(ElementId::LcsPriority, &[priority.code()]);
                }
                if let Some(quality) = request.quality_of_service {
                    out.put(ElementId::LcsQos, &quality.encode());
                }
                if let Some(apdu) = &request.apdu {
                    out.put_apdu(apdu);
                }
                if let Some(imsi) = request.imsi {
                    out.put(ElementId::Imsi, &MobileIdentity::Imsi(imsi).encode());
                }
                if let Some(imei) = request.imei {
                    out.put(ElementId::Imei, &MobileIdentity::Imei(imei).encode());
                }
            }
            Self::PerformLocationResponse(Ok(None)) => {}
            Self::PerformLocationResponse(Ok(Some(area))) => {
                out.put(ElementId::GeographicLocation, area.as_bytes());
            }
            Self::PerformLocationResponse(Err(cause)) | Self::PerformLocationAbort(cause) => {
                out.put(ElementId::LcsCause, &cause.encode());
            }
            Self::ConnectionOrientedInformation(apdu) => out.put_apdu(apdu),
        }
        Ok(out.finish())
    }

    /// Reads a message with its BSSAP-LE header. Octets after the length that the header gives
    /// are ignored. The elements can have any order, and the first of a kind counts.
    ///
    /// If a Perform Location Response has both an area and a cause, which it must not, the
    /// request failed. An element that the specification doesn't have is an error, since
    /// nothing says where it ends.
    pub fn decode(octets: &[u8]) -> Result<Self, BssmapLeError> {
        let [discriminator, length, rest @ ..] = octets else {
            return Err(BssmapLeError::Truncated);
        };
        if *discriminator != DISCRIMINATOR {
            return Err(BssmapLeError::Discriminator(*discriminator));
        }
        let message = rest
            .get(..usize::from(*length))
            .ok_or(BssmapLeError::Truncated)?;
        let (&code, rest) = message.split_first().ok_or(BssmapLeError::Empty)?;
        let message =
            MessageType::from_code(code).ok_or(BssmapLeError::UnsupportedMessage(code))?;
        let (parsed, _) = parse(&BSSMAP_LE_ELEMENTS, rest, [None, None])
            .map_err(|error| BssmapLeError::Elements(message, error))?;
        let elements = Elements { message, parsed };
        Ok(match message {
            MessageType::Reset => Self::Reset(elements.mandatory(ElementId::Cause, |value| {
                gsm0808::Cause::decode(value).map_err(ElementError::Cause)
            })?),
            MessageType::ResetAcknowledge => Self::ResetAcknowledge,
            MessageType::PerformLocationRequest => {
                Self::PerformLocationRequest(elements.request()?)
            }
            MessageType::PerformLocationResponse => {
                let cause = elements.optional(ElementId::LcsCause, lcs_cause)?;
                Self::PerformLocationResponse(match cause {
                    Some(cause) => Err(cause),
                    None => Ok(elements.optional(ElementId::GeographicLocation, |value| {
                        Area::decode(value).map_err(ElementError::Area)
                    })?),
                })
            }
            MessageType::PerformLocationAbort => {
                Self::PerformLocationAbort(elements.mandatory(ElementId::LcsCause, lcs_cause)?)
            }
            MessageType::ConnectionOrientedInformation => {
                Self::ConnectionOrientedInformation(elements.mandatory(ElementId::Apdu, apdu)?)
            }
            MessageType::PerformLocationInformation
            | MessageType::AssistanceInformationRequest
            | MessageType::AssistanceInformationResponse
            | MessageType::ConnectionlessInformation => {
                return Err(BssmapLeError::UnsupportedMessage(code));
            }
        })
    }
}

/// The names of the message and of the BSSLAP message inside, on one line.
impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BSSMAP-LE {}", self.message_type())?;
        self.apdu().map_or(Ok(()), |apdu| {
            write!(f, " with BSSLAP {}", apdu.message_type())
        })
    }
}

/// A message being encoded, whose elements all fit in the header's length.
struct Builder(Vec<u8>);

impl Builder {
    fn put(&mut self, element: ElementId, value: &[u8]) {
        self.0.extend([element.code(), value.len() as u8]);
        self.0.extend(value);
    }

    fn put_apdu(&mut self, message: &bsslap::Message) {
        let message = message.encode();
        // The length has two octets, and counts the protocol, too.
        self.0
            .extend([ElementId::Apdu.code(), 0, 1 + message.len() as u8]);
        self.0.push(ApduProtocol::Bsslap.code());
        self.0.extend(message);
    }

    /// The message with its length in the header.
    fn finish(mut self) -> Vec<u8> {
        self.0[1] = (self.0.len() - 2) as u8;
        self.0
    }
}

/// The elements of a message that is being decoded.
struct Elements<'a> {
    message: MessageType,
    parsed: TlvParsed<'a>,
}

impl Elements<'_> {
    fn optional<T>(
        &self,
        element: ElementId,
        decode: impl FnOnce(&[u8]) -> Result<T, ElementError>,
    ) -> Result<Option<T>, BssmapLeError> {
        self.parsed
            .get(element.code())
            .map(decode)
            .transpose()
            .map_err(|error| BssmapLeError::Element(self.message, element, error))
    }

    fn mandatory<T>(
        &self,
        element: ElementId,
        decode: impl FnOnce(&[u8]) -> Result<T, ElementError>,
    ) -> Result<T, BssmapLeError> {
        self.optional(element, decode)?
            .ok_or(BssmapLeError::Missing(self.message, element))
    }

    fn request(&self) -> Result<PerformLocationRequest, BssmapLeError> {
        use ElementError::{Cell, Location};
        Ok(PerformLocationRequest {
            location_type: self.mandatory(ElementId::LocationType, |value| {
                LocationType::decode(value).map_err(Location)
            })?,
            cell: self.mandatory(ElementId::CellIdentifier, |value| {
                CellIdentifier::decode(value).map_err(Cell)
            })?,
            client_type: self.optional(ElementId::LcsClientType, |value| {
                LcsClientType::decode(value).map_err(Location)
            })?,
            priority: self.optional(ElementId::LcsPriority, |value| {
                first(value).map(LcsPriority::from_code)
            })?,
            quality_of_service: self.optional(ElementId::LcsQos, |value| {
                QualityOfService::decode(value).map_err(Location)
            })?,
            apdu: self.optional(ElementId::Apdu, apdu)?,
            imsi: self.optional(ElementId::Imsi, |value| {
                match MobileIdentity::decode(&with_type(value, IMSI)) {
                    Ok(MobileIdentity::Imsi(imsi)) => Ok(imsi),
                    Ok(_) => Err(MobileIdentityError::UnknownType),
                    Err(error) => Err(error),
                }
                .map_err(ElementError::Identity)
            })?,
            imei: self.optional(ElementId::Imei, |value| {
                match MobileIdentity::decode(&with_type(value, IMEI)) {
                    Ok(MobileIdentity::Imei(imei)) => Ok(imei),
                    Ok(_) => Err(MobileIdentityError::UnknownType),
                    Err(error) => Err(error),
                }
                .map_err(ElementError::Identity)
            })?,
        })
    }
}

/// The types of identity of an IMSI and an IMEI (3GPP TS 24.008 10.5.1.4).
pub(crate) const IMSI: u8 = 1;
pub(crate) const IMEI: u8 = 2;

/// A Mobile Identity's octets with this type. The element's identifier says which identity it
/// is, and a receiver ignores the type inside (3GPP TS 49.031 10.11, 10.29).
pub(crate) fn with_type(value: &[u8], identity: u8) -> Vec<u8> {
    let mut value = value.to_vec();
    if let Some(first) = value.first_mut() {
        *first = *first & !7 | identity;
    }
    value
}

fn first(value: &[u8]) -> Result<u8, ElementError> {
    let first = value.first().copied();
    first.ok_or(ElementError::Location(LocationError::Truncated))
}

fn lcs_cause(value: &[u8]) -> Result<LcsCause, ElementError> {
    LcsCause::decode(value).map_err(ElementError::Location)
}

/// The BSSLAP message of an APDU element. Bit 8 of the protocol is spare.
fn apdu(value: &[u8]) -> Result<bsslap::Message, ElementError> {
    let protocol = first(value)? & 0x7f;
    if protocol != ApduProtocol::Bsslap.code() {
        return Err(ElementError::Protocol(protocol));
    }
    bsslap::Message::decode(&value[1..]).map_err(ElementError::Bsslap)
}

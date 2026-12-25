// SPDX-License-Identifier: GPL-3.0-or-later

//! The messages of location services and their elements, whose values are those of BSSMAP-LE
//! (3GPP TS 49.031).

use std::fmt;

use super::builder::{Elements, MessageError};
use super::{ElementId, MessageType};
use crate::gsm::gad::{AltitudeUncertainty, Area, Uncertainty};
use crate::gsm::gsm48::{Imsi, MobileIdentity};

codes! {
    /// The method that a mobile station gets assistance for (3GPP TS 49.031 10.18).
    pub enum PositioningMethod {
        0x01 MobileAssistedEOtd = "mobile assisted E-OTD",
        0x02 MobileBasedEOtd = "mobile based E-OTD",
        0x03 AssistedGps = "assisted GPS",
        0x04 AssistedGanss = "assisted GANSS",
        0x05 AssistedGpsAndGanss = "assisted GPS and assisted GANSS",
    }
}

codes! {
    /// Why a location request failed or ended (3GPP TS 49.031 10.13).
    pub enum LcsCauseCode {
        0x00 Unspecified = "unspecified",
        0x01 SystemFailure = "system failure",
        0x02 ProtocolError = "protocol error",
        0x03 DataMissing = "data missing in position request",
        0x04 UnexpectedDataValue = "unexpected data value in position request",
        0x05 PositionMethodFailure = "position method failure",
        0x06 TargetMsUnreachable = "target MS unreachable",
        0x07 LocationRequestAborted = "location request aborted",
        0x08 FacilityNotSupported = "facility not supported",
        0x09 InterBscHandoverOngoing = "inter-BSC handover ongoing",
        0x0a IntraBscHandoverComplete = "intra-BSC handover complete",
        0x0b Congestion = "congestion",
        0x0c InterNseCellChange = "inter NSE cell change",
        0x0d RoutingAreaUpdate = "routing area update",
        0x0e PtmsiReallocation = "P-TMSI reallocation",
        0x0f GprsSuspension = "suspension of GPRS services",
    }
}

codes! {
    /// Who wants to know a location (3GPP TS 49.031 10.14).
    pub enum LcsClientCode {
        0x00 ValueAdded = "value added client",
        0x20 PlmnOperator = "PLMN operator",
        0x21 BroadcastService = "PLMN operator, broadcast service",
        0x22 OperationAndMaintenance = "PLMN operator, O&M",
        0x23 AnonymousStatistics = "PLMN operator, anonymous statistics",
        0x24 TargetMsService = "PLMN operator, target MS service support",
        0x30 EmergencyServices = "emergency services",
        0x40 LawfulIntercept = "lawful intercept services",
    }
}

codes! {
    /// How long a location may take (3GPP TS 49.031 10.16).
    pub enum ResponseTime {
        0x01 LowDelay = "low delay",
        0x02 DelayTolerant = "delay tolerant",
    }
}

/// Why an element of location services couldn't be encoded or decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LocationError {
    /// The value ends too early.
    Truncated,
    /// Reserved location information.
    Information(u8),
    /// A reserved positioning method.
    Method(u8),
    /// A request for a location without the client type or quality of service, which it needs.
    MissingClient,
}

impl fmt::Display for LocationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("location element is too short"),
            Self::Information(code) => write!(f, "unknown location information {code}"),
            Self::Method(code) => write!(f, "unknown positioning method {code}"),
            Self::MissingClient => {
                f.write_str("request for a location without a client type or quality of service")
            }
        }
    }
}

impl std::error::Error for LocationError {}

/// The value of a Location Type element (3GPP TS 48.008 3.2.2.63, 3GPP TS 49.031 10.18): what
/// a request is for.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{LocationType, PositioningMethod};
///
/// let gps = LocationType::AssistanceData(PositioningMethod::AssistedGps);
/// assert_eq!(gps.encode(), [0x01, 0x03]);
/// assert_eq!(LocationType::decode(&[0x01, 0x03])?, gps);
/// assert_eq!(LocationType::CurrentLocation.encode(), [0x00]);
/// # Ok::<(), osmocore_rs::gsm::gsm0808::LocationError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LocationType {
    /// Where the mobile station is.
    CurrentLocation,
    /// Assistance data for the mobile station.
    AssistanceData(PositioningMethod),
    /// The keys for broadcast assistance data.
    DecipheringKeys(PositioningMethod),
}

impl LocationType {
    /// The element's value.
    pub fn encode(self) -> Vec<u8> {
        match self {
            Self::CurrentLocation => vec![0],
            Self::AssistanceData(method) => vec![1, method.code()],
            Self::DecipheringKeys(method) => vec![2, method.code()],
        }
    }

    /// Reads the element's value. It ignores additional octets.
    pub fn decode(value: &[u8]) -> Result<Self, LocationError> {
        let (information, rest) = value.split_first().ok_or(LocationError::Truncated)?;
        let kind = match information {
            0 => return Ok(Self::CurrentLocation),
            1 => Self::AssistanceData,
            2 => Self::DecipheringKeys,
            _ => return Err(LocationError::Information(*information)),
        };
        let method = *rest.first().ok_or(LocationError::Truncated)?;
        PositioningMethod::from_code(method)
            .map(kind)
            .ok_or(LocationError::Method(method))
    }
}

/// The value of an LCS Cause element (3GPP TS 48.008 3.2.2.66, 3GPP TS 49.031 10.13): an
/// [`LcsCauseCode`], or in a received message perhaps a cause that the specification doesn't
/// assign.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{LcsCause, LcsCauseCode};
///
/// let congestion = LcsCause::from(LcsCauseCode::Congestion);
/// assert_eq!(congestion.encode(), [0x0b]);
/// let failure = LcsCause::position_method_failure(2);
/// assert_eq!(LcsCause::decode(&[0x05, 0x02])?, failure);
/// assert_eq!(failure.diagnostic(), Some(2));
/// # Ok::<(), osmocore_rs::gsm::gsm0808::LocationError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LcsCause {
    octet: u8,
    diagnostic: Option<u8>,
}

impl LcsCause {
    /// A [`PositionMethodFailure`](LcsCauseCode::PositionMethodFailure) with its diagnostic, a
    /// PositionMethodFailure-Diagnostic of 3GPP TS 29.002. Other causes can't have one.
    pub const fn position_method_failure(diagnostic: u8) -> Self {
        Self {
            octet: LcsCauseCode::PositionMethodFailure.code(),
            diagnostic: Some(diagnostic),
        }
    }

    /// The cause, or `None` if the specification doesn't assign it.
    pub const fn code(self) -> Option<LcsCauseCode> {
        LcsCauseCode::from_code(self.octet)
    }

    /// The cause's octet on the wire.
    pub const fn octet(self) -> u8 {
        self.octet
    }

    /// More about a [position method failure](Self::position_method_failure).
    pub const fn diagnostic(self) -> Option<u8> {
        self.diagnostic
    }

    /// The element's value.
    pub fn encode(self) -> Vec<u8> {
        [self.octet].into_iter().chain(self.diagnostic).collect()
    }

    /// Reads the element's value. It ignores additional octets, also a diagnostic of a cause
    /// that can't have one.
    pub fn decode(value: &[u8]) -> Result<Self, LocationError> {
        let (&octet, rest) = value.split_first().ok_or(LocationError::Truncated)?;
        let failure = octet == LcsCauseCode::PositionMethodFailure.code();
        Ok(Self {
            octet,
            diagnostic: rest.first().copied().filter(|_| failure),
        })
    }
}

impl From<LcsCauseCode> for LcsCause {
    fn from(code: LcsCauseCode) -> Self {
        Self {
            octet: code.code(),
            diagnostic: None,
        }
    }
}

impl fmt::Display for LcsCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.code() {
            Some(code) => f.write_str(code.name())?,
            None => write!(f, "unknown LCS cause {}", self.octet)?,
        }
        self.diagnostic
            .map_or(Ok(()), |diagnostic| write!(f, ", diagnostic {diagnostic}"))
    }
}

/// The value of an LCS Client Type element (3GPP TS 48.008 3.2.2.67, 3GPP TS 49.031 10.14): an
/// [`LcsClientCode`], or in a received message perhaps a reserved one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LcsClientType(u8);

impl LcsClientType {
    /// The kind of client, or `None` if the octet is reserved.
    pub const fn code(self) -> Option<LcsClientCode> {
        LcsClientCode::from_code(self.0)
    }

    /// The octet on the wire.
    pub const fn octet(self) -> u8 {
        self.0
    }

    /// Reads the element's value. It ignores additional octets.
    pub fn decode(value: &[u8]) -> Result<Self, LocationError> {
        value
            .first()
            .map(|octet| Self(*octet))
            .ok_or(LocationError::Truncated)
    }
}

impl From<LcsClientCode> for LcsClientType {
    fn from(code: LcsClientCode) -> Self {
        Self(code.code())
    }
}

impl fmt::Display for LcsClientType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.code() {
            Some(code) => f.write_str(code.name()),
            None => write!(f, "reserved LCS client type {:#04x}", self.0),
        }
    }
}

/// Whether a request is for the altitude, too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AltitudeRequest {
    /// It isn't.
    #[default]
    None,
    /// It is, and doesn't say how exact it has to be.
    Any,
    /// It is, with this uncertainty at most.
    Within(AltitudeUncertainty),
}

/// The value of an LCS QoS element (3GPP TS 48.008 3.2.2.69, 3GPP TS 49.031 10.16): what a
/// location has to have. The default asks for a place, without conditions.
///
/// ```
/// use osmocore_rs::gsm::gad::Uncertainty;
/// use osmocore_rs::gsm::gsm0808::{QualityOfService, ResponseTime};
///
/// let within_100_meters = QualityOfService {
///     horizontal: Uncertainty::from_millimeters(100_000),
///     response_time: Some(ResponseTime::LowDelay),
///     ..QualityOfService::default()
/// };
/// assert_eq!(within_100_meters.encode(), [0x00, 0x9a, 0x00, 0x40]);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct QualityOfService {
    /// Whether to report the velocity, if it's available.
    pub velocity: bool,
    /// The largest radius of uncertainty, `None` if it isn't specified.
    pub horizontal: Option<Uncertainty>,
    /// Whether to report the altitude, and how exact it has to be.
    pub altitude: AltitudeRequest,
    /// How long it may take, `None` if it isn't specified.
    pub response_time: Option<ResponseTime>,
}

impl QualityOfService {
    /// The element's value.
    pub fn encode(self) -> [u8; 4] {
        let (vertical, accuracy) = match self.altitude {
            AltitudeRequest::None => (0, 0),
            AltitudeRequest::Any => (1, 0),
            AltitudeRequest::Within(uncertainty) => (1, 0x80 | uncertainty.code()),
        };
        [
            u8::from(self.velocity) << 1 | vertical,
            self.horizontal.map_or(0, |radius| 0x80 | radius.code()),
            accuracy,
            self.response_time.map_or(0, ResponseTime::code) << 6,
        ]
    }

    /// Reads the element's value. It ignores additional octets, spare bits, the vertical
    /// accuracy if the altitude isn't asked for, and the reserved response time.
    pub fn decode(value: &[u8]) -> Result<Self, LocationError> {
        let [flags, horizontal, vertical, time] =
            *value.first_chunk().ok_or(LocationError::Truncated)?;
        // Bit 8 says whether there is an accuracy in bits 7 to 1, which always has a step.
        let accuracy = |octet: u8| (octet & 0x80 != 0).then_some(octet & 0x7f);
        Ok(Self {
            velocity: flags & 2 != 0,
            horizontal: accuracy(horizontal).and_then(Uncertainty::from_code),
            altitude: match accuracy(vertical).and_then(AltitudeUncertainty::from_code) {
                _ if flags & 1 == 0 => AltitudeRequest::None,
                None => AltitudeRequest::Any,
                Some(uncertainty) => AltitudeRequest::Within(uncertainty),
            },
            response_time: ResponseTime::from_code(time >> 6),
        })
    }
}

/// PERFORM LOCATION REQUEST (3GPP TS 48.008 3.2.1.71): the MSC asks the BSS for the location of
/// a mobile station, or for help to find it.
///
/// A request for the [current location](LocationType::CurrentLocation) must have a client type
/// and a quality of service. libosmocore can't send either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PerformLocationRequest {
    /// What the request is for.
    pub location_type: LocationType,
    /// Who wants to know.
    pub client_type: Option<LcsClientType>,
    /// How exact and how soon.
    pub quality_of_service: Option<QualityOfService>,
    /// The subscriber, if known.
    pub imsi: Option<Imsi>,
}

impl PerformLocationRequest {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        if self.location_type == LocationType::CurrentLocation
            && (self.client_type.is_none() || self.quality_of_service.is_none())
        {
            return Err(LocationError::MissingClient.into());
        }
        Elements::new(MessageType::PerformLocationRequest)
            .variable(ElementId::LocationType, Some(self.location_type.encode()))
            .variable(
                ElementId::LcsClientType,
                self.client_type.map(|client| [client.octet()]),
            )
            .variable(
                ElementId::LcsQos,
                self.quality_of_service.map(QualityOfService::encode),
            )
            .variable(
                ElementId::Imsi,
                self.imsi.map(|imsi| MobileIdentity::Imsi(imsi).encode()),
            )
            .finish()
    }
}

/// PERFORM LOCATION RESPONSE (3GPP TS 48.008 3.2.1.72): the result of a
/// [`PerformLocationRequest`].
///
/// ```
/// use osmocore_rs::gsm::gad::{Area, Point};
/// use osmocore_rs::gsm::gsm0808::{LcsCauseCode, PerformLocationResponse};
///
/// let found = PerformLocationResponse {
///     result: Ok(Some(Area::from(Point::new(45_000_000, -90_000_000).unwrap()))),
/// };
/// assert_eq!(
///     found.encode()?,
///     [0x00, 0x0a, 0x2d, 0x45, 0x07, 0x00, 0x40, 0x00, 0x00, 0xc0, 0x00, 0x00]
/// );
/// let failed = PerformLocationResponse {
///     result: Err(LcsCauseCode::TargetMsUnreachable.into()),
/// };
/// assert_eq!(failed.encode()?, [0x00, 0x04, 0x2d, 0x47, 0x01, 0x06]);
/// # Ok::<(), osmocore_rs::gsm::gsm0808::MessageError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PerformLocationResponse {
    /// Where the mobile station is, `None` if the mobile station got the assistance data that
    /// was asked for, or why the request failed.
    pub result: Result<Option<Area>, LcsCause>,
}

impl PerformLocationResponse {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        let message = Elements::new(MessageType::PerformLocationResponse);
        match &self.result {
            Ok(area) => message.variable(
                ElementId::LocationEstimate,
                area.as_ref().map(Area::as_bytes),
            ),
            Err(cause) => message.variable(ElementId::LcsCause, Some(cause.encode())),
        }
        .finish()
    }
}

/// PERFORM LOCATION ABORT (3GPP TS 48.008 3.2.1.73): the MSC no longer wants the result of a
/// [`PerformLocationRequest`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PerformLocationAbort {
    /// Why.
    pub cause: LcsCause,
}

impl PerformLocationAbort {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::PerformLocationAbort)
            .variable(ElementId::LcsCause, Some(self.cause.encode()))
            .finish()
    }
}

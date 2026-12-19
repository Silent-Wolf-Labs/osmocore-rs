// SPDX-License-Identifier: GPL-3.0-or-later

//! The messages of location services and their elements, whose values are those of BSSMAP-LE
//! (3GPP TS 49.031).

use std::fmt;

use super::builder::{Elements, MessageError};
use super::{ElementId, MessageType};
use crate::gsm::gad::Area;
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

/// Why an element of location services couldn't be encoded or decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocationError {
    /// The value ends too early.
    Truncated,
    /// Reserved location information.
    Information(u8),
    /// A reserved positioning method.
    Method(u8),
    /// A cause that isn't assigned.
    Cause(u8),
    /// A diagnostic for a cause that can't have one.
    Diagnostic(LcsCauseCode),
    /// A request for a location without the client type or quality of service, which it needs.
    MissingClient,
}

impl fmt::Display for LocationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("location element is too short"),
            Self::Information(code) => write!(f, "unknown location information {code}"),
            Self::Method(code) => write!(f, "unknown positioning method {code}"),
            Self::Cause(code) => write!(f, "unknown LCS cause {code}"),
            Self::Diagnostic(code) => write!(f, "LCS cause \"{code}\" can't have a diagnostic"),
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

/// The value of an LCS Cause element (3GPP TS 48.008 3.2.2.66, 3GPP TS 49.031 10.13).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LcsCause {
    /// The cause.
    pub code: LcsCauseCode,
    /// More about a [`PositionMethodFailure`](LcsCauseCode::PositionMethodFailure), as a
    /// PositionMethodFailure-Diagnostic of 3GPP TS 29.002. Other causes can't have one.
    pub diagnostic: Option<u8>,
}

impl LcsCause {
    /// The element's value.
    pub fn encode(&self) -> Result<Vec<u8>, LocationError> {
        match self.diagnostic {
            None => Ok(vec![self.code.code()]),
            Some(diagnostic) if self.code == LcsCauseCode::PositionMethodFailure => {
                Ok(vec![self.code.code(), diagnostic])
            }
            Some(_) => Err(LocationError::Diagnostic(self.code)),
        }
    }

    /// Reads the element's value. It ignores additional octets, also a diagnostic of a cause
    /// that can't have one.
    pub fn decode(value: &[u8]) -> Result<Self, LocationError> {
        let (code, rest) = value.split_first().ok_or(LocationError::Truncated)?;
        let code = LcsCauseCode::from_code(*code).ok_or(LocationError::Cause(*code))?;
        let diagnostic = rest.first().copied();
        Ok(Self {
            code,
            diagnostic: diagnostic.filter(|_| code == LcsCauseCode::PositionMethodFailure),
        })
    }
}

impl From<LcsCauseCode> for LcsCause {
    fn from(code: LcsCauseCode) -> Self {
        Self {
            code,
            diagnostic: None,
        }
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
    /// The octet of an LCS Client Type (3GPP TS 49.031 10.14): who wants to know.
    pub client_type: Option<u8>,
    /// The octets of an LCS QoS (3GPP TS 49.031 10.16): how exact and how soon.
    pub quality_of_service: Option<[u8; 4]>,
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
                self.client_type.map(|octet| [octet]),
            )
            .variable(ElementId::LcsQos, self.quality_of_service)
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
            Err(cause) => message.variable(ElementId::LcsCause, Some(cause.encode()?)),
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
            .variable(ElementId::LcsCause, Some(self.cause.encode()?))
            .finish()
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later

//! The Cause element.

use std::fmt;

codes! {
    /// A cause the specification assigns (3GPP TS 48.008 3.2.2.5).
    pub enum CauseCode {
        0x00 RadioInterfaceMessageFailure = "RADIO INTERFACE MESSAGE FAILURE",
        0x01 RadioInterfaceFailure = "RADIO INTERFACE FAILURE",
        0x02 UplinkQuality = "UPLINK QUALITY",
        0x03 UplinkStrength = "UPLINK STRENGTH",
        0x04 DownlinkQuality = "DOWNLINK QUALITY",
        0x05 DownlinkStrength = "DOWNLINK STRENGTH",
        0x06 Distance = "DISTANCE",
        0x07 OAndMIntervention = "O AND M INTERVENTION",
        0x08 ResponseToMscInvocation = "RESPONSE TO MSC INVOCATION",
        0x09 CallControl = "CALL CONTROL",
        0x0a RevertedToOldChannel = "RADIO INTERFACE FAILURE REVERSION",
        0x0b HandoverSuccessful = "HANDOVER SUCCESSFUL",
        0x0c BetterCell = "BETTER CELL",
        0x0d DirectedRetry = "DIRECTED RETRY",
        0x0e JoinedGroupCallChannel = "JOINED GROUP CALL CHANNEL",
        0x0f Traffic = "TRAFFIC",
        0x10 ReduceLoadInServingCell = "REDUCE LOAD IN SERVING CELL",
        0x11 TrafficLoadHigherInTargetCell = "TRAFFIC LOAD IN TGT HIGHER THAN IN SRC CELL",
        0x12 RelocationTriggered = "RELOCATION TRIGGERED",
        0x14 RequestedOptionNotAuthorised = "REQUESTED OPT NOT AUTHORISED",
        0x15 AlternativeChannelConfigurationRequested = "ALT CHAN CONFIG REQUESTED",
        0x16 ResponseToInternalHandoverEnquiry = "RESP TO INT HO ENQ MSG",
        0x17 InternalHandoverEnquiryReject = "INT HO ENQUIRY REJECT",
        0x18 RedundancyLevelNotAdequate = "REDUNDANCY LEVEL NOT ADEQUATE",
        0x20 EquipmentFailure = "EQUIPMENT FAILURE",
        0x21 NoRadioResourceAvailable = "NO RADIO RESOURCE AVAILABLE",
        0x22 RequestedTerrestrialResourceUnavailable = "RQSTED TERRESTRIAL RESOURCE UNAVAILABLE",
        0x23 CcchOverload = "CCCH OVERLOAD",
        0x24 ProcessorOverload = "PROCESSOR OVERLOAD",
        0x25 BssNotEquipped = "BSS NOT EQUIPPED",
        0x26 MsNotEquipped = "MS NOT EQUIPPED",
        0x27 InvalidCell = "INVALID CELL",
        0x28 TrafficLoad = "TRAFFIC LOAD",
        0x29 Preemption = "PREEMPTION",
        0x2a DtmHandoverSgsnFailure = "DTM HO SGSN FAILURE",
        0x2b DtmHandoverPsAllocationFailure = "DTM HO PS ALLOC FAILURE",
        0x30 RequestedTranscodingUnavailable = "RQSTED TRANSCODING RATE ADAPTION UNAVAILABLE",
        0x31 CircuitPoolMismatch = "CIRCUIT POOL MISMATCH",
        0x32 SwitchCircuitPool = "SWITCH CIRCUIT POOL",
        0x33 RequestedSpeechVersionUnavailable = "RQSTED SPEECH VERSION UNAVAILABLE",
        0x34 LsaNotAllowed = "LSA NOT ALLOWED",
        0x35 RequestedCodecUnavailable = "REQ CODEC TYPE OR CONFIG UNAVAIL",
        0x36 RequestedAInterfaceTypeUnavailable = "REQ A IF TYPE UNAVAIL",
        0x37 InvalidCsgCell = "INVALID CSG CELL",
        0x3f RequestedRedundancyLevelNotAvailable = "REQ REDUND LEVEL NOT AVAIL",
        0x40 CipheringAlgorithmNotSupported = "CIPHERING ALGORITHM NOT SUPPORTED",
        0x41 GeranIuModeFailure = "GERAN IU MODE FAILURE",
        0x42 IncomingRelocationNotSupported = "INC RELOC NOT SUPP DT PUESBINE FEATURE",
        0x43 AccessRestrictedDueToSharedNetworks = "ACCESS RESTRICTED DUE TO SHARED NETWORKS",
        0x44 RequestedCodecNotSupported = "REQ CODEC TYPE OR CONFIG NOT SUPP",
        0x45 RequestedAInterfaceTypeNotSupported = "REQ A IF TYPE NOT SUPP",
        0x46 RequestedRedundancyLevelNotSupported = "REQ REDUND LVL NOT SUPP",
        0x50 TerrestrialCircuitAlreadyAllocated = "TERRESTRIAL CIRCUIT ALREADY ALLOCATED",
        0x51 InvalidMessageContents = "INVALID MESSAGE CONTENTS",
        0x52 InformationElementOrFieldMissing = "INFORMATION ELEMENT OR FIELD MISSING",
        0x53 IncorrectValue = "INCORRECT VALUE",
        0x54 UnknownMessageType = "UNKNOWN MESSAGE TYPE",
        0x55 UnknownInformationElement = "UNKNOWN INFORMATION ELEMENT",
        0x56 DtmHandoverInvalidPsIndication = "DTM HO INVALID PS IND",
        0x57 CallIdentifierAlreadyAllocated = "CALL ID ALREADY ALLOC",
        0x60 ProtocolErrorBetweenBssAndMsc = "PROTOCOL ERROR BETWEEN BSS AND MSC",
        0x61 VgcsVbsCallNonExistent = "VGCS VBS CALL NON EXISTENT",
        0x62 DtmHandoverTimerExpiry = "DTM HO TIMER EXPIRY",
    }
}

codes! {
    /// The class of a cause, bits 7 to 5 of its first octet (3GPP TS 48.008 3.2.2.5). Classes
    /// 0 and 1 have the same meaning.
    pub enum CauseClass {
        0x00 NormalEvent0 = "Normal event",
        0x01 NormalEvent1 = "Normal event",
        0x02 ResourceUnavailable = "Resource unavailable",
        0x03 NotAvailable = "Service or option not available",
        0x04 NotImplemented = "Service or option not implemented",
        0x05 InvalidMessage = "Invalid message",
        0x06 ProtocolError = "Protocol error",
        0x07 Interworking = "Interworking",
    }
}

/// Why a Cause element's value couldn't be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CauseError {
    /// The value is empty, or its first octet says a second follows and none does.
    Truncated,
    /// The first octet says a second follows but has bits set that give the second no
    /// meaning. This is the first octet.
    Reserved(u8),
}

impl fmt::Display for CauseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("cause is too short"),
            Self::Reserved(octet) => write!(f, "reserved first octet 0x{octet:02x} of a cause"),
        }
    }
}

impl std::error::Error for CauseError {}

/// The value of a Cause element (3GPP TS 48.008 3.2.2.5).
///
/// A cause is one octet, or two where the second is for national use and the first gives
/// only its class.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{Cause, CauseClass, CauseCode};
///
/// let cause = Cause::from(CauseCode::CallControl);
/// assert_eq!(cause.encode(), [0x09]);
///
/// let national = Cause::national(CauseClass::InvalidMessage, 0x09);
/// assert_eq!(national.encode(), [0xd0, 0x09]);
/// assert_eq!(national.code(), None);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cause {
    class: CauseClass,
    /// The low four bits of a one-octet cause, or the second octet of a national one.
    value: u8,
    national: bool,
}

impl From<CauseCode> for Cause {
    fn from(code: CauseCode) -> Self {
        Self::one_octet(code.code())
    }
}

/// The class in bits 7 to 5 of a cause's first octet.
pub(crate) const fn class_of(octet: u8) -> CauseClass {
    CauseClass::ALL[(octet >> 4 & 7) as usize]
}

impl Cause {
    const fn one_octet(octet: u8) -> Self {
        Self {
            class: class_of(octet),
            value: octet & 0x0f,
            national: false,
        }
    }

    /// The one-octet cause `octet`, assigned or not, or `None` if it has the extension bit
    /// (0x80).
    pub const fn from_octet(octet: u8) -> Option<Self> {
        if octet & 0x80 == 0 {
            Some(Self::one_octet(octet))
        } else {
            None
        }
    }

    /// A two-octet cause, whose second octet is for national use.
    pub const fn national(class: CauseClass, octet: u8) -> Self {
        Self {
            class,
            value: octet,
            national: true,
        }
    }

    /// The cause the specification assigns, or `None` for a national or unassigned one.
    pub const fn code(self) -> Option<CauseCode> {
        match self.octet() {
            Some(octet) => CauseCode::from_code(octet),
            None => None,
        }
    }

    /// The octet of a one-octet cause.
    pub const fn octet(self) -> Option<u8> {
        if self.national {
            None
        } else {
            Some(self.class.code() << 4 | self.value)
        }
    }

    /// The second octet of a two-octet cause, for national use.
    pub const fn national_octet(self) -> Option<u8> {
        if self.national {
            Some(self.value)
        } else {
            None
        }
    }

    /// The class of the cause.
    pub const fn class(self) -> CauseClass {
        self.class
    }

    /// The element's value, without its identifier and length.
    pub fn encode(self) -> Vec<u8> {
        match self.octet() {
            Some(octet) => vec![octet],
            None => vec![0x80 | self.class.code() << 4, self.value],
        }
    }

    /// Reads the element's value. As TS 48.008 3.1.19.3 asks, octets after the cause are
    /// ignored.
    pub const fn decode(value: &[u8]) -> Result<Self, CauseError> {
        match value {
            [first @ 0..0x80, ..] => Ok(Self::one_octet(*first)),
            [] | [_] => Err(CauseError::Truncated),
            [first, second, ..] if *first & 0x0f == 0 => {
                Ok(Self::national(class_of(*first), *second))
            }
            [first, ..] => Err(CauseError::Reserved(*first)),
        }
    }
}

/// The name of an assigned cause, as libosmocore has it, or the octets of another.
impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.octet(), self.code()) {
            (_, Some(code)) => code.fmt(f),
            (Some(octet), None) => write!(f, "unknown 0x{octet:x}"),
            (None, None) => write!(f, "{}, national 0x{:02x}", self.class, self.value),
        }
    }
}

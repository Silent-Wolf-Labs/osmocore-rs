// SPDX-License-Identifier: GPL-3.0-or-later

//! The information elements of BSSMAP messages and their formats.

use crate::gsm::tlv::{TlvDef, TlvDefinition, TlvType};

definitions! {
    /// A BSSMAP information element identifier (3GPP TS 48.008 3.2.2), with the clause that
    /// defines it.
    ///
    /// The last three aren't in the specification: Osmocom defines them for Osmux and
    /// Themyscira Wireless for RTP extensions.
    pub enum ElementId {
        0x01 CircuitIdentityCode fixed(2) "3.2.2.2",
        0x03 ResourceAvailable fixed(20) "3.2.2.4",
        0x04 Cause tlv "3.2.2.5",
        0x05 CellIdentifier tlv "3.2.2.17",
        0x06 Priority tlv "3.2.2.18",
        0x07 Layer3HeaderInformation tlv "3.2.2.9",
        0x08 Imsi tlv "3.2.2.6",
        0x09 Tmsi tlv "3.2.2.7",
        0x0a EncryptionInformation tlv "3.2.2.10",
        0x0b ChannelType tlv "3.2.2.11",
        0x0c Periodicity tv "3.2.2.12",
        0x0d ExtendedResourceIndicator tv "3.2.2.13",
        0x0e NumberOfMss tv "3.2.2.8",
        0x12 ClassmarkInformationType2 tlv "3.2.2.19",
        0x13 ClassmarkInformationType3 tlv "3.2.2.20",
        0x14 InterferenceBandToBeUsed tv "3.2.2.21",
        0x15 RrCause tv "3.2.2.22",
        0x17 Layer3Information tlv "3.2.2.24",
        0x18 Dlci tv "3.2.2.25",
        0x19 DownlinkDtxFlag tv "3.2.2.26",
        0x1a CellIdentifierList tlv "3.2.2.27",
        0x1b ResponseRequest t "3.2.2.28",
        0x1c ResourceIndicationMethod tv "3.2.2.29",
        0x1d ClassmarkInformationType1 tv "3.2.2.30",
        0x1e CircuitIdentityCodeList tlv "3.2.2.31",
        0x1f Diagnostic tlv "3.2.2.32",
        0x20 Layer3MessageContents tlv "3.2.2.35",
        0x21 ChosenChannel tv "3.2.2.33",
        0x22 TotalResourceAccessible fixed(4) "3.2.2.14",
        0x23 CipherResponseMode tv "3.2.2.34",
        0x24 ChannelNeeded tv "3.2.2.36",
        0x25 TraceType tv "3.2.2.37",
        0x26 TriggerId tlv "3.2.2.38",
        0x27 TraceReference fixed(2) "3.2.2.39",
        0x28 TransactionId tlv "3.2.2.40",
        0x29 MobileIdentity tlv "3.2.2.41",
        0x2a OmcId tlv "3.2.2.42",
        0x2b ForwardIndicator tv "3.2.2.43",
        0x2c ChosenEncryptionAlgorithm tv "3.2.2.44",
        0x2d CircuitPool tv "3.2.2.45",
        0x2e CircuitPoolList tlv "3.2.2.46",
        0x2f TimeIndication tv "3.2.2.47",
        0x30 ResourceSituation tlv "3.2.2.48",
        0x31 CurrentChannelType1 tv "3.2.2.49",
        0x32 QueueingIndicator tv "3.2.2.50",
        0x33 AssignmentRequirement tv "3.2.2.52",
        0x35 TalkerFlag t "3.2.2.54",
        0x36 ConnectionReleaseRequested t "3.2.2.3",
        0x37 GroupCallReference tlv "3.2.2.55",
        0x38 EmlppPriority tv "3.2.2.56",
        0x39 ConfigurationEvolutionIndication tv "3.2.2.57",
        0x3a OldBssToNewBssInformation tlv "3.2.2.58",
        0x3b LsaIdentifier tlv "3.2.2.15",
        0x3c LsaIdentifierList tlv "3.2.2.16",
        0x3d LsaInformation tlv "3.2.2.23",
        0x3e LcsQos tlv "3.2.2.60",
        0x3f LsaAccessControlSuppression tv "3.2.2.61",
        0x40 SpeechVersion tv "3.2.2.51",
        0x43 LcsPriority tlv "3.2.2.62",
        0x44 LocationType tlv "3.2.2.63",
        0x45 LocationEstimate tlv "3.2.2.64",
        0x46 PositioningData tlv "3.2.2.65",
        0x47 LcsCause tlv "3.2.2.66",
        0x48 LcsClientType tlv "3.2.2.67",
        0x49 Apdu tlv "3.2.2.68",
        0x4a NetworkElementIdentity tlv "3.2.2.69",
        0x4b GpsAssistanceData tlv "3.2.2.70",
        0x4c DecipheringKeys tlv "3.2.2.71",
        0x4d ReturnErrorRequest tlv "3.2.2.72",
        0x4e ReturnErrorCause tlv "3.2.2.73",
        0x4f Segmentation tlv "3.2.2.74",
        0x50 ServiceHandover tlv "3.2.2.75",
        0x51 SourceToTargetRncUmts tlv "3.2.2.76",
        0x52 SourceToTargetRncCdma2000 tlv "3.2.2.77",
        0x53 GeranClassmark tlv "3.2.2.78",
        0x54 GeranBscContainer tlv "3.2.2.79",
        0x55 VelocityEstimate tlv "3.2.2.87",
        0x61 NewBssToOldBssInformation tlv "3.2.2.80",
        0x63 InterSystemInformation tlv "3.2.2.81",
        0x64 SnaAccessInformation tlv "3.2.2.82",
        0x65 VstkRandInformation tlv "3.2.2.83",
        0x66 VstkInformation tlv "3.2.2.84",
        0x67 PagingInformation tv "3.2.2.85",
        0x68 Imei tlv "3.2.2.86",
        0x69 VgcsFeatureFlags tlv "3.2.2.88",
        0x6a TalkerPriority tv "3.2.2.89",
        0x6b EmergencySetIndication t "3.2.2.90",
        0x6c TalkerIdentity tlv "3.2.2.91",
        0x6d CellIdentifierListSegment tlv "3.2.2.27a",
        0x6e SmsToVgcs tlv "3.2.2.92",
        0x6f VgcsTalkerMode tlv "3.2.2.93",
        0x70 VgcsVbsCellStatus tlv "3.2.2.94",
        0x71 CellIdentifierListSegmentEstablished tlv "3.2.2.27b",
        0x72 CellIdentifierListSegmentToBeEstablished tlv "3.2.2.27c",
        0x73 CellIdentifierListSegmentReleased tlv "3.2.2.27e",
        0x74 CellIdentifierListSegmentNotEstablished tlv "3.2.2.27f",
        0x75 GanssAssistanceData tlv "3.2.2.95",
        0x76 GanssPositioningData tlv "3.2.2.96",
        0x77 GanssLocationType tlv "3.2.2.97",
        0x78 ApplicationData tlv "3.2.2.98",
        0x79 DataIdentity tlv "3.2.2.99",
        0x7a ApplicationDataInformation tlv "3.2.2.100",
        0x7b Msisdn tlv "3.2.2.101",
        0x7c AoipTransportLayerAddress tlv "3.2.2.102",
        0x7d SpeechCodecList tlv "3.2.2.103",
        0x7e SpeechCodec tlv "3.2.2.104",
        0x7f CallIdentifier fixed(4) "3.2.2.105",
        0x80 CallIdentifierList tlv "3.2.2.106",
        0x81 AInterfaceSelectorForReset tv "3.2.2.107",
        0x83 Kc128 fixed(16) "3.2.2.109",
        0x84 CsgIdentifier tlv "3.2.2.110",
        0x85 RedirectAttemptFlag t "3.2.2.111",
        0x86 RerouteRejectCause tv "3.2.2.112",
        0x87 SendSequenceNumber tv "3.2.2.113",
        0x88 RerouteCompleteOutcome tv "3.2.2.114",
        0x89 GlobalCallReference tlv "3.2.2.115",
        0x8a LclsConfiguration tv "3.2.2.116",
        0x8b LclsConnectionStatusControl tv "3.2.2.117",
        0x8c LclsCorrelationNotNeeded t "3.2.2.118",
        0x8d LclsBssStatus tv "3.2.2.119",
        0x8e LclsBreakRequest t "3.2.2.120",
        0x8f CsfbIndication t "3.2.2.121",
        0x90 CsToPsSrvcc t "3.2.2.122",
        0x91 SourceToTargetEnbEutran tlv "3.2.2.123",
        0x92 CsToPsSrvccIndication t "3.2.2.124",
        0x93 CnToMsTransparentInformation tlv "3.2.2.125",
        0x94 SelectedPlmnId fixed(3) "3.2.2.126",
        0x95 LastUsedEutranPlmnId fixed(3) "3.2.2.127",
        0x96 OldLocationAreaIdentification fixed(5) "3.2.2.128",
        0x97 AttachIndicator t "3.2.2.129",
        0x98 SelectedOperator fixed(3) "3.2.2.130",
        0x99 PsRegisteredOperator fixed(3) "3.2.2.131",
        0x9a CsRegisteredOperator fixed(3) "3.2.2.132",
        0xf0 OsmuxSupport t "none: Osmocom",
        0xf1 OsmuxCid tv "none: Osmocom",
        0xf2 ThemwiRtpExtensions tlv "none: Themyscira Wireless",
    }
}

definitions! {
    /// A field element identifier (3GPP TS 48.008 3.2.3), with the clause that defines it.
    /// Field elements are inside the Old BSS to New BSS Information element (3.2.2.58) and
    /// its counterparts, and have their own identifiers apart from two of them.
    pub enum FieldElementId {
        0x01 ExtraInformation tlv "3.2.3.1",
        0x02 CurrentChannelType2 tlv "3.2.3.2",
        0x03 TargetCellRadioInformation tlv "3.2.3.3",
        0x04 GprsSuspendInformation tlv "3.2.3.4",
        0x05 MultiRateConfigurationInformation tlv "3.2.3.5",
        0x06 DualTransferModeInformation tlv "3.2.3.6",
        0x07 InterRatHandoverInfo tlv "3.2.3.7",
        0x08 Cdma2000CapabilityInformation tlv "3.2.3.8",
        0x09 DownlinkCellLoadInformation tlv "3.2.3.9",
        0x0a UplinkCellLoadInformation tlv "3.2.3.10",
        0x0b CellLoadInformationGroup tlv "3.2.3.11",
        0x0c CellLoadInformation tlv "3.2.3.12",
        0x0d PsIndication tlv "3.2.3.13",
        0x0e DtmHandoverCommandIndication tlv "3.2.3.14",
        0x0f IratMeasurementConfiguration tlv "3.2.3.16",
        0x10 SourceCellId tlv "3.2.3.17",
        0x11 IratMeasurementConfigurationExtendedEarfcns tlv "3.2.3.18",
        0x6f VgcsTalkerMode tlv "3.2.2.93",
        0x95 LastUsedEutranPlmnId fixed(3) "3.2.2.127",
        0xfe DRnti tlv "3.2.3.15",
    }
}

/// The formats of the BSSMAP information elements, to parse a message with from the octet
/// after its message type.
///
/// An element with an unassigned identifier ends parsing with an error, as its length can't
/// be known. TS 48.008 3.1.19.3 accepts or rejects such a message on the elements before it,
/// which [`parse_multiple`](crate::gsm::tlv::parse_multiple) keeps.
pub static BSSMAP_ELEMENTS: TlvDefinition = {
    let mut definition = TlvDefinition::new();
    let mut index = 0;
    while index < ElementId::ALL.len() {
        let id = ElementId::ALL[index];
        definition.set(id.code(), id.def());
        index += 1;
    }
    definition
};

/// The formats of the field elements, to parse the value of the Old BSS to New BSS
/// Information element with.
///
/// TS 48.008 3.2.3 gives every field element a length, so that a receiver can skip one it
/// doesn't know (3.1.19.7). An unassigned identifier therefore parses as tag, length and
/// value. Last Used E-UTRAN PLMN ID is the exception: the table in 3.2.2.58 gives it 4
/// octets, which leaves no room for a length.
pub static FIELD_ELEMENTS: TlvDefinition = {
    let mut definition = TlvDefinition::all(TlvType::Tlv);
    let mut index = 0;
    while index < FieldElementId::ALL.len() {
        let id = FieldElementId::ALL[index];
        definition.set(id.code(), id.def());
        index += 1;
    }
    definition
};

// SPDX-License-Identifier: GPL-3.0-or-later

//! The messages of voice group calls (VGCS) and voice broadcast calls (VBS).

use super::builder::{Elements, MessageError, cause_messages, plain_messages};
use super::{
    AoipTransportAddress, AssignmentRequirement, CallIdentifier, Cause, CellIdentifier,
    CellIdentifierListSegment, ChannelType, ChosenChannel, CircuitIdentityCode, DataIdentity,
    ElementId, EncryptionInformation, GroupCallCellStatus, GroupCallError, GroupCallReference,
    MessageType, RequestPriority, SegmentCells, SpeechCodec, SpeechCodecList, TalkerIdentity,
    TalkerPriority, VgcsFeatureFlags, VstkRand,
};
use crate::gsm::auth::Vstk;
use crate::gsm::gsm48::MobileIdentity;
use crate::gsm::gsm48_ie::BcdNumber;

impl Elements {
    fn reference(self, reference: &GroupCallReference) -> Result<Self, MessageError> {
        Ok(self.variable(ElementId::GroupCallReference, Some(reference.encode()?)))
    }

    fn request_priority(self, priority: Option<RequestPriority>) -> Result<Self, MessageError> {
        let value = priority.map(|priority| priority.encode()).transpose()?;
        Ok(self.variable(ElementId::Priority, value.map(|octet| [octet])))
    }

    fn feature_flags(self, flags: Option<VgcsFeatureFlags>) -> Self {
        let value = flags.map(|flags| [flags.encode()]);
        self.variable(ElementId::VgcsFeatureFlags, value)
    }

    fn requirement(self, requirement: Option<AssignmentRequirement>) -> Self {
        let value = requirement.map(|requirement| [requirement.code()]);
        self.fixed(ElementId::AssignmentRequirement, value)
    }

    fn cell(self, cell: Option<CellIdentifier>) -> Self {
        let value = cell.map(|cell| cell.encode());
        self.variable(ElementId::CellIdentifier, value)
    }

    fn segment(self, segment: Option<&CellIdentifierListSegment>) -> Result<Self, MessageError> {
        let value = segment.map(|segment| segment.encode()).transpose()?;
        Ok(self.variable(ElementId::CellIdentifierListSegment, value))
    }

    fn cells(self, id: ElementId, cells: &Option<SegmentCells>) -> Result<Self, MessageError> {
        let value = cells.as_ref().map(SegmentCells::encode).transpose()?;
        Ok(self.variable(id, value))
    }

    fn circuit(self, circuit: Option<CircuitIdentityCode>) -> Self {
        let value = circuit.map(|circuit| circuit.0.to_be_bytes());
        self.fixed(ElementId::CircuitIdentityCode, value)
    }

    fn circuit_pool(self, pool: Option<CircuitPool>) -> Self {
        self.fixed(ElementId::CircuitPool, pool.map(|pool| [pool.0]))
    }

    fn call_identifier(self, call: Option<CallIdentifier>) -> Self {
        self.fixed(ElementId::CallIdentifier, call.map(CallIdentifier::encode))
    }

    fn talker_priority(self, priority: Option<TalkerPriority>) -> Self {
        let value = priority.map(|priority| [priority.code()]);
        self.fixed(ElementId::TalkerPriority, value)
    }

    fn talker(self, talker: Option<&TalkerIdentity>) -> Self {
        self.variable(
            ElementId::TalkerIdentity,
            talker.map(TalkerIdentity::encode),
        )
    }
}

/// The number of a circuit pool (3GPP TS 48.008 3.2.2.45), which says what the circuits in it
/// can carry. 1 to 50 are predefined, and 0x80 to 0x8f are for national or local use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CircuitPool(pub u8);

/// VGCS/VBS SETUP (3GPP TS 48.008 3.2.1.50): the MSC asks the BSS to support a call.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{
///     CallPriority, GroupCallReference, GroupCallService, VgcsFeatureFlags, VgcsVbsSetup,
/// };
///
/// let setup = VgcsVbsSetup {
///     reference: GroupCallReference {
///         reference: 0x1234,
///         service: GroupCallService::Group,
///         acknowledgement: false,
///         priority: CallPriority::None,
///         cipher_key: 0,
///     },
///     priority: None,
///     flags: Some(VgcsFeatureFlags { talker_priority: true, ..VgcsFeatureFlags::default() }),
/// };
/// assert_eq!(
///     setup.encode()?,
///     [0x00, 0x0b, 0x04, 0x37, 0x05, 0x00, 0x02, 0x46, 0x90, 0x00, 0x69, 0x01, 0x01]
/// );
/// # Ok::<(), osmocore_rs::gsm::gsm0808::MessageError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VgcsVbsSetup {
    /// The call.
    pub reference: GroupCallReference,
    /// The priority of the request.
    pub priority: Option<RequestPriority>,
    /// The options the MSC supports.
    pub flags: Option<VgcsFeatureFlags>,
}

impl VgcsVbsSetup {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::VgcsVbsSetup)
            .reference(&self.reference)?
            .request_priority(self.priority)?
            .feature_flags(self.flags)
            .finish()
    }
}

/// VGCS/VBS SETUP ACK (3GPP TS 48.008 3.2.1.51): the BSS supports the call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VgcsVbsSetupAck {
    /// The options the BSS supports, if the [`VgcsVbsSetup`] had flags.
    pub flags: Option<VgcsFeatureFlags>,
}

impl VgcsVbsSetupAck {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::VgcsVbsSetupAck)
            .feature_flags(self.flags)
            .finish()
    }
}

cause_messages! {
    /// VGCS/VBS SETUP REFUSE (3GPP TS 48.008 3.2.1.52): the BSS doesn't support the call.
    VgcsVbsSetupRefuse,
    /// UPLINK RELEASE COMMAND (3GPP TS 48.008 3.2.1.62): the uplink is free.
    UplinkReleaseCommand,
}

plain_messages! {
    /// VGCS/VBS QUEUING INDICATION (3GPP TS 48.008 3.2.1.56): the channel takes a while.
    ///
    /// ```
    /// use osmocore_rs::gsm::gsm0808::VgcsVbsQueuingIndication;
    ///
    /// assert_eq!(VgcsVbsQueuingIndication.encode()?, [0x00, 0x01, 0x1e]);
    /// # Ok::<(), osmocore_rs::gsm::gsm0808::MessageError>(())
    /// ```
    VgcsVbsQueuingIndication,
}

/// VGCS/VBS ASSIGNMENT REQUEST (3GPP TS 48.008 3.2.1.53): the MSC asks for a channel in a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VgcsVbsAssignmentRequest {
    /// The channel.
    pub channel_type: ChannelType,
    /// How soon it's needed.
    pub requirement: AssignmentRequirement,
    /// The cell.
    pub cell: CellIdentifier,
    /// The call.
    pub reference: GroupCallReference,
    /// The priority of the request.
    pub priority: Option<RequestPriority>,
    /// The circuit, for an A interface over TDM.
    pub circuit: Option<CircuitIdentityCode>,
    /// Whether the MSC forbids DTX on the downlink.
    pub forbid_downlink_dtx: Option<bool>,
    /// The algorithms to choose from, and the key. A5/4 can be one of them: this message has no
    /// Kc128 element.
    pub encryption: Option<EncryptionInformation>,
    /// The random number for the keys of a ciphered call.
    pub vstk_rand: Option<VstkRand>,
    /// The short term key of a ciphered call.
    pub vstk: Option<Vstk>,
    /// The first cells of the call's area, if they share an A interface link. The others follow
    /// in a [`VgcsVbsAreaCellInfo`].
    pub area: Option<CellIdentifierListSegment>,
    /// Where the MSC receives RTP, for an A interface over IP.
    pub address: Option<AoipTransportAddress>,
    /// The number of the call, for an A interface over IP.
    pub call_identifier: Option<CallIdentifier>,
    /// The codecs the MSC prefers, for an A interface over IP.
    pub codecs: Option<SpeechCodecList>,
}

impl VgcsVbsAssignmentRequest {
    /// A request with only its mandatory elements.
    pub const fn new(
        channel_type: ChannelType,
        requirement: AssignmentRequirement,
        cell: CellIdentifier,
        reference: GroupCallReference,
    ) -> Self {
        Self {
            channel_type,
            requirement,
            cell,
            reference,
            priority: None,
            circuit: None,
            forbid_downlink_dtx: None,
            encryption: None,
            vstk_rand: None,
            vstk: None,
            area: None,
            address: None,
            call_identifier: None,
            codecs: None,
        }
    }

    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        let encryption = self.encryption.as_ref().map(|value| value.encode());
        Elements::new(MessageType::VgcsVbsAssignmentRequest)
            .variable(ElementId::ChannelType, Some(self.channel_type.encode()?))
            .requirement(Some(self.requirement))
            .cell(Some(self.cell))
            .reference(&self.reference)?
            .request_priority(self.priority)?
            .circuit(self.circuit)
            .fixed(
                ElementId::DownlinkDtxFlag,
                self.forbid_downlink_dtx.map(|forbid| [forbid.into()]),
            )
            .variable(ElementId::EncryptionInformation, encryption.transpose()?)
            .variable(
                ElementId::VstkRandInformation,
                self.vstk_rand.map(VstkRand::encode),
            )
            .variable(
                ElementId::VstkInformation,
                self.vstk.as_ref().map(Vstk::as_bytes),
            )
            .segment(self.area.as_ref())?
            .address(self.address.as_ref())
            .call_identifier(self.call_identifier)
            .codecs(self.codecs.as_ref())?
            .finish()
    }
}

/// VGCS/VBS ASSIGNMENT RESULT (3GPP TS 48.008 3.2.1.54): the BSS gave or took a channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VgcsVbsAssignmentResult {
    /// The kind of channel.
    pub channel_type: ChannelType,
    /// The cell.
    pub cell: CellIdentifier,
    /// The channel, needed if the BSS chose it.
    pub channel: Option<ChosenChannel>,
    /// The circuit, if the BSS chose it.
    pub circuit: Option<CircuitIdentityCode>,
    /// The circuit's pool, if there are several.
    pub circuit_pool: Option<CircuitPool>,
    /// Where the BSS receives RTP, for an A interface over IP.
    pub address: Option<AoipTransportAddress>,
    /// The codec the BSS chose, for an A interface over IP.
    pub codec: Option<SpeechCodec>,
    /// The number of the call, for an A interface over IP.
    pub call_identifier: Option<CallIdentifier>,
}

impl VgcsVbsAssignmentResult {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::VgcsVbsAssignmentResult)
            .variable(ElementId::ChannelType, Some(self.channel_type.encode()?))
            .cell(Some(self.cell))
            .channel(self.channel)
            .circuit(self.circuit)
            .circuit_pool(self.circuit_pool)
            .address(self.address.as_ref())
            .codec(self.codec.as_ref())
            .call_identifier(self.call_identifier)
            .finish()
    }
}

/// VGCS/VBS ASSIGNMENT FAILURE (3GPP TS 48.008 3.2.1.55): the BSS has no channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VgcsVbsAssignmentFailure {
    /// Why.
    pub cause: Cause,
    /// The circuit's pool, if there are several.
    pub circuit_pool: Option<CircuitPool>,
    /// The pools the BSS would like, the best first, if the pool was the problem.
    pub preferred_pools: Option<Vec<CircuitPool>>,
    /// The codecs the BSS supports, for an A interface over IP.
    pub codecs: Option<SpeechCodecList>,
}

impl VgcsVbsAssignmentFailure {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        let pools = self.preferred_pools.as_ref();
        let pools = pools.map(|pools| pools.iter().map(|pool| pool.0).collect::<Vec<_>>());
        Elements::new(MessageType::VgcsVbsAssignmentFailure)
            .cause(self.cause)
            .circuit_pool(self.circuit_pool)
            .variable(ElementId::CircuitPoolList, pools)
            .codecs(self.codecs.as_ref())?
            .finish()
    }
}

/// UPLINK REQUEST (3GPP TS 48.008 3.2.1.57): a mobile station wants to talk.
///
/// The elements are only there if the network supports talker priority.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UplinkRequest {
    /// The priority it asks for.
    pub priority: Option<TalkerPriority>,
    /// The cell it's in.
    pub cell: Option<CellIdentifier>,
    /// Its request, if it came on the group call channel.
    pub message: Option<Vec<u8>>,
    /// Who it is, if the request came on the RACH. The specification has an IMSI, IMEI or
    /// IMEISV here, and no TMSI.
    pub identity: Option<MobileIdentity>,
}

impl UplinkRequest {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::UplinkRequest)
            .talker_priority(self.priority)
            .cell(self.cell)
            .variable(ElementId::Layer3Information, self.message.as_ref())
            .variable(
                ElementId::MobileIdentity,
                self.identity.map(|identity| identity.encode()),
            )
            .finish()
    }
}

/// UPLINK REQUEST ACKNOWLEDGE (3GPP TS 48.008 3.2.1.58): the mobile station may talk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UplinkRequestAcknowledge {
    /// The talker's priority.
    pub priority: Option<TalkerPriority>,
    /// Whether the call is in emergency mode.
    pub emergency: bool,
    /// Who talks.
    pub talker: Option<TalkerIdentity>,
}

impl UplinkRequestAcknowledge {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::UplinkRequestAcknowledge)
            .talker_priority(self.priority)
            .flag(ElementId::EmergencySetIndication, self.emergency)
            .talker(self.talker.as_ref())
            .finish()
    }
}

/// UPLINK REQUEST CONFIRMATION (3GPP TS 48.008 3.2.1.59): the mobile station has the uplink.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UplinkRequestConfirmation {
    /// The cell it's in.
    pub cell: CellIdentifier,
    /// Who talks.
    pub talker: Option<TalkerIdentity>,
    /// Its first layer 3 message on the uplink.
    pub message: Vec<u8>,
}

impl UplinkRequestConfirmation {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::UplinkRequestConfirmation)
            .cell(Some(self.cell))
            .talker(self.talker.as_ref())
            .variable(ElementId::Layer3Information, Some(&self.message))
            .finish()
    }
}

/// UPLINK APPLICATION DATA (3GPP TS 48.008 3.2.1.59a): a layer 3 message with application data
/// from a talker or listener.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UplinkApplicationData {
    /// The cell it came from.
    pub cell: CellIdentifier,
    /// The layer 3 message.
    pub message: Vec<u8>,
    /// Whether the BSS has sent the data to the cells of the call already.
    pub transmitted: bool,
}

impl UplinkApplicationData {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::UplinkApplicationData)
            .cell(Some(self.cell))
            .variable(ElementId::Layer3Information, Some(&self.message))
            .variable(
                ElementId::ApplicationDataInformation,
                Some([self.transmitted.into()]),
            )
            .finish()
    }
}

/// UPLINK RELEASE INDICATION (3GPP TS 48.008 3.2.1.60): the talker stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UplinkReleaseIndication {
    /// Why.
    pub cause: Cause,
    /// The talker's priority.
    pub priority: Option<TalkerPriority>,
}

impl UplinkReleaseIndication {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::UplinkReleaseIndication)
            .cause(self.cause)
            .talker_priority(self.priority)
            .finish()
    }
}

/// The priorities in an [`UplinkRejectCommand`]. Both have the same element identifier, so
/// neither can be sent alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RejectedTalker {
    /// The priority of the mobile station that talks.
    pub current: TalkerPriority,
    /// The priority of the one that may not.
    pub rejected: TalkerPriority,
}

/// UPLINK REJECT COMMAND (3GPP TS 48.008 3.2.1.61): the mobile station may not talk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UplinkRejectCommand {
    /// Why.
    pub cause: Cause,
    /// The priorities, if the network supports talker priority.
    pub priorities: Option<RejectedTalker>,
    /// Who talks.
    pub talker: Option<TalkerIdentity>,
}

impl UplinkRejectCommand {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::UplinkRejectCommand)
            .cause(self.cause)
            .talker_priority(self.priorities.map(|both| both.current))
            .talker_priority(self.priorities.map(|both| both.rejected))
            .talker(self.talker.as_ref())
            .finish()
    }
}

/// UPLINK SEIZED COMMAND (3GPP TS 48.008 3.2.1.63): the uplink is taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UplinkSeizedCommand {
    /// Why.
    pub cause: Cause,
    /// The talker's priority.
    pub priority: Option<TalkerPriority>,
    /// Whether the call is in emergency mode.
    pub emergency: bool,
    /// Who talks.
    pub talker: Option<TalkerIdentity>,
}

impl UplinkSeizedCommand {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::UplinkSeizedCommand)
            .cause(self.cause)
            .talker_priority(self.priority)
            .flag(ElementId::EmergencySetIndication, self.emergency)
            .talker(self.talker.as_ref())
            .finish()
    }
}

/// VGCS ADDITIONAL INFORMATION (3GPP TS 48.008 3.2.1.78): who talks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VgcsAdditionalInformation {
    /// Who talks.
    pub talker: TalkerIdentity,
}

impl VgcsAdditionalInformation {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::VgcsAdditionalInformation)
            .talker(Some(&self.talker))
            .finish()
    }
}

/// VGCS/VBS AREA CELL INFO (3GPP TS 48.008 3.2.1.79): more cells for a
/// [`VgcsVbsAssignmentRequest`].
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{
///     CellIdentifierListSegment, SegmentCells, VgcsVbsAreaCellInfo,
/// };
///
/// let cells = SegmentCells::Lac(vec![0x2342]);
/// let info = VgcsVbsAreaCellInfo {
///     area: CellIdentifierListSegment { last: 1, number: 1, cells },
///     requirement: None,
/// };
/// assert_eq!(info.encode()?, [0x00, 0x07, 0x3c, 0x6d, 0x04, 0x11, 0x05, 0x23, 0x42]);
/// # Ok::<(), osmocore_rs::gsm::gsm0808::MessageError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VgcsVbsAreaCellInfo {
    /// The cells.
    pub area: CellIdentifierListSegment,
    /// How soon they need their channels.
    pub requirement: Option<AssignmentRequirement>,
}

impl VgcsVbsAreaCellInfo {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::VgcsVbsAreaCellInfo)
            .segment(Some(&self.area))?
            .requirement(self.requirement)
            .finish()
    }
}

/// VGCS/VBS ASSIGNMENT STATUS (3GPP TS 48.008 3.2.1.80): what became of the channels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VgcsVbsAssignmentStatus {
    /// For a call whose cells share an A interface link: those whose state changed.
    Cells {
        /// The cells that have the call.
        established: Option<SegmentCells>,
        /// The cells that don't have it yet.
        to_be_established: Option<SegmentCells>,
        /// The cells that released it, since nobody was there.
        released: Option<SegmentCells>,
        /// The cells that can't have it.
        not_established: Option<SegmentCells>,
    },
    /// For any other call: the state of its one cell on this connection.
    Cell(GroupCallCellStatus),
}

impl VgcsVbsAssignmentStatus {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        let message = Elements::new(MessageType::VgcsVbsAssignmentStatus);
        match self {
            Self::Cells {
                established,
                to_be_established,
                released,
                not_established,
            } => message
                .cells(ElementId::CellIdentifierListSegmentEstablished, established)?
                .cells(
                    ElementId::CellIdentifierListSegmentToBeEstablished,
                    to_be_established,
                )?
                .cells(ElementId::CellIdentifierListSegmentReleased, released)?
                .cells(
                    ElementId::CellIdentifierListSegmentNotEstablished,
                    not_established,
                )?,
            Self::Cell(status) => {
                message.variable(ElementId::VgcsVbsCellStatus, Some([status.code()]))
            }
        }
        .finish()
    }
}

/// VGCS SMS (3GPP TS 48.008 3.2.1.81): a short message for the mobile stations in a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VgcsSms {
    /// The RP-DATA message (3GPP TS 24.011), of up to 248 octets.
    pub message: Vec<u8>,
}

impl VgcsSms {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::VgcsSms)
            .variable(ElementId::SmsToVgcs, Some(&self.message))
            .finish()
    }
}

/// NOTIFICATION DATA (3GPP TS 48.008 3.2.1.82): application data for the mobile stations in a
/// call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationData {
    /// The data.
    pub data: [u8; 9],
    /// What it is and who gets it.
    pub identity: DataIdentity,
    /// The number of its sender, of up to 20 digits.
    pub msisdn: Option<BcdNumber>,
}

impl NotificationData {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        let digits = self
            .msisdn
            .as_ref()
            .map_or(0, |msisdn| msisdn.as_str().len());
        if digits > 20 {
            return Err(GroupCallError::MsisdnDigits(digits).into());
        }
        let msisdn = self.msisdn.as_ref().map(|msisdn| {
            let mut value = msisdn.encode(&[]).expect("20 digits fit");
            value.remove(0);
            value
        });
        Elements::new(MessageType::NotificationData)
            .variable(ElementId::ApplicationData, Some(self.data))
            .variable(ElementId::DataIdentity, Some([self.identity.encode()?]))
            .variable(ElementId::Msisdn, msisdn)
            .finish()
    }
}

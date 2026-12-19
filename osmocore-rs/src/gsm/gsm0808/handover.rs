// SPDX-License-Identifier: GPL-3.0-or-later

//! The messages that move a connection to another cell.

use super::builder::{Elements, MessageError, cause_messages, plain_messages};
use super::{
    AoipTransportAddress, CallIdentifier, Cause, CellIdentifier, CellIdentifierList, ChannelType,
    ChosenChannel, ChosenEncryptionAlgorithm, CurrentChannelType1, CurrentChannelType2, ElementId,
    EncryptionInformation, FIELD_ELEMENTS, FieldElementId, LclsBssStatus, MessageType,
    PermittedSpeech, SpeechCodec, SpeechCodecList,
};
use crate::gsm::auth::Kc128;
use crate::gsm::gsm48::{Imsi, MobileIdentity};
use crate::gsm::gsm23003::Plmn;
use crate::gsm::gsm29205::GlobalCallReference;
use crate::gsm::tlv::{TlvError, parse};

/// The flags of an Extra Information field element (3GPP TS 48.008 3.2.3.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ExtraInformation {
    /// Whether the old BSS recommends that the handover may pre-empt another connection.
    pub preemption: bool,
    /// Whether the handover interrupted a location procedure.
    pub location: bool,
    /// Whether the mobile station does **not** support handover to UMTS.
    pub no_umts_handover: bool,
}

impl ExtraInformation {
    /// The field element's octet.
    pub const fn encode(self) -> u8 {
        self.preemption as u8 | (self.location as u8) << 1 | (self.no_umts_handover as u8) << 2
    }

    /// Reads the octet, whose other bits are spare.
    pub const fn decode(octet: u8) -> Self {
        Self {
            preemption: octet & 1 != 0,
            location: octet & 2 != 0,
            no_umts_handover: octet & 4 != 0,
        }
    }
}

/// The value of an Old BSS to New BSS Information element (3GPP TS 48.008 3.2.2.58), which an
/// MSC passes on unchanged. It has the field elements that libosmocore can send.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{ExtraInformation, OldBssToNewBssInformation};
///
/// let information = OldBssToNewBssInformation {
///     extra: Some(ExtraInformation { location: true, ..ExtraInformation::default() }),
///     ..OldBssToNewBssInformation::default()
/// };
/// assert_eq!(information.encode(), [0x01, 0x01, 0x02]);
/// assert_eq!(OldBssToNewBssInformation::decode(&[0x01, 0x01, 0x02]), Ok(information));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OldBssToNewBssInformation {
    /// Flags.
    pub extra: Option<ExtraInformation>,
    /// The channel the mobile station has.
    pub current_channel: Option<CurrentChannelType2>,
    /// The LTE network the mobile station came from, to which it can go back.
    pub last_used_eutran_plmn: Option<Plmn>,
}

impl OldBssToNewBssInformation {
    /// The element's value.
    pub fn encode(&self) -> Vec<u8> {
        let mut value = Vec::new();
        if let Some(extra) = self.extra {
            value.extend([FieldElementId::ExtraInformation.code(), 1, extra.encode()]);
        }
        if let Some(channel) = self.current_channel {
            value.extend([FieldElementId::CurrentChannelType2.code(), 2]);
            value.extend(channel.0);
        }
        if let Some(plmn) = &self.last_used_eutran_plmn {
            value.push(FieldElementId::LastUsedEutranPlmnId.code());
            value.extend(plmn.to_bcd());
        }
        value
    }

    /// Reads an element's value. It ignores other field elements, and one that's too short or
    /// has an invalid PLMN counts as missing. On an error, ignore the element but not the
    /// message it's in.
    pub fn decode(value: &[u8]) -> Result<Self, TlvError> {
        let (elements, _) = parse(&FIELD_ELEMENTS, value, [None, None])?;
        let get = |id: FieldElementId| elements.get(id.code());
        Ok(Self {
            extra: get(FieldElementId::ExtraInformation)
                .and_then(|value| value.first())
                .map(|octet| ExtraInformation::decode(*octet)),
            current_channel: get(FieldElementId::CurrentChannelType2)
                .and_then(|value| value.first_chunk())
                .map(|octets| CurrentChannelType2(*octets)),
            last_used_eutran_plmn: get(FieldElementId::LastUsedEutranPlmnId)
                .and_then(|value| value.first_chunk())
                .and_then(|bcd| Plmn::from_bcd(bcd).ok()),
        })
    }
}

/// HANDOVER REQUIRED (3GPP TS 48.008 3.2.1.9): the old BSS wants to hand a connection over.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{CauseCode, CellIdentifierList, HandoverRequired};
///
/// let required = HandoverRequired {
///     cause: CauseCode::BetterCell.into(),
///     cells: CellIdentifierList::Lac(vec![0x2342]),
///     current_channel: None,
///     speech_version: None,
///     old_bss_to_new_bss: None,
/// };
/// assert_eq!(
///     required.encode()?,
///     [0x00, 0x09, 0x11, 0x04, 0x01, 0x0c, 0x1a, 0x03, 0x05, 0x23, 0x42]
/// );
/// # Ok::<(), osmocore_rs::gsm::gsm0808::MessageError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoverRequired {
    /// Why.
    pub cause: Cause,
    /// The cells to hand over to, the best first.
    pub cells: CellIdentifierList,
    /// The channel the mobile station has. It should always be there.
    pub current_channel: Option<CurrentChannelType1>,
    /// The speech version in use, for a speech channel.
    pub speech_version: Option<PermittedSpeech>,
    /// What the new BSS should know.
    pub old_bss_to_new_bss: Option<OldBssToNewBssInformation>,
}

impl HandoverRequired {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::HandoverRequired)
            .cause(self.cause)
            .variable(ElementId::CellIdentifierList, Some(self.cells.encode()?))
            .fixed(
                ElementId::CurrentChannelType1,
                self.current_channel.map(|channel| [channel.0]),
            )
            .speech_version(self.speech_version)
            .variable(
                ElementId::OldBssToNewBssInformation,
                self.old_bss_to_new_bss.map(|value| value.encode()),
            )
            .finish()
    }
}

cause_messages! {
    /// HANDOVER REQUIRED REJECT (3GPP TS 48.008 3.2.1.37): a [`HandoverRequired`] didn't lead
    /// to a handover.
    HandoverRequiredReject,
}

/// The classmark that a [`HandoverRequest`] must have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandoverClassmark {
    /// The octet of the Mobile Station Classmark 1.
    One(u8),
    /// The value of the Mobile Station Classmark 2, of 2 or 3 octets. Use this if it's known.
    Two(Vec<u8>),
}

/// HANDOVER REQUEST (3GPP TS 48.008 3.2.1.8): the MSC asks the new BSS for a channel.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{
///     CellIdentifier, ChannelType, EncryptionInformation, HandoverClassmark, HandoverRequest,
///     PermittedAlgorithms, SignallingChannelRate,
/// };
///
/// let request = HandoverRequest::new(
///     ChannelType::Signalling(SignallingChannelRate::Any),
///     EncryptionInformation { permitted: PermittedAlgorithms(1), key: None },
///     HandoverClassmark::One(0x33),
///     CellIdentifier::Ci(1),
///     CellIdentifier::Ci(2),
/// );
/// assert_eq!(
///     request.encode()?,
///     [
///         0x00, 0x15, 0x10, 0x0b, 0x03, 0x03, 0x00, 0x00, 0x0a, 0x01, 0x01, 0x1d, 0x33, 0x05,
///         0x03, 0x02, 0x00, 0x01, 0x05, 0x03, 0x02, 0x00, 0x02,
///     ]
/// );
/// # Ok::<(), osmocore_rs::gsm::gsm0808::MessageError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoverRequest {
    /// The channel.
    pub channel_type: ChannelType,
    /// The algorithms to choose from, and the key.
    pub encryption: EncryptionInformation,
    /// What the mobile station can do.
    pub classmark: HandoverClassmark,
    /// The cell the mobile station is in.
    pub serving: CellIdentifier,
    /// The cell to hand over to.
    pub target: CellIdentifier,
    /// The cause of the [`HandoverRequired`]. It should always be there.
    pub cause: Option<Cause>,
    /// The value of the Mobile Station Classmark 3, of 1 to 32 octets.
    pub classmark3: Option<Vec<u8>>,
    /// The channel the mobile station has.
    pub current_channel: Option<CurrentChannelType1>,
    /// The speech version in use.
    pub speech_version: Option<PermittedSpeech>,
    /// The encryption algorithm in use.
    pub algorithm: Option<ChosenEncryptionAlgorithm>,
    /// The value of the Old BSS to New BSS Information, as it came in the
    /// [`HandoverRequired`]. [`OldBssToNewBssInformation::encode`] gives one, too.
    pub old_bss_to_new_bss: Option<Vec<u8>>,
    /// The subscriber.
    pub imsi: Option<Imsi>,
    /// Where the MSC receives RTP, for an A interface over IP.
    pub address: Option<AoipTransportAddress>,
    /// The codecs the MSC prefers, for an A interface over IP.
    pub codecs: Option<SpeechCodecList>,
    /// The number of the call, for an A interface over IP.
    pub call_identifier: Option<CallIdentifier>,
    /// The key for A5/4, needed if that is permitted.
    pub kc128: Option<Kc128>,
    /// The call, for local switching.
    pub global_call_reference: Option<GlobalCallReference>,
}

impl HandoverRequest {
    /// A request with only its mandatory elements.
    pub const fn new(
        channel_type: ChannelType,
        encryption: EncryptionInformation,
        classmark: HandoverClassmark,
        serving: CellIdentifier,
        target: CellIdentifier,
    ) -> Self {
        Self {
            channel_type,
            encryption,
            classmark,
            serving,
            target,
            cause: None,
            classmark3: None,
            current_channel: None,
            speech_version: None,
            algorithm: None,
            old_bss_to_new_bss: None,
            imsi: None,
            address: None,
            codecs: None,
            call_identifier: None,
            kc128: None,
            global_call_reference: None,
        }
    }

    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        let message = Elements::new(MessageType::HandoverRequest)
            .variable(ElementId::ChannelType, Some(self.channel_type.encode()?))
            .encryption(&self.encryption, self.kc128.as_ref())?;
        match &self.classmark {
            HandoverClassmark::One(octet) => {
                message.fixed(ElementId::ClassmarkInformationType1, Some([*octet]))
            }
            HandoverClassmark::Two(value) => message.classmark2(value)?,
        }
        .variable(ElementId::CellIdentifier, Some(self.serving.encode()))
        .variable(ElementId::CellIdentifier, Some(self.target.encode()))
        .variable(ElementId::Cause, self.cause.map(|cause| cause.encode()))
        .classmark3(self.classmark3.as_deref())?
        .fixed(
            ElementId::CurrentChannelType1,
            self.current_channel.map(|channel| [channel.0]),
        )
        .speech_version(self.speech_version)
        .algorithm(self.algorithm)
        .variable(
            ElementId::OldBssToNewBssInformation,
            self.old_bss_to_new_bss.as_ref(),
        )
        .variable(
            ElementId::Imsi,
            self.imsi.map(|imsi| MobileIdentity::Imsi(imsi).encode()),
        )
        .address(self.address.as_ref())
        .codecs(self.codecs.as_ref())?
        .fixed(
            ElementId::CallIdentifier,
            self.call_identifier.map(CallIdentifier::encode),
        )
        .kc128(self.kc128.as_ref())
        .variable(
            ElementId::GlobalCallReference,
            self.global_call_reference.map(|call| call.encode()),
        )
        .finish()
    }
}

/// HANDOVER REQUEST ACKNOWLEDGE (3GPP TS 48.008 3.2.1.10): the new BSS has a channel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HandoverRequestAcknowledge {
    /// The whole RR HANDOVER COMMAND (3GPP TS 44.018) for the mobile station.
    pub message: Vec<u8>,
    /// The channel.
    pub channel: Option<ChosenChannel>,
    /// The encryption algorithm.
    pub algorithm: Option<ChosenEncryptionAlgorithm>,
    /// The speech version.
    pub speech_version: Option<PermittedSpeech>,
    /// Where the BSS receives RTP, for an A interface over IP.
    pub address: Option<AoipTransportAddress>,
    /// The codecs the BSS supports, for an A interface over IP.
    pub codecs: Option<SpeechCodecList>,
    /// The codec the BSS chose, for an A interface over IP.
    pub codec: Option<SpeechCodec>,
}

impl HandoverRequestAcknowledge {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::HandoverRequestAcknowledge)
            .variable(ElementId::Layer3Information, Some(&self.message))
            .channel(self.channel)
            .algorithm(self.algorithm)
            .speech_version(self.speech_version)
            .address(self.address.as_ref())
            .codecs(self.codecs.as_ref())?
            .codec(self.codec.as_ref())
            .finish()
    }
}

/// HANDOVER COMMAND (3GPP TS 48.008 3.2.1.11): the MSC has the old BSS send the mobile
/// station to the new one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HandoverCommand {
    /// The whole RR HANDOVER COMMAND, from the [`HandoverRequestAcknowledge`].
    pub message: Vec<u8>,
    /// The new cell.
    pub cell: Option<CellIdentifier>,
    /// The value of the New BSS to Old BSS Information (3GPP TS 48.008 3.2.2.80), as it came
    /// from the new BSS.
    pub new_bss_to_old_bss: Option<Vec<u8>>,
}

impl HandoverCommand {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::HandoverCommand)
            .variable(ElementId::Layer3Information, Some(&self.message))
            .variable(
                ElementId::CellIdentifier,
                self.cell.as_ref().map(CellIdentifier::encode),
            )
            .variable(
                ElementId::NewBssToOldBssInformation,
                self.new_bss_to_old_bss.as_ref(),
            )
            .finish()
    }
}

plain_messages! {
    /// HANDOVER DETECT (3GPP TS 48.008 3.2.1.40): the mobile station has reached the new BSS.
    HandoverDetect,
    /// HANDOVER SUCCEEDED (3GPP TS 48.008 3.2.1.13): the MSC tells the old BSS that the mobile
    /// station has reached the new one.
    HandoverSucceeded,
}

/// HANDOVER COMPLETE (3GPP TS 48.008 3.2.1.12): the mobile station uses the new channel. Only
/// the RR cause is for a handover between BSSs. The other elements are for one within a BSS
/// that the MSC commanded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HandoverComplete {
    /// The RR cause of the mobile station's HANDOVER COMPLETE (3GPP TS 44.018).
    pub rr_cause: Option<u8>,
    /// The codec the BSS chose.
    pub codec: Option<SpeechCodec>,
    /// The codecs the BSS supports.
    pub codecs: Option<SpeechCodecList>,
    /// The encryption algorithm, if the BSS changed it.
    pub algorithm: Option<ChosenEncryptionAlgorithm>,
    /// The channel.
    pub channel: Option<ChosenChannel>,
    /// Whether the call is switched locally.
    pub lcls_status: Option<LclsBssStatus>,
}

impl HandoverComplete {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::HandoverComplete)
            .rr_cause(self.rr_cause)
            .codec(self.codec.as_ref())
            .codecs(self.codecs.as_ref())?
            .algorithm(self.algorithm)
            .channel(self.channel)
            .lcls_status(self.lcls_status)
            .finish()
    }
}

/// HANDOVER FAILURE (3GPP TS 48.008 3.2.1.16): the new BSS couldn't take the connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoverFailure {
    /// Why.
    pub cause: Cause,
    /// The RR cause of the mobile station's HANDOVER FAILURE (3GPP TS 44.018).
    pub rr_cause: Option<u8>,
    /// The codecs the BSS supports, for an A interface over IP.
    pub codecs: Option<SpeechCodecList>,
}

impl HandoverFailure {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::HandoverFailure)
            .cause(self.cause)
            .rr_cause(self.rr_cause)
            .codecs(self.codecs.as_ref())?
            .finish()
    }
}

/// HANDOVER PERFORMED (3GPP TS 48.008 3.2.1.25): the BSS has moved the connection by itself.
/// Elements other than the cell say what changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoverPerformed {
    /// Why.
    pub cause: Cause,
    /// The new cell.
    pub cell: CellIdentifier,
    /// The channel.
    pub channel: Option<ChosenChannel>,
    /// The encryption algorithm.
    pub algorithm: Option<ChosenEncryptionAlgorithm>,
    /// The speech version.
    pub speech_version: Option<PermittedSpeech>,
    /// The codec the BSS chose, for an A interface over IP.
    pub codec: Option<SpeechCodec>,
    /// Whether the call is switched locally.
    pub lcls_status: Option<LclsBssStatus>,
}

impl HandoverPerformed {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::HandoverPerformed)
            .cause(self.cause)
            .variable(ElementId::CellIdentifier, Some(self.cell.encode()))
            .channel(self.channel)
            .algorithm(self.algorithm)
            .speech_version(self.speech_version)
            .codec(self.codec.as_ref())
            .lcls_status(self.lcls_status)
            .finish()
    }
}

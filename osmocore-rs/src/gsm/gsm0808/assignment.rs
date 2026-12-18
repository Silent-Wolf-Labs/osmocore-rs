// SPDX-License-Identifier: GPL-3.0-or-later

//! The messages that give a connection a traffic channel.

use super::builder::{Elements, MessageError};
use super::{
    AoipTransportAddress, CallIdentifier, Cause, ChannelType, ChosenChannel,
    ChosenEncryptionAlgorithm, ElementId, Lcls, LclsBssStatus, MessageType, PermittedSpeech,
    SpeechCodec, SpeechCodecList,
};
use crate::gsm::auth::Kc128;

/// The value of a Circuit Identity Code element (3GPP TS 48.008 3.2.2.2): the circuit of a
/// call on an A interface over TDM.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CircuitIdentityCode(pub u16);

impl CircuitIdentityCode {
    /// The circuit in this timeslot of a 2048 kbit/s multiplex, or `None` if the multiplex is
    /// over 2047 or the timeslot over 31.
    pub const fn new(multiplex: u16, timeslot: u8) -> Option<Self> {
        if multiplex < 1 << 11 && timeslot < 1 << 5 {
            Some(Self(multiplex << 5 | timeslot as u16))
        } else {
            None
        }
    }

    /// The multiplex, of 2048 kbit/s.
    pub const fn multiplex(self) -> u16 {
        self.0 >> 5
    }

    /// The timeslot in it.
    pub const fn timeslot(self) -> u8 {
        (self.0 & 0x1f) as u8
    }
}

/// ASSIGNMENT REQUEST (3GPP TS 48.008 3.2.1.1): the MSC asks for a channel.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{
///     AssignmentRequest, ChannelType, CircuitIdentityCode, PermittedSpeech, SpeechChannelRate,
/// };
///
/// let request = AssignmentRequest {
///     circuit: CircuitIdentityCode::new(0, 4),
///     ..AssignmentRequest::new(ChannelType::Speech {
///         rate: SpeechChannelRate::HalfPreferred,
///         versions: vec![PermittedSpeech::Fr3, PermittedSpeech::Hr3],
///         ctm: false,
///     })
/// };
/// assert_eq!(
///     request.encode()?,
///     [0x00, 0x0a, 0x01, 0x0b, 0x04, 0x01, 0x0b, 0xa1, 0x25, 0x01, 0x00, 0x04]
/// );
/// # Ok::<(), osmocore_rs::gsm::gsm0808::MessageError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssignmentRequest {
    /// The channel.
    pub channel_type: ChannelType,
    /// The circuit, for an A interface over TDM.
    pub circuit: Option<CircuitIdentityCode>,
    /// Where the MSC receives RTP, for an A interface over IP.
    pub address: Option<AoipTransportAddress>,
    /// The codecs the MSC prefers, for an A interface over IP.
    pub codecs: Option<SpeechCodecList>,
    /// The number of the call, for an A interface over IP.
    pub call_identifier: Option<CallIdentifier>,
    /// The key for A5/4.
    pub kc128: Option<Kc128>,
    /// The elements for local switching.
    pub lcls: Lcls,
}

impl AssignmentRequest {
    /// A request with only its mandatory element.
    pub const fn new(channel_type: ChannelType) -> Self {
        Self {
            channel_type,
            circuit: None,
            address: None,
            codecs: None,
            call_identifier: None,
            kc128: None,
            lcls: Lcls {
                global_call_reference: None,
                configuration: None,
                control: None,
                correlation_not_needed: false,
            },
        }
    }

    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::AssignmentRequest)
            .variable(ElementId::ChannelType, Some(self.channel_type.encode()?))
            .fixed(
                ElementId::CircuitIdentityCode,
                self.circuit.map(|circuit| circuit.0.to_be_bytes()),
            )
            .address(self.address.as_ref())
            .codecs(self.codecs.as_ref())?
            .fixed(
                ElementId::CallIdentifier,
                self.call_identifier.map(CallIdentifier::encode),
            )
            .kc128(self.kc128.as_ref())
            .encoded(&self.lcls.encode())
            .finish()
    }
}

/// ASSIGNMENT COMPLETE (3GPP TS 48.008 3.2.1.2): the BSS has allocated a channel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssignmentComplete {
    /// The RR cause of the mobile station's ASSIGNMENT COMPLETE (3GPP TS 44.018).
    pub rr_cause: Option<u8>,
    /// The channel.
    pub channel: Option<ChosenChannel>,
    /// The encryption algorithm.
    pub algorithm: Option<ChosenEncryptionAlgorithm>,
    /// The speech version.
    pub speech_version: Option<PermittedSpeech>,
    /// Where the BSS receives RTP, for an A interface over IP.
    pub address: Option<AoipTransportAddress>,
    /// The codec the BSS chose, for an A interface over IP.
    pub codec: Option<SpeechCodec>,
    /// The codecs the BSS supports, for an A interface over IP.
    pub codecs: Option<SpeechCodecList>,
    /// Whether the call is switched locally.
    pub lcls_status: Option<LclsBssStatus>,
}

impl AssignmentComplete {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::AssignmentComplete)
            .fixed(ElementId::RrCause, self.rr_cause.map(|cause| [cause]))
            .fixed(
                ElementId::ChosenChannel,
                self.channel.map(|channel| [channel.0]),
            )
            .fixed(
                ElementId::ChosenEncryptionAlgorithm,
                self.algorithm.map(|algorithm| [algorithm.code()]),
            )
            .fixed(
                ElementId::SpeechVersion,
                self.speech_version.map(|version| [version.code()]),
            )
            .address(self.address.as_ref())
            .variable(
                ElementId::SpeechCodec,
                self.codec.as_ref().map(SpeechCodec::encode),
            )
            .codecs(self.codecs.as_ref())?
            .fixed(
                ElementId::LclsBssStatus,
                self.lcls_status.map(|status| [status.code()]),
            )
            .finish()
    }
}

/// ASSIGNMENT FAILURE (3GPP TS 48.008 3.2.1.3): the BSS couldn't allocate a channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssignmentFailure {
    /// Why.
    pub cause: Cause,
    /// The RR cause of the mobile station's ASSIGNMENT FAILURE (3GPP TS 44.018).
    pub rr_cause: Option<u8>,
    /// The codecs the BSS supports, for an A interface over IP.
    pub codecs: Option<SpeechCodecList>,
}

impl AssignmentFailure {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::AssignmentFailure)
            .cause(self.cause)
            .fixed(ElementId::RrCause, self.rr_cause.map(|cause| [cause]))
            .codecs(self.codecs.as_ref())?
            .finish()
    }
}

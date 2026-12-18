// SPDX-License-Identifier: GPL-3.0-or-later

//! The messages that set up, change and end a connection, and those that find a subscriber.

use super::builder::{Elements, MessageError};
use super::{
    Cause, CellIdentifier, CellIdentifierList, ChosenEncryptionAlgorithm, Dlci, ElementId,
    EncryptionInformation, LclsBssStatus, LclsConfiguration, LclsConnectionStatusControl,
    MessageType, SpeechCodecList,
};
use crate::gsm::auth::Kc128;
use crate::gsm::gsm48::{Imsi, MobileIdentity};
use crate::gsm::gsm23003::Plmn;

codes! {
    /// The channel that the transaction behind a [`Paging`] needs (3GPP TS 48.008 3.2.2.36).
    pub enum ChannelNeeded {
        0x00 Any = "any channel",
        0x01 Sdcch = "SDCCH",
        0x02 FullRate = "TCH/F",
        0x03 FullOrHalfRate = "TCH/F or TCH/H",
    }
}

/// COMPLETE LAYER 3 INFORMATION (3GPP TS 48.008 3.2.1.32): the first message of a mobile
/// station, with the cell it came from. It opens a connection.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{CellIdentifier, CompleteLayer3Information};
///
/// let message = CompleteLayer3Information {
///     cell: CellIdentifier::Lac(0x1234),
///     message: vec![0x05, 0x24],
///     codecs: None,
/// };
/// assert_eq!(
///     message.encode()?,
///     [0x00, 0x0a, 0x57, 0x05, 0x03, 0x05, 0x12, 0x34, 0x17, 0x02, 0x05, 0x24]
/// );
/// # Ok::<(), osmocore_rs::gsm::gsm0808::MessageError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompleteLayer3Information {
    /// The cell.
    pub cell: CellIdentifier,
    /// The whole layer 3 message.
    pub message: Vec<u8>,
    /// The codecs the BSS supports in this cell, for an A interface over IP.
    pub codecs: Option<SpeechCodecList>,
}

impl CompleteLayer3Information {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::CompleteLayer3Information)
            .variable(ElementId::CellIdentifier, Some(self.cell.encode()))
            .variable(ElementId::Layer3Information, Some(&self.message))
            .codecs(self.codecs.as_ref())?
            .finish()
    }
}

/// Defines messages that have only a cause.
macro_rules! cause_messages {
    ($($(#[$meta:meta])* $name:ident,)*) => {$(
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name {
            /// Why.
            pub cause: Cause,
        }

        impl $name {
            /// The message with its BSSAP header.
            pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
                Elements::new(MessageType::$name).cause(self.cause).finish()
            }
        }
    )*};
}

cause_messages! {
    /// RESET (3GPP TS 48.008 3.2.1.23): the sender has lost its state. libosmocore always
    /// sends [`EquipmentFailure`](super::CauseCode::EquipmentFailure).
    Reset,
    /// CLEAR REQUEST (3GPP TS 48.008 3.2.1.20): the BSS wants to release the channel.
    ClearRequest,
    /// CIPHER MODE REJECT (3GPP TS 48.008 3.2.1.48): the BSS can't cipher as asked.
    CipherModeReject,
}

/// Defines messages without elements.
macro_rules! plain_messages {
    ($($(#[$meta:meta])* $name:ident,)*) => {$(
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $name;

        impl $name {
            /// The message with its BSSAP header.
            pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
                Elements::new(MessageType::$name).finish()
            }
        }
    )*};
}

plain_messages! {
    /// RESET ACKNOWLEDGE (3GPP TS 48.008 3.2.1.24). It has no A-Interface Selector, so it
    /// answers only a RESET without one.
    ResetAcknowledge,
    /// CLEAR COMPLETE (3GPP TS 48.008 3.2.1.22): the channel is released.
    ClearComplete,
    /// CLASSMARK REQUEST (3GPP TS 48.008 3.2.1.46): the MSC wants a [`ClassmarkUpdate`].
    ClassmarkRequest,
}

/// CLEAR COMMAND (3GPP TS 48.008 3.2.1.21): the MSC releases the channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearCommand {
    /// Why.
    pub cause: Cause,
    /// Whether the connection was for a fallback from LTE (CSFB), to which the mobile
    /// station should go back.
    pub csfb: bool,
}

impl ClearCommand {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::ClearCommand)
            .cause(self.cause)
            .flag(ElementId::CsfbIndication, self.csfb)
            .finish()
    }
}

/// CIPHER MODE COMMAND (3GPP TS 48.008 3.2.1.30): the MSC has the BSS start ciphering.
///
/// ```
/// use osmocore_rs::gsm::auth::Kc;
/// use osmocore_rs::gsm::gsm0808::{
///     ChosenEncryptionAlgorithm, CipherModeCommand, EncryptionInformation,
/// };
///
/// let command = CipherModeCommand {
///     encryption: EncryptionInformation {
///         permitted: [ChosenEncryptionAlgorithm::A5_3].into_iter().collect(),
///         key: Some(Kc::new([1, 2, 3, 4, 5, 6, 7, 8])),
///     },
///     imeisv: Some(true),
///     kc128: None,
/// };
/// assert_eq!(
///     command.encode()?,
///     [0x00, 0x0e, 0x53, 0x0a, 0x09, 0x08, 1, 2, 3, 4, 5, 6, 7, 8, 0x23, 0x01]
/// );
/// # Ok::<(), osmocore_rs::gsm::gsm0808::MessageError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CipherModeCommand {
    /// The algorithms to choose from, and the key.
    pub encryption: EncryptionInformation,
    /// The Cipher Response Mode: whether the mobile station is to send its IMEISV.
    pub imeisv: Option<bool>,
    /// The key for A5/4, needed if that is permitted.
    pub kc128: Option<Kc128>,
}

impl CipherModeCommand {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        let a5_4 = ChosenEncryptionAlgorithm::A5_4;
        if self.encryption.permitted.contains(a5_4) && self.kc128.is_none() {
            return Err(MessageError::MissingKc128);
        }
        let encryption = self.encryption.encode()?;
        Elements::new(MessageType::CipherModeCommand)
            .variable(ElementId::EncryptionInformation, Some(encryption))
            .fixed(
                ElementId::CipherResponseMode,
                self.imeisv.map(|imeisv| [u8::from(imeisv)]),
            )
            .kc128(self.kc128.as_ref())
            .finish()
    }
}

/// CIPHER MODE COMPLETE (3GPP TS 48.008 3.2.1.31): the BSS ciphers now.
///
/// libosmocore puts the whole CIPHERING MODE COMPLETE into the Layer 3 Message Contents,
/// and osmo-msc expects that. The specification leaves out the first two octets. To talk to
/// osmo-msc, put the whole message into [`layer3_contents`](Self::layer3_contents).
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{ChosenEncryptionAlgorithm, CipherModeComplete};
///
/// // A CIPHERING MODE COMPLETE with a Mobile Equipment Identity.
/// let received = [0x06, 0x32, 0x17, 0x01, 0xf0];
/// let complete = CipherModeComplete {
///     layer3_contents: CipherModeComplete::contents_of(&received),
///     algorithm: Some(ChosenEncryptionAlgorithm::A5_3),
/// };
/// assert_eq!(
///     complete.encode()?,
///     [0x00, 0x08, 0x55, 0x20, 0x03, 0x17, 0x01, 0xf0, 0x2c, 0x04]
/// );
/// # Ok::<(), osmocore_rs::gsm::gsm0808::MessageError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CipherModeComplete {
    /// The mobile station's CIPHERING MODE COMPLETE from its third octet, if it has one.
    pub layer3_contents: Option<Vec<u8>>,
    /// The algorithm, if the BSS chose it.
    pub algorithm: Option<ChosenEncryptionAlgorithm>,
}

impl CipherModeComplete {
    /// What [`layer3_contents`](Self::layer3_contents) is for this layer 3 message: its octets
    /// from the third, or `None` if there are none (3GPP TS 48.008 3.1.14.1).
    pub fn contents_of(message: &[u8]) -> Option<Vec<u8>> {
        message
            .get(2..)
            .filter(|contents| !contents.is_empty())
            .map(<[u8]>::to_vec)
    }

    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::CipherModeComplete)
            .variable(
                ElementId::Layer3MessageContents,
                self.layer3_contents.as_ref(),
            )
            .fixed(
                ElementId::ChosenEncryptionAlgorithm,
                self.algorithm.map(|algorithm| [algorithm.code()]),
            )
            .finish()
    }
}

/// CLASSMARK UPDATE (3GPP TS 48.008 3.2.1.29): what a mobile station can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassmarkUpdate {
    /// The value of the Mobile Station Classmark 2, of 2 or 3 octets.
    pub classmark2: Vec<u8>,
    /// The value of the Mobile Station Classmark 3, of 1 to 32 octets.
    pub classmark3: Option<Vec<u8>>,
}

impl ClassmarkUpdate {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        if !(2..=3).contains(&self.classmark2.len()) {
            return Err(MessageError::Classmark2Length(self.classmark2.len()));
        }
        if let Some(classmark3) = &self.classmark3
            && !(1..=32).contains(&classmark3.len())
        {
            return Err(MessageError::Classmark3Length(classmark3.len()));
        }
        Elements::new(MessageType::ClassmarkUpdate)
            .variable(ElementId::ClassmarkInformationType2, Some(&self.classmark2))
            .variable(
                ElementId::ClassmarkInformationType3,
                self.classmark3.as_ref(),
            )
            .finish()
    }
}

/// SAPI "n" REJECT (3GPP TS 48.008 3.2.1.34): the BSS couldn't deliver a
/// [`Dtap`](super::Dtap) message on a link other than SAPI 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SapiNReject {
    /// The link of the message.
    pub dlci: Dlci,
    /// Why.
    pub cause: Cause,
}

impl SapiNReject {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::SapiNReject)
            .fixed(ElementId::Dlci, Some([self.dlci.0]))
            .cause(self.cause)
            .finish()
    }
}

/// LCLS-CONNECT-CONTROL (3GPP TS 48.008 3.2.1.91): the MSC changes how a call is switched
/// locally. At least one of the elements must be there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LclsConnectControl {
    /// How to connect the call once it's switched locally.
    pub configuration: Option<LclsConfiguration>,
    /// Whether to switch it.
    pub control: Option<LclsConnectionStatusControl>,
}

impl LclsConnectControl {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        if self.configuration.is_none() && self.control.is_none() {
            return Err(MessageError::NoElement);
        }
        Elements::new(MessageType::LclsConnectControl)
            .fixed(
                ElementId::LclsConfiguration,
                self.configuration.map(|value| [value.code()]),
            )
            .fixed(
                ElementId::LclsConnectionStatusControl,
                self.control.map(|value| [value.code()]),
            )
            .finish()
    }
}

/// LCLS-CONNECT-CONTROL-ACK (3GPP TS 48.008 3.2.1.92): the BSS answers a
/// [`LclsConnectControl`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LclsConnectControlAck {
    /// Whether the call is switched locally now.
    pub status: LclsBssStatus,
}

impl LclsConnectControlAck {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::LclsConnectControlAck)
            .fixed(ElementId::LclsBssStatus, Some([self.status.code()]))
            .finish()
    }
}

/// LCLS-NOTIFICATION (3GPP TS 48.008 3.2.1.93). It has one of two elements, never both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LclsNotification {
    /// Whether the call is switched locally has changed.
    Status(LclsBssStatus),
    /// The BSS asks to end local switching.
    BreakRequest,
}

impl LclsNotification {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        let message = Elements::new(MessageType::LclsNotification);
        match self {
            Self::Status(status) => message.fixed(ElementId::LclsBssStatus, Some([status.code()])),
            Self::BreakRequest => message.flag(ElementId::LclsBreakRequest, true),
        }
        .finish()
    }
}

/// PAGING (3GPP TS 48.008 3.2.1.19): the MSC looks for a subscriber.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{CellIdentifierList, Paging};
///
/// let paging = Paging {
///     imsi: "001010123456789".parse()?,
///     tmsi: Some(0x12345678),
///     cells: CellIdentifierList::Lac(vec![0x2342]),
///     channel_needed: None,
/// };
/// assert_eq!(
///     paging.encode()?,
///     [
///         0x00, 0x16, 0x52, 0x08, 0x08, 0x09, 0x10, 0x10, 0x10, 0x32, 0x54, 0x76, 0x98, 0x09,
///         0x04, 0x12, 0x34, 0x56, 0x78, 0x1a, 0x03, 0x05, 0x23, 0x42,
///     ]
/// );
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paging {
    /// The subscriber.
    pub imsi: Imsi,
    /// The TMSI to page with, instead of the IMSI.
    pub tmsi: Option<u32>,
    /// Where to page.
    pub cells: CellIdentifierList,
    /// The channel the transaction needs.
    pub channel_needed: Option<ChannelNeeded>,
}

impl Paging {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::Paging)
            .variable(
                ElementId::Imsi,
                Some(MobileIdentity::Imsi(self.imsi).encode()),
            )
            .variable(ElementId::Tmsi, self.tmsi.map(u32::to_be_bytes))
            .variable(ElementId::CellIdentifierList, Some(self.cells.encode()?))
            .fixed(
                ElementId::ChannelNeeded,
                self.channel_needed.map(|channel| [channel.code()]),
            )
            .finish()
    }
}

/// COMMON ID (3GPP TS 48.008 3.2.1.68): the MSC tells the BSS whose connection this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommonId {
    /// The subscriber.
    pub imsi: Imsi,
    /// The PLMN the MSC selected in a shared network, if the mobile station didn't.
    pub selected_plmn: Option<Plmn>,
    /// The LTE network the mobile station came from, to which it can go back.
    pub last_used_eutran_plmn: Option<Plmn>,
}

impl CommonId {
    /// The message with its BSSAP header.
    pub fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Elements::new(MessageType::CommonId)
            .variable(
                ElementId::Imsi,
                Some(MobileIdentity::Imsi(self.imsi).encode()),
            )
            .fixed(
                ElementId::SelectedPlmnId,
                self.selected_plmn.map(|plmn| plmn.to_bcd()),
            )
            .fixed(
                ElementId::LastUsedEutranPlmnId,
                self.last_used_eutran_plmn.map(|plmn| plmn.to_bcd()),
            )
            .finish()
    }
}

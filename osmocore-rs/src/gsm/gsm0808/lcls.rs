// SPDX-License-Identifier: GPL-3.0-or-later

//! The elements that ask a BSS to switch a call locally (LCLS).

use super::{ElementId, LclsConfiguration, LclsConnectionStatusControl};
use crate::gsm::gsm29205::GlobalCallReference;
use crate::gsm::tlv::TlvParsed;

/// The LCLS elements of an assignment or handover request (3GPP TS 48.008 3.2.2.115 to
/// 3.2.2.118).
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{BSSMAP_ELEMENTS, Lcls, LclsConfiguration};
/// use osmocore_rs::gsm::tlv::parse;
///
/// let lcls = Lcls {
///     configuration: Some(LclsConfiguration::BothWay),
///     correlation_not_needed: true,
///     ..Lcls::default()
/// };
/// let elements = lcls.encode();
/// assert_eq!(elements, [0x8a, 0x00, 0x8c]);
///
/// let (parsed, _) = parse(&BSSMAP_ELEMENTS, &elements, [None, None]).unwrap();
/// assert_eq!(Lcls::from_elements(&parsed), lcls);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Lcls {
    /// The call, by which a BSS finds its other leg.
    pub global_call_reference: Option<GlobalCallReference>,
    /// How to connect the call once it's switched locally.
    pub configuration: Option<LclsConfiguration>,
    /// Whether to switch it.
    pub control: Option<LclsConnectionStatusControl>,
    /// Whether the BSS need not look for the other leg.
    pub correlation_not_needed: bool,
}

impl Lcls {
    /// The elements, with their identifiers and lengths.
    pub fn encode(&self) -> Vec<u8> {
        let mut elements = Vec::new();
        if let Some(reference) = &self.global_call_reference {
            let tag = ElementId::GlobalCallReference.code();
            elements.extend([tag, reference.encoded_len() as u8]);
            elements.extend(reference.encode());
        }
        if let Some(configuration) = self.configuration {
            elements.extend([ElementId::LclsConfiguration.code(), configuration.code()]);
        }
        if let Some(control) = self.control {
            let tag = ElementId::LclsConnectionStatusControl.code();
            elements.extend([tag, control.code()]);
        }
        if self.correlation_not_needed {
            elements.push(ElementId::LclsCorrelationNotNeeded.code());
        }
        elements
    }

    /// Takes the elements from a message. One that's broken or has a reserved value counts as
    /// missing, since none of them is essential, and spare bits are ignored.
    pub fn from_elements(elements: &TlvParsed<'_>) -> Self {
        let code = |id: ElementId| {
            let value = elements.get(id.code())?;
            value.first().map(|octet| octet & 0x0f)
        };
        Self {
            global_call_reference: elements
                .get(ElementId::GlobalCallReference.code())
                .and_then(|value| GlobalCallReference::decode(value).ok()),
            configuration: code(ElementId::LclsConfiguration)
                .and_then(LclsConfiguration::from_code),
            control: code(ElementId::LclsConnectionStatusControl)
                .and_then(LclsConnectionStatusControl::from_code),
            correlation_not_needed: elements.is_present(ElementId::LclsCorrelationNotNeeded.code()),
        }
    }
}

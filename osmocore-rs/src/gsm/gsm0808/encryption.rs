// SPDX-License-Identifier: GPL-3.0-or-later

//! The Encryption Information element.

use std::fmt;

use super::ChosenEncryptionAlgorithm;
use crate::gsm::auth::Kc;

/// Why an Encryption Information element couldn't be encoded or decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EncryptionInformationError {
    /// The value is empty.
    Truncated,
    /// No algorithm is permitted, not even no encryption.
    NoAlgorithm,
    /// A key of this many octets, which isn't 8.
    KeyLength(usize),
}

impl fmt::Display for EncryptionInformationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("encryption information is empty"),
            Self::NoAlgorithm => f.write_str("no encryption algorithm is permitted"),
            Self::KeyLength(len) => write!(f, "key of {len} octets, not 8"),
        }
    }
}

impl std::error::Error for EncryptionInformationError {}

/// A set of permitted algorithms, with bit 0 for A5/0, no encryption, up to bit 7 for A5/7.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PermittedAlgorithms(pub u8);

impl PermittedAlgorithms {
    /// Whether this algorithm is permitted.
    pub const fn contains(self, algorithm: ChosenEncryptionAlgorithm) -> bool {
        self.0 >> (algorithm.code() - 1) & 1 == 1
    }

    /// The algorithms, from A5/0.
    pub fn iter(self) -> impl Iterator<Item = ChosenEncryptionAlgorithm> {
        ChosenEncryptionAlgorithm::ALL
            .iter()
            .copied()
            .filter(move |algorithm| self.contains(*algorithm))
    }
}

impl FromIterator<ChosenEncryptionAlgorithm> for PermittedAlgorithms {
    fn from_iter<I: IntoIterator<Item = ChosenEncryptionAlgorithm>>(algorithms: I) -> Self {
        Self(
            algorithms
                .into_iter()
                .fold(0, |set, algorithm| set | 1 << (algorithm.code() - 1)),
        )
    }
}

/// The value of an Encryption Information element (3GPP TS 48.008 3.2.2.10): the algorithms
/// a BSS may choose from, and the key.
///
/// The key must be there if A5/1 or A5/3 is permitted. A5/4 takes the one in the Kc128
/// element, whose value is just the key.
///
/// ```
/// use osmocore_rs::gsm::auth::Kc;
/// use osmocore_rs::gsm::gsm0808::{ChosenEncryptionAlgorithm, EncryptionInformation};
///
/// let encryption = EncryptionInformation {
///     permitted: [ChosenEncryptionAlgorithm::A5_1, ChosenEncryptionAlgorithm::A5_3]
///         .into_iter()
///         .collect(),
///     key: Some(Kc::new([1, 2, 3, 4, 5, 6, 7, 8])),
/// };
/// let value = encryption.encode().unwrap();
/// assert_eq!(value, [0b1010, 1, 2, 3, 4, 5, 6, 7, 8]);
/// assert_eq!(EncryptionInformation::decode(&value), Ok(encryption));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncryptionInformation {
    /// The algorithms permitted, at least one.
    pub permitted: PermittedAlgorithms,
    /// The key.
    pub key: Option<Kc>,
}

impl EncryptionInformation {
    /// The element's value.
    pub fn encode(&self) -> Result<Vec<u8>, EncryptionInformationError> {
        if self.permitted.0 == 0 {
            return Err(EncryptionInformationError::NoAlgorithm);
        }
        let mut value = vec![self.permitted.0];
        value.extend(self.key.iter().flat_map(Kc::as_bytes));
        Ok(value)
    }

    /// Reads an element's value.
    pub fn decode(value: &[u8]) -> Result<Self, EncryptionInformationError> {
        let (&permitted, key) = value
            .split_first()
            .ok_or(EncryptionInformationError::Truncated)?;
        if permitted == 0 {
            return Err(EncryptionInformationError::NoAlgorithm);
        }
        let key = match key {
            [] => None,
            key => {
                Some(Kc::new(key.try_into().map_err(|_| {
                    EncryptionInformationError::KeyLength(key.len())
                })?))
            }
        };
        Ok(Self {
            permitted: PermittedAlgorithms(permitted),
            key,
        })
    }
}

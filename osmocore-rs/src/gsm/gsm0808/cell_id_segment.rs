// SPDX-License-Identifier: GPL-3.0-or-later

//! The Cell Identifier List Segment elements of group calls.

use super::cell_id::{all, checked, first, put_all, split_kind};
use super::{CellIdentifierError, CellIdentifierKind};
use crate::gsm::gsm23003::{Cgi, LacCi, Lai, Plmn};

/// The cells of a Cell Identifier List Segment.
///
/// This differs from a [`CellIdentifierList`](super::CellIdentifierList): the cells of a
/// `LacCi` segment share a PLMN and those of a `Ci` segment a LAI, which come before them.
///
/// `encode` and `decode` here are for the elements of 3GPP TS 48.008 3.2.2.27b to 3.2.2.27f,
/// the established, to be established, released and not established cells. The plain segment
/// has a sequence number as well: [`CellIdentifierListSegment`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SegmentCells {
    /// Cell Global Identities.
    Cgi(Vec<Cgi>),
    /// Location Area Codes with Cell Identities, all in one network.
    LacCi {
        /// The network.
        plmn: Plmn,
        /// The cells in it.
        cells: Vec<LacCi>,
    },
    /// Cell Identities, all in one Location Area.
    Ci {
        /// The Location Area.
        lai: Lai,
        /// The Cell Identities in it.
        cells: Vec<u16>,
    },
    /// No cell is associated with the transaction.
    NoCell,
    /// All cells of these Location Areas, by their identifications.
    Lai(Vec<Lai>),
    /// All cells of these Location Areas, by their codes.
    Lac(Vec<u16>),
    /// All cells of the BSS.
    Bss,
    /// All cells of these networks.
    Plmn(Vec<Plmn>),
}

impl SegmentCells {
    /// The kind of identifiers.
    pub const fn kind(&self) -> CellIdentifierKind {
        match self {
            Self::Cgi(_) => CellIdentifierKind::Cgi,
            Self::LacCi { .. } => CellIdentifierKind::LacCi,
            Self::Ci { .. } => CellIdentifierKind::Ci,
            Self::NoCell => CellIdentifierKind::NoCell,
            Self::Lai(_) => CellIdentifierKind::Lai,
            Self::Lac(_) => CellIdentifierKind::Lac,
            Self::Bss => CellIdentifierKind::Bss,
            Self::Plmn(_) => CellIdentifierKind::Plmn,
        }
    }

    fn put(&self, out: &mut Vec<u8>) -> Result<(), CellIdentifierError> {
        out.push(self.kind().code());
        match self {
            Self::Cgi(cells) => put_all(cells, out),
            Self::LacCi { plmn, cells } => {
                out.extend_from_slice(&plmn.to_bcd());
                put_all(cells, out)
            }
            Self::Ci { lai, cells } => {
                out.extend_from_slice(&lai.to_bytes());
                put_all(cells, out)
            }
            Self::NoCell | Self::Bss => Ok(()),
            Self::Lai(cells) => put_all(cells, out),
            Self::Lac(cells) => put_all(cells, out),
            Self::Plmn(cells) => put_all(cells, out),
        }
    }

    /// The element's value, without its identifier and length.
    pub fn encode(&self) -> Result<Vec<u8>, CellIdentifierError> {
        let mut value = Vec::new();
        self.put(&mut value)?;
        checked(value)
    }

    /// Reads the element's value. Octets that don't make a whole cell are ignored.
    pub fn decode(value: &[u8]) -> Result<Self, CellIdentifierError> {
        let (kind, cells) = split_kind(value)?;
        Ok(match kind {
            CellIdentifierKind::Cgi => Self::Cgi(all(cells)?),
            CellIdentifierKind::LacCi => Self::LacCi {
                plmn: first(cells)?,
                cells: all(&cells[3..])?,
            },
            CellIdentifierKind::Ci => Self::Ci {
                lai: first(cells)?,
                cells: all(&cells[5..])?,
            },
            CellIdentifierKind::NoCell => Self::NoCell,
            CellIdentifierKind::Lai => Self::Lai(all(cells)?),
            CellIdentifierKind::Lac => Self::Lac(all(cells)?),
            CellIdentifierKind::Bss => Self::Bss,
            CellIdentifierKind::Plmn => Self::Plmn(all(cells)?),
            _ => return Err(CellIdentifierError::UnsupportedKind(kind.code())),
        })
    }
}

/// One part of the cells of a group call area, as a Cell Identifier List Segment element has
/// it (3GPP TS 48.008 3.2.2.27a).
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{CellIdentifierListSegment, SegmentCells};
/// use osmocore_rs::gsm::gsm23003::{Lai, Plmn};
///
/// let plmn = Plmn::new("262".parse()?, "42".parse()?);
/// let segment = CellIdentifierListSegment {
///     last: 2,
///     number: 1,
///     cells: SegmentCells::Ci { lai: Lai { plmn, lac: 0x1234 }, cells: vec![5, 6] },
/// };
/// let value = segment.encode()?;
/// assert_eq!(value, [0x21, 0x02, 0x62, 0xf2, 0x24, 0x12, 0x34, 0, 5, 0, 6]);
/// assert_eq!(CellIdentifierListSegment::decode(&value)?, segment);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CellIdentifierListSegment {
    /// The number of the last segment, up to 15.
    pub last: u8,
    /// The number of this segment, up to 15. The first is 0.
    pub number: u8,
    /// The cells of this segment.
    pub cells: SegmentCells,
}

impl CellIdentifierListSegment {
    /// The element's value, without its identifier and length.
    pub fn encode(&self) -> Result<Vec<u8>, CellIdentifierError> {
        for number in [self.last, self.number] {
            if number > 0x0f {
                return Err(CellIdentifierError::Sequence(number));
            }
        }
        let mut value = vec![self.last << 4 | self.number];
        self.cells.put(&mut value)?;
        checked(value)
    }

    /// Reads the element's value.
    pub fn decode(value: &[u8]) -> Result<Self, CellIdentifierError> {
        let (&sequence, cells) = value.split_first().ok_or(CellIdentifierError::Truncated)?;
        Ok(Self {
            last: sequence >> 4,
            number: sequence & 0x0f,
            cells: SegmentCells::decode(cells)?,
        })
    }
}

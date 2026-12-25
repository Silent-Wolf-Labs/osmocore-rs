// SPDX-License-Identifier: GPL-3.0-or-later

//! The Cell Identifier and Cell Identifier List elements.

use std::fmt::{self, Display};

use crate::gsm::gsm23003::{Cgi, CgiPs, IdentityError, LacCi, Lai, Plmn, Rai, Sai};

codes! {
    /// How a cell is identified: the Cell identification discriminator (3GPP TS 48.008
    /// 3.2.2.17, 3.2.2.27 and 3.2.2.27a).
    pub enum CellIdentifierKind {
        0x00 Cgi = "CGI",
        0x01 LacCi = "LAC-CI",
        0x02 Ci = "CI",
        0x03 NoCell = "NO-CELL",
        0x04 Lai = "LAI",
        0x05 Lac = "LAC",
        0x06 Bss = "BSS",
        0x07 Plmn = "PLMN",
        0x08 UtranPlmnLacRnc = "UTRAN-PLMN-LAC-RNC",
        0x09 UtranRnc = "UTRAN-RNC",
        0x0a UtranLacRnc = "UTRAN-LAC-RNC",
        0x0b Sai = "SAI",
        0x80 CgiPs = "CGI-PS",
    }
}

/// Why a cell identifier, or a list of them, couldn't be encoded or decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CellIdentifierError {
    /// The value ends before its first cell does.
    Truncated,
    /// A discriminator that is reserved, or that this element or module doesn't have.
    UnsupportedKind(u8),
    /// A PLMN with a digit that isn't decimal.
    Plmn(IdentityError),
    /// More cells than the element's length octet can count.
    TooLong,
    /// A list to encode has no cells, though its kind needs at least one.
    NoCells,
    /// The two lists don't have the same kind.
    KindMismatch,
    /// A segment's sequence number or sequence length is over 15. This is the number.
    Sequence(u8),
}

impl Display for CellIdentifierError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("cell identifier is too short"),
            Self::UnsupportedKind(kind) => {
                write!(f, "unsupported cell identification discriminator {kind}")
            }
            Self::Plmn(error) => error.fmt(f),
            Self::TooLong => f.write_str("too many cells for one element"),
            Self::NoCells => f.write_str("cell identifier list is empty"),
            Self::KindMismatch => f.write_str("cell identifier lists differ in kind"),
            Self::Sequence(number) => write!(f, "segment number {number} is over 15"),
        }
    }
}

impl std::error::Error for CellIdentifierError {}

impl From<IdentityError> for CellIdentifierError {
    fn from(error: IdentityError) -> Self {
        Self::Plmn(error)
    }
}

/// A cell's values, as octets of a fixed number.
pub(super) trait Cell: Sized {
    const OCTETS: usize;

    fn put(&self, out: &mut Vec<u8>);

    /// Reads `bytes`, which has `OCTETS` octets.
    fn get(bytes: &[u8]) -> Result<Self, IdentityError>;
}

/// The big-endian number in the two octets from `at` on.
fn number(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

/// A LAC or a CI.
impl Cell for u16 {
    const OCTETS: usize = 2;

    fn put(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_be_bytes());
    }

    fn get(bytes: &[u8]) -> Result<Self, IdentityError> {
        Ok(number(bytes, 0))
    }
}

impl Cell for LacCi {
    const OCTETS: usize = 4;

    fn put(&self, out: &mut Vec<u8>) {
        self.lac.put(out);
        self.ci.put(out);
    }

    fn get(bytes: &[u8]) -> Result<Self, IdentityError> {
        Ok(Self {
            lac: number(bytes, 0),
            ci: number(bytes, 2),
        })
    }
}

impl Cell for Plmn {
    const OCTETS: usize = 3;

    fn put(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_bcd());
    }

    fn get(bytes: &[u8]) -> Result<Self, IdentityError> {
        Self::from_bcd(&[bytes[0], bytes[1], bytes[2]])
    }
}

impl Cell for Lai {
    const OCTETS: usize = 5;

    fn put(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_bytes());
    }

    fn get(bytes: &[u8]) -> Result<Self, IdentityError> {
        Ok(Self {
            plmn: Plmn::get(bytes)?,
            lac: number(bytes, 3),
        })
    }
}

impl Cell for Cgi {
    const OCTETS: usize = 7;

    fn put(&self, out: &mut Vec<u8>) {
        self.lai.put(out);
        self.ci.put(out);
    }

    fn get(bytes: &[u8]) -> Result<Self, IdentityError> {
        Ok(Self {
            lai: Lai::get(bytes)?,
            ci: number(bytes, 5),
        })
    }
}

impl Cell for Sai {
    const OCTETS: usize = 7;

    fn put(&self, out: &mut Vec<u8>) {
        self.lai.put(out);
        self.sac.put(out);
    }

    fn get(bytes: &[u8]) -> Result<Self, IdentityError> {
        Ok(Self {
            lai: Lai::get(bytes)?,
            sac: number(bytes, 5),
        })
    }
}

impl Cell for CgiPs {
    const OCTETS: usize = 8;

    fn put(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.rai.to_bytes());
        self.ci.put(out);
    }

    fn get(bytes: &[u8]) -> Result<Self, IdentityError> {
        Ok(Self {
            rai: Rai {
                lai: Lai::get(bytes)?,
                rac: bytes[5],
            },
            ci: number(bytes, 6),
        })
    }
}

/// The CGI of a CGI-PS.
fn without_rac(cell: &CgiPs) -> Cgi {
    Cgi {
        lai: cell.rai.lai,
        ci: cell.ci,
    }
}

/// Reads the cell at the start of `bytes`.
pub(super) fn first<T: Cell>(bytes: &[u8]) -> Result<T, CellIdentifierError> {
    let cell = bytes
        .get(..T::OCTETS)
        .ok_or(CellIdentifierError::Truncated)?;
    Ok(T::get(cell)?)
}

/// Reads whole cells, at least one. Octets after the last whole one are ignored.
pub(super) fn all<T: Cell>(bytes: &[u8]) -> Result<Vec<T>, CellIdentifierError> {
    if bytes.len() < T::OCTETS {
        return Err(CellIdentifierError::Truncated);
    }
    let cells = bytes.chunks_exact(T::OCTETS).map(T::get);
    Ok(cells.collect::<Result<_, _>>()?)
}

/// Writes the cells, of which there must be one or more.
pub(super) fn put_all<'a, T: Cell + 'a>(
    cells: impl IntoIterator<Item = &'a T>,
    out: &mut Vec<u8>,
) -> Result<(), CellIdentifierError> {
    let start = out.len();
    cells.into_iter().for_each(|cell| cell.put(out));
    if out.len() == start {
        return Err(CellIdentifierError::NoCells);
    }
    Ok(())
}

/// The value if a length octet can count it.
pub(super) fn checked(value: Vec<u8>) -> Result<Vec<u8>, CellIdentifierError> {
    if value.len() > usize::from(u8::MAX) {
        return Err(CellIdentifierError::TooLong);
    }
    Ok(value)
}

/// Splits the discriminator from the cells after it. The spare bits are ignored.
pub(super) fn split_kind(value: &[u8]) -> Result<(CellIdentifierKind, &[u8]), CellIdentifierError> {
    let (&octet, cells) = value.split_first().ok_or(CellIdentifierError::Truncated)?;
    let code = octet & 0x0f;
    let kind =
        CellIdentifierKind::from_code(code).ok_or(CellIdentifierError::UnsupportedKind(code))?;
    Ok((kind, cells))
}

/// One cell, or the cells of an area, as a Cell Identifier element has it (3GPP TS 48.008
/// 3.2.2.17).
///
/// The specification gives `Lai`, `Lac` and `Bss` only for lists, and `Sai` only for this
/// element. libosmocore takes every kind in both, and so does this module. `CgiPs` is
/// libosmocore's own: a BSSMAP element holds its CGI, without the RAC.
///
/// `==` compares kinds and all values. [`matches`](Self::matches) compares what two
/// identifiers of any kind have in common.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::CellIdentifier;
/// use osmocore_rs::gsm::gsm23003::{Cgi, Lai, Plmn};
///
/// let plmn = Plmn::new("262".parse()?, "42".parse()?);
/// let cell = CellIdentifier::Cgi(Cgi { lai: Lai { plmn, lac: 0x1234 }, ci: 5 });
/// assert_eq!(cell.encode(), [0x00, 0x62, 0xf2, 0x24, 0x12, 0x34, 0x00, 0x05]);
/// assert_eq!(CellIdentifier::decode(&cell.encode())?, cell);
/// assert_eq!(cell.to_string(), "CGI:262-42-4660-5");
///
/// assert!(cell.matches(&CellIdentifier::Lac(0x1234)));
/// assert!(!cell.matches(&CellIdentifier::Ci(6)));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CellIdentifier {
    /// A Cell Global Identity.
    Cgi(Cgi),
    /// A Location Area Code and a Cell Identity.
    LacCi(LacCi),
    /// A Cell Identity.
    Ci(u16),
    /// No cell is associated with the transaction.
    NoCell,
    /// All cells of a Location Area, by its identification.
    Lai(Lai),
    /// All cells of a Location Area, by its code.
    Lac(u16),
    /// All cells of the BSS.
    Bss,
    /// A Service Area Identity.
    Sai(Sai),
    /// A Cell Global Identity with a Routing Area Code.
    CgiPs(CgiPs),
}

impl CellIdentifier {
    /// The kind of identifier.
    pub const fn kind(&self) -> CellIdentifierKind {
        match self {
            Self::Cgi(_) => CellIdentifierKind::Cgi,
            Self::LacCi(_) => CellIdentifierKind::LacCi,
            Self::Ci(_) => CellIdentifierKind::Ci,
            Self::NoCell => CellIdentifierKind::NoCell,
            Self::Lai(_) => CellIdentifierKind::Lai,
            Self::Lac(_) => CellIdentifierKind::Lac,
            Self::Bss => CellIdentifierKind::Bss,
            Self::Sai(_) => CellIdentifierKind::Sai,
            Self::CgiPs(_) => CellIdentifierKind::CgiPs,
        }
    }

    /// The element's value, without its identifier and length.
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::CgiPs(cell) => Self::Cgi(without_rac(cell)).encode(),
            _ => [vec![self.kind().code()], self.encode_cell()].concat(),
        }
    }

    /// Reads the element's value. As TS 48.008 3.1.19.3 asks, octets after the cell and the
    /// spare bits are ignored.
    pub fn decode(value: &[u8]) -> Result<Self, CellIdentifierError> {
        let (kind, cell) = split_kind(value)?;
        Self::decode_cell(kind, cell)
    }

    /// The cell's values alone, without the discriminator. Other protocols carry them so, and
    /// there a CGI-PS has its RAC (3GPP TS 48.018 11.3.9).
    pub fn encode_cell(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::Cgi(cell) => cell.put(&mut out),
            Self::LacCi(cell) => cell.put(&mut out),
            Self::Ci(cell) | Self::Lac(cell) => cell.put(&mut out),
            Self::NoCell | Self::Bss => {}
            Self::Lai(cell) => cell.put(&mut out),
            Self::Sai(cell) => cell.put(&mut out),
            Self::CgiPs(cell) => cell.put(&mut out),
        }
        out
    }

    /// Reads [`encode_cell`](Self::encode_cell)'s form from the start of `bytes`.
    pub fn decode_cell(
        kind: CellIdentifierKind,
        bytes: &[u8],
    ) -> Result<Self, CellIdentifierError> {
        Ok(match kind {
            CellIdentifierKind::Cgi => Self::Cgi(first(bytes)?),
            CellIdentifierKind::LacCi => Self::LacCi(first(bytes)?),
            CellIdentifierKind::Ci => Self::Ci(first(bytes)?),
            CellIdentifierKind::NoCell => Self::NoCell,
            CellIdentifierKind::Lai => Self::Lai(first(bytes)?),
            CellIdentifierKind::Lac => Self::Lac(first(bytes)?),
            CellIdentifierKind::Bss => Self::Bss,
            CellIdentifierKind::Sai => Self::Sai(first(bytes)?),
            CellIdentifierKind::CgiPs => Self::CgiPs(first(bytes)?),
            _ => return Err(CellIdentifierError::UnsupportedKind(kind.code())),
        })
    }

    /// The Location Area, if the identifier has all of it.
    pub const fn lai(&self) -> Option<Lai> {
        match self {
            Self::Cgi(cell) => Some(cell.lai),
            Self::Lai(lai) => Some(*lai),
            Self::Sai(area) => Some(area.lai),
            Self::CgiPs(cell) => Some(cell.rai.lai),
            _ => None,
        }
    }

    /// The Location Area Code.
    pub const fn lac(&self) -> Option<u16> {
        match self {
            Self::LacCi(cell) => Some(cell.lac),
            Self::Lac(lac) => Some(*lac),
            _ => match self.lai() {
                Some(lai) => Some(lai.lac),
                None => None,
            },
        }
    }

    /// The Cell Identity.
    pub const fn ci(&self) -> Option<u16> {
        match self {
            Self::Cgi(cell) => Some(cell.ci),
            Self::LacCi(cell) => Some(cell.ci),
            Self::Ci(ci) => Some(*ci),
            Self::CgiPs(cell) => Some(cell.ci),
            _ => None,
        }
    }

    /// Whether the values that both identifiers have are the same. So a LAC matches every
    /// cell with that LAC, and a LAC and a CI, which share nothing, match.
    ///
    /// `NoCell` and `Bss` match only themselves: nothing here knows which cells a BSS has.
    pub fn matches(&self, other: &Self) -> bool {
        fn agree<T: PartialEq>(a: Option<T>, b: Option<T>) -> bool {
            a.is_none() || b.is_none() || a == b
        }
        match (self, other) {
            (Self::NoCell | Self::Bss, _) | (_, Self::NoCell | Self::Bss) => self == other,
            // Only these kinds have a SAC or a RAC.
            (Self::Sai(a), Self::Sai(b)) => a == b,
            (Self::CgiPs(a), Self::CgiPs(b)) => a == b,
            _ => {
                agree(self.lai(), other.lai())
                    && agree(self.lac(), other.lac())
                    && agree(self.ci(), other.ci())
            }
        }
    }

    /// The identifier of this kind for a cell, or `None` if the CGI doesn't have what the
    /// kind needs: a SAC or a RAC.
    pub const fn from_cgi(kind: CellIdentifierKind, cgi: &Cgi) -> Option<Self> {
        Some(match kind {
            CellIdentifierKind::Cgi => Self::Cgi(*cgi),
            CellIdentifierKind::LacCi => Self::LacCi(LacCi {
                lac: cgi.lai.lac,
                ci: cgi.ci,
            }),
            CellIdentifierKind::Ci => Self::Ci(cgi.ci),
            CellIdentifierKind::NoCell => Self::NoCell,
            CellIdentifierKind::Lai => Self::Lai(cgi.lai),
            CellIdentifierKind::Lac => Self::Lac(cgi.lai.lac),
            CellIdentifierKind::Bss => Self::Bss,
            _ => return None,
        })
    }

    /// Overwrites the parts of `cgi` that this identifier has, and leaves the others.
    /// [`lai`](Self::lai), [`lac`](Self::lac) and [`ci`](Self::ci) tell which those are.
    pub fn update_cgi(&self, cgi: &mut Cgi) {
        cgi.lai = self.lai().unwrap_or(cgi.lai);
        cgi.lai.lac = self.lac().unwrap_or(cgi.lai.lac);
        cgi.ci = self.ci().unwrap_or(cgi.ci);
    }

    /// Writes the values, or the kind's name if it has none.
    fn fmt_cell(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cgi(cell) => cell.fmt(f),
            Self::LacCi(cell) => cell.fmt(f),
            Self::Ci(number) | Self::Lac(number) => number.fmt(f),
            Self::NoCell | Self::Bss => f.write_str(self.kind().name()),
            Self::Lai(area) => area.fmt(f),
            Self::Sai(area) => area.fmt(f),
            Self::CgiPs(cell) => cell.fmt(f),
        }
    }
}

/// The kind and the values, as libosmocore has them: `LAC-CI:1-2`.
impl Display for CellIdentifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:", self.kind())?;
        self.fmt_cell(f)
    }
}

/// Cells identified in the same way, as a Cell Identifier List element has them (3GPP
/// TS 48.008 3.2.2.27).
///
/// As for [`CellIdentifier`], every kind that libosmocore takes is here, also those the
/// specification gives only for a single cell.
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{CellIdentifier, CellIdentifierList};
///
/// let mut list = CellIdentifierList::Lac(vec![123]);
/// assert_eq!(list.add(&CellIdentifierList::Lac(vec![123, 456]))?, 1);
/// assert_eq!(list.to_string(), "LAC[2]:{123, 456}");
/// assert_eq!(list.encode()?, [0x05, 0x00, 0x7b, 0x01, 0xc8]);
/// assert_eq!(list.matching(&CellIdentifier::Lac(456)).next(), Some(1));
/// # Ok::<(), osmocore_rs::gsm::gsm0808::CellIdentifierError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CellIdentifierList {
    /// Cell Global Identities.
    Cgi(Vec<Cgi>),
    /// Location Area Codes with Cell Identities.
    LacCi(Vec<LacCi>),
    /// Cell Identities.
    Ci(Vec<u16>),
    /// No cell is associated with the transaction.
    NoCell,
    /// All cells of these Location Areas, by their identifications.
    Lai(Vec<Lai>),
    /// All cells of these Location Areas, by their codes.
    Lac(Vec<u16>),
    /// All cells of the BSS.
    Bss,
    /// Service Area Identities.
    Sai(Vec<Sai>),
    /// Cell Global Identities with Routing Area Codes.
    CgiPs(Vec<CgiPs>),
}

/// The same expression for the cells of whichever kind a list has.
macro_rules! with_cells {
    ($list:expr, $cells:ident => $some:expr, _ => $none:expr) => {
        match $list {
            CellIdentifierList::Cgi($cells) => $some,
            CellIdentifierList::LacCi($cells) => $some,
            CellIdentifierList::Ci($cells) => $some,
            CellIdentifierList::Lai($cells) => $some,
            CellIdentifierList::Lac($cells) => $some,
            CellIdentifierList::Sai($cells) => $some,
            CellIdentifierList::CgiPs($cells) => $some,
            CellIdentifierList::NoCell | CellIdentifierList::Bss => $none,
        }
    };
}

/// Appends the cells of `new` that aren't in `cells` yet, and returns how many.
fn extend<T: Copy + PartialEq>(cells: &mut Vec<T>, new: &[T]) -> usize {
    let before = cells.len();
    for cell in new {
        if !cells.contains(cell) {
            cells.push(*cell);
        }
    }
    cells.len() - before
}

impl CellIdentifierList {
    /// The kind of identifiers.
    pub const fn kind(&self) -> CellIdentifierKind {
        match self {
            Self::Cgi(_) => CellIdentifierKind::Cgi,
            Self::LacCi(_) => CellIdentifierKind::LacCi,
            Self::Ci(_) => CellIdentifierKind::Ci,
            Self::NoCell => CellIdentifierKind::NoCell,
            Self::Lai(_) => CellIdentifierKind::Lai,
            Self::Lac(_) => CellIdentifierKind::Lac,
            Self::Bss => CellIdentifierKind::Bss,
            Self::Sai(_) => CellIdentifierKind::Sai,
            Self::CgiPs(_) => CellIdentifierKind::CgiPs,
        }
    }

    /// How many identifiers the list has, 0 for `NoCell` and `Bss`.
    pub const fn len(&self) -> usize {
        with_cells!(self, cells => cells.len(), _ => 0)
    }

    /// Whether [`len`](Self::len) is 0. A `Bss` list is empty but stands for all cells.
    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The identifier at this index.
    pub fn get(&self, index: usize) -> Option<CellIdentifier> {
        match self {
            Self::Cgi(cells) => cells.get(index).copied().map(CellIdentifier::Cgi),
            Self::LacCi(cells) => cells.get(index).copied().map(CellIdentifier::LacCi),
            Self::Ci(cells) => cells.get(index).copied().map(CellIdentifier::Ci),
            Self::Lai(cells) => cells.get(index).copied().map(CellIdentifier::Lai),
            Self::Lac(cells) => cells.get(index).copied().map(CellIdentifier::Lac),
            Self::Sai(cells) => cells.get(index).copied().map(CellIdentifier::Sai),
            Self::CgiPs(cells) => cells.get(index).copied().map(CellIdentifier::CgiPs),
            Self::NoCell | Self::Bss => None,
        }
    }

    /// The identifiers in order.
    pub fn iter(&self) -> impl Iterator<Item = CellIdentifier> + '_ {
        (0..self.len()).filter_map(|index| self.get(index))
    }

    /// The element's value, without its identifier and length. Fails for a list without
    /// cells, unless it's `NoCell` or `Bss`, and for more than a length octet can count: 36
    /// CGIs, 63 LAC-CIs, 127 CIs or LACs, 50 LAIs or 36 SAIs.
    pub fn encode(&self) -> Result<Vec<u8>, CellIdentifierError> {
        let mut value = vec![self.kind().code()];
        if let Self::CgiPs(cells) = self {
            value[0] = CellIdentifierKind::Cgi.code();
            put_all(
                &cells.iter().map(without_rac).collect::<Vec<_>>(),
                &mut value,
            )?;
        } else {
            with_cells!(self, cells => put_all(cells, &mut value)?, _ => ());
        }
        checked(value)
    }

    /// Reads the element's value. Octets that don't make a whole cell are ignored, as are
    /// those of a `NoCell` or `Bss` list, and the spare bits.
    pub fn decode(value: &[u8]) -> Result<Self, CellIdentifierError> {
        let (kind, cells) = split_kind(value)?;
        Ok(match kind {
            CellIdentifierKind::Cgi => Self::Cgi(all(cells)?),
            CellIdentifierKind::LacCi => Self::LacCi(all(cells)?),
            CellIdentifierKind::Ci => Self::Ci(all(cells)?),
            CellIdentifierKind::NoCell => Self::NoCell,
            CellIdentifierKind::Lai => Self::Lai(all(cells)?),
            CellIdentifierKind::Lac => Self::Lac(all(cells)?),
            CellIdentifierKind::Bss => Self::Bss,
            CellIdentifierKind::Sai => Self::Sai(all(cells)?),
            _ => return Err(CellIdentifierError::UnsupportedKind(kind.code())),
        })
    }

    /// Appends the identifiers of `other` that this list doesn't have, and returns how many.
    /// The kinds must be the same, unless this list is empty and not `Bss`: then it takes the
    /// kind of `other`.
    pub fn add(&mut self, other: &Self) -> Result<usize, CellIdentifierError> {
        if self.is_empty() && *self != Self::Bss {
            *self = other.clone();
            // Goes on below, to leave out what `other` has twice.
            with_cells!(self, cells => cells.clear(), _ => ());
        }
        Ok(match (self, other) {
            (Self::Cgi(cells), Self::Cgi(new)) => extend(cells, new),
            (Self::LacCi(cells), Self::LacCi(new)) => extend(cells, new),
            (Self::Ci(cells), Self::Ci(new)) => extend(cells, new),
            (Self::Lai(cells), Self::Lai(new)) => extend(cells, new),
            (Self::Lac(cells), Self::Lac(new)) => extend(cells, new),
            (Self::Sai(cells), Self::Sai(new)) => extend(cells, new),
            (Self::CgiPs(cells), Self::CgiPs(new)) => extend(cells, new),
            (Self::NoCell, Self::NoCell) | (Self::Bss, Self::Bss) => 0,
            _ => return Err(CellIdentifierError::KindMismatch),
        })
    }

    /// The indices of the identifiers that [match](CellIdentifier::matches) `cell`.
    pub fn matching<'a>(&'a self, cell: &'a CellIdentifier) -> impl Iterator<Item = usize> + 'a {
        self.iter()
            .enumerate()
            .filter(|(_, entry)| cell.matches(entry))
            .map(|(index, _)| index)
    }
}

/// A list of one identifier, or of none for `NoCell` and `Bss`.
impl From<CellIdentifier> for CellIdentifierList {
    fn from(cell: CellIdentifier) -> Self {
        match cell {
            CellIdentifier::Cgi(cell) => Self::Cgi(vec![cell]),
            CellIdentifier::LacCi(cell) => Self::LacCi(vec![cell]),
            CellIdentifier::Ci(cell) => Self::Ci(vec![cell]),
            CellIdentifier::NoCell => Self::NoCell,
            CellIdentifier::Lai(cell) => Self::Lai(vec![cell]),
            CellIdentifier::Lac(cell) => Self::Lac(vec![cell]),
            CellIdentifier::Bss => Self::Bss,
            CellIdentifier::Sai(cell) => Self::Sai(vec![cell]),
            CellIdentifier::CgiPs(cell) => Self::CgiPs(vec![cell]),
        }
    }
}

/// The kind, the length and the values, as libosmocore has them: `LAC[2]:{123, 456}`.
impl Display for CellIdentifierList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}[{}]", self.kind(), self.len())?;
        if matches!(self, Self::NoCell | Self::Bss) {
            return Ok(());
        }
        f.write_str(":{")?;
        for (index, cell) in self.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }
            cell.fmt_cell(f)?;
        }
        f.write_str("}")
    }
}

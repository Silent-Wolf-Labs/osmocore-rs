// SPDX-License-Identifier: GPL-3.0-or-later

//! C's Cell Identifier, Cell Identifier List and Cell Identifier List Segment functions.

use std::borrow::Cow;
use std::fmt;

use super::EINVAL;
use crate::base::msgb::Msgb;
use crate::compat::gsm48::{gsm48_decode_lai2, gsm48_generate_lai2};
use crate::compat::gsm23003::{
    OsmoCellGlobalId, OsmoCellGlobalIdPs, OsmoLocationAreaId, OsmoRoutingAreaId, OsmoServiceAreaId,
    osmo_cgi_cmp, osmo_cgi_name, osmo_cgi_ps_name, osmo_lai_name, osmo_sai_name,
};
use crate::gsm::gsm0808::{CellIdentifierKind, ElementId};
use crate::gsm::tlv::TlvError;

const ENOSPC: i32 = -28;

/// `CELL_IDENT_WHOLE_GLOBAL`.
pub const CELL_IDENT_WHOLE_GLOBAL: u32 = 0;
/// `CELL_IDENT_LAC_AND_CI`.
pub const CELL_IDENT_LAC_AND_CI: u32 = 1;
/// `CELL_IDENT_CI`.
pub const CELL_IDENT_CI: u32 = 2;
/// `CELL_IDENT_NO_CELL`.
pub const CELL_IDENT_NO_CELL: u32 = 3;
/// `CELL_IDENT_LAI`, and its other name `CELL_IDENT_LAI_AND_LAC`.
pub const CELL_IDENT_LAI: u32 = 4;
/// `CELL_IDENT_LAC`.
pub const CELL_IDENT_LAC: u32 = 5;
/// `CELL_IDENT_BSS`.
pub const CELL_IDENT_BSS: u32 = 6;
/// `CELL_IDENT_UTRAN_PLMN_LAC_RNC`.
pub const CELL_IDENT_UTRAN_PLMN_LAC_RNC: u32 = 8;
/// `CELL_IDENT_UTRAN_RNC`.
pub const CELL_IDENT_UTRAN_RNC: u32 = 9;
/// `CELL_IDENT_UTRAN_LAC_RNC`.
pub const CELL_IDENT_UTRAN_LAC_RNC: u32 = 10;
/// `CELL_IDENT_SAI`.
pub const CELL_IDENT_SAI: u32 = 11;
/// `CELL_IDENT_WHOLE_GLOBAL_PS`.
pub const CELL_IDENT_WHOLE_GLOBAL_PS: u32 = 128;

/// `OSMO_CGI_PART_PLMN`.
pub const OSMO_CGI_PART_PLMN: i32 = 1;
/// `OSMO_CGI_PART_LAC`.
pub const OSMO_CGI_PART_LAC: i32 = 2;
/// `OSMO_CGI_PART_CI`.
pub const OSMO_CGI_PART_CI: i32 = 4;

/// `GSM0808_CELL_ID_LIST2_MAXLEN`.
pub const GSM0808_CELL_ID_LIST2_MAXLEN: usize = 127;

/// `union gsm0808_cell_id_u`, as a struct with each value a kind can have. Only those of the
/// kind it's used with count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808CellIdU {
    /// The PLMN and the LAC. A LAC-CI and a LAC use only the LAC.
    pub lai: OsmoLocationAreaId,
    /// The RAC of a CGI-PS.
    pub rac: u8,
    /// The CI.
    pub ci: u16,
    /// The SAC of a SAI.
    pub sac: u16,
}

/// `struct gsm0808_cell_id`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808CellId {
    /// `enum CELL_IDENT`, or any other number.
    pub id_discr: u32,
    /// The cell.
    pub id: Gsm0808CellIdU,
}

/// `struct gsm0808_cell_id_list2`, with the list's length in the vector.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808CellIdList2 {
    /// `enum CELL_IDENT`, or any other number.
    pub id_discr: u32,
    /// The cells, which C has room for 127 of.
    pub id_list: Vec<Gsm0808CellIdU>,
}

/// `struct gsm0808_cell_id_list_segment`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gsm0808CellIdListSegment {
    /// The number of the last segment.
    pub seq_last: u8,
    /// The number of this segment.
    pub seq_number: u8,
    /// The cells.
    pub cil: Gsm0808CellIdList2,
}

/// Why cell identifiers couldn't be encoded. C aborts or writes a broken element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CellIdEncodeError {
    /// C can't encode this kind, or its structs can't hold what the element needs.
    Kind(u32),
    /// The element is too long or the message has no room.
    Tlv(TlvError),
}

impl fmt::Display for CellIdEncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Kind(kind) => write!(f, "can't encode cell identifiers of kind {kind}"),
            Self::Tlv(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CellIdEncodeError {}

impl From<TlvError> for CellIdEncodeError {
    fn from(error: TlvError) -> Self {
        Self::Tlv(error)
    }
}

/// `gsm0808_cell_id_size`, which C declares but doesn't export: the octets of one cell, or
/// `None` where C returns an error.
fn cell_size(discr: u32) -> Option<usize> {
    Some(match discr {
        CELL_IDENT_WHOLE_GLOBAL | CELL_IDENT_SAI => 7,
        CELL_IDENT_LAC_AND_CI => 4,
        CELL_IDENT_CI | CELL_IDENT_LAC => 2,
        CELL_IDENT_LAI => 5,
        CELL_IDENT_NO_CELL | CELL_IDENT_BSS => 0,
        CELL_IDENT_WHOLE_GLOBAL_PS => 8,
        _ => return None,
    })
}

/// `gsm0808_cell_id_discr_name`.
pub fn gsm0808_cell_id_discr_name(id_discr: u32) -> Cow<'static, str> {
    let known = u8::try_from(id_discr)
        .ok()
        .and_then(CellIdentifierKind::from_code)
        // C doesn't know this one, which only list segments have.
        .filter(|kind| *kind != CellIdentifierKind::Plmn);
    match known {
        Some(kind) => Cow::Borrowed(kind.name()),
        None => Cow::Owned(format!("unknown 0x{id_discr:x}")),
    }
}

/// `gsm0808_decode_cell_id_u`: reads one cell's values. Returns 0, or -22 for a kind C
/// doesn't decode or too few octets, with nothing written.
pub fn gsm0808_decode_cell_id_u(out: &mut Gsm0808CellIdU, discr: u32, buf: &[u8]) -> i32 {
    let Some(buf) = cell_size(discr).and_then(|size| buf.get(..size)) else {
        return EINVAL;
    };
    let number = |at: usize| u16::from_be_bytes([buf[at], buf[at + 1]]);
    let mut lai = || {
        gsm48_decode_lai2(&[buf[0], buf[1], buf[2], buf[3], buf[4]], &mut out.lai);
    };
    match discr {
        CELL_IDENT_WHOLE_GLOBAL => {
            lai();
            out.ci = number(5);
        }
        CELL_IDENT_LAC_AND_CI => {
            out.lai.lac = number(0);
            out.ci = number(2);
        }
        CELL_IDENT_CI => out.ci = number(0),
        CELL_IDENT_LAI => lai(),
        CELL_IDENT_LAC => out.lai.lac = number(0),
        CELL_IDENT_SAI => {
            lai();
            out.sac = number(5);
        }
        CELL_IDENT_WHOLE_GLOBAL_PS => {
            lai();
            out.rac = buf[5];
            out.ci = number(6);
        }
        _ => {}
    }
    0
}

/// One cell's values.
fn cell_octets(discr: u32, u: &Gsm0808CellIdU) -> Result<Vec<u8>, CellIdEncodeError> {
    let mut lai = [0; 5];
    gsm48_generate_lai2(&mut lai, &u.lai);
    let [lac, ci, sac] = [u.lai.lac, u.ci, u.sac].map(u16::to_be_bytes);
    Ok(match discr {
        CELL_IDENT_WHOLE_GLOBAL => [&lai[..], &ci].concat(),
        CELL_IDENT_LAC_AND_CI => [lac, ci].concat(),
        CELL_IDENT_CI => ci.to_vec(),
        CELL_IDENT_LAI => lai.to_vec(),
        CELL_IDENT_LAC => lac.to_vec(),
        CELL_IDENT_NO_CELL | CELL_IDENT_BSS => Vec::new(),
        CELL_IDENT_SAI => [&lai[..], &sac].concat(),
        CELL_IDENT_WHOLE_GLOBAL_PS => [&lai[..], &[u.rac], &ci].concat(),
        _ => return Err(CellIdEncodeError::Kind(discr)),
    })
}

/// `gsm0808_msgb_put_cell_id_u`: appends one cell's values. C aborts for a UTRAN or unknown
/// kind and for a message without room.
pub fn gsm0808_msgb_put_cell_id_u(
    msg: &mut Msgb,
    id_discr: u32,
    u: &Gsm0808CellIdU,
) -> Result<(), CellIdEncodeError> {
    let octets = cell_octets(id_discr, u)?;
    msg.put_slice(&octets).map_err(TlvError::Msgb)?;
    Ok(())
}

/// The discriminator and the cells, as an element has them: a CGI-PS without its RAC.
fn list_octets(discr: u32, cells: &[Gsm0808CellIdU]) -> Result<Vec<u8>, CellIdEncodeError> {
    let discr = match discr {
        CELL_IDENT_WHOLE_GLOBAL_PS => CELL_IDENT_WHOLE_GLOBAL,
        discr if cell_size(discr).is_some() => discr,
        discr => return Err(CellIdEncodeError::Kind(discr)),
    };
    let mut value = vec![discr as u8];
    for cell in cells {
        value.extend(cell_octets(discr, cell)?);
    }
    Ok(value)
}

/// Appends an element and returns its size, which is up to 257.
fn put_element(msg: &mut Msgb, tag: u8, value: &[u8]) -> Result<u16, CellIdEncodeError> {
    msg.put_tlv(tag, value)?;
    Ok(2 + value.len() as u16)
}

/// `gsm0808_enc_cell_id_list2`: appends a Cell Identifier List element and returns the bytes
/// added, which C's `uint8_t` can't hold for 127 LACs. An error has written nothing.
pub fn gsm0808_enc_cell_id_list2(
    msg: &mut Msgb,
    cil: &Gsm0808CellIdList2,
) -> Result<u16, CellIdEncodeError> {
    let value = list_octets(cil.id_discr, &cil.id_list)?;
    put_element(msg, ElementId::CellIdentifierList.code(), &value)
}

/// `gsm0808_enc_cell_id`: appends a Cell Identifier element and returns the bytes added.
pub fn gsm0808_enc_cell_id(msg: &mut Msgb, ci: &Gsm0808CellId) -> Result<u16, CellIdEncodeError> {
    let value = list_octets(ci.id_discr, &[ci.id])?;
    put_element(msg, ElementId::CellIdentifier.code(), &value)
}

/// `gsm0808_dec_cell_id_list2`: reads the value of a Cell Identifier List element and returns
/// the bytes read, or -22 for a kind C doesn't decode. A list without a whole cell is empty,
/// except that LAC-CI gives -22. A failure clears `cil`, unless `elem` is empty.
pub fn gsm0808_dec_cell_id_list2(cil: &mut Gsm0808CellIdList2, elem: &[u8]) -> i32 {
    let Some((&first, cells)) = elem.split_first() else {
        return EINVAL;
    };
    *cil = Gsm0808CellIdList2::default();
    let discr = u32::from(first & 0x0f);
    let id_list: Vec<_> = match cell_size(discr) {
        None => return EINVAL,
        Some(0) => Vec::new(),
        Some(size) => cells
            .chunks_exact(size)
            .map(|cell| {
                let mut id = Gsm0808CellIdU::default();
                gsm0808_decode_cell_id_u(&mut id, discr, cell);
                id
            })
            .collect(),
    };
    if discr == CELL_IDENT_LAC_AND_CI && id_list.is_empty() {
        return EINVAL;
    }
    let read = 1 + id_list.len() * cell_size(discr).unwrap_or_default();
    *cil = Gsm0808CellIdList2 {
        id_discr: discr,
        id_list,
    };
    read as i32
}

/// `gsm0808_dec_cell_id`: reads the value of a Cell Identifier element and returns the bytes
/// read, or -22 for a kind C doesn't decode or too few octets, with nothing written.
pub fn gsm0808_dec_cell_id(ci: &mut Gsm0808CellId, elem: &[u8]) -> i32 {
    let Some((&first, cell)) = elem.split_first() else {
        return EINVAL;
    };
    let id_discr = u32::from(first & 0x0f);
    let mut id = Gsm0808CellIdU::default();
    if gsm0808_decode_cell_id_u(&mut id, id_discr, cell) != 0 {
        return EINVAL;
    }
    *ci = Gsm0808CellId { id_discr, id };
    1 + cell_size(id_discr).unwrap_or_default() as i32
}

/// Whether a list segment of this kind has the same layout as a list. A LAC-CI or CI segment
/// starts with a PLMN or a LAI, which C's structs can't hold.
fn segment_as_list(discr: u32) -> bool {
    ![CELL_IDENT_LAC_AND_CI, CELL_IDENT_CI].contains(&discr)
}

/// `gsm0808_enc_cell_id_list_segment`: appends a list segment element and returns the bytes
/// added. Only the plain segment, 0x6d, has the sequence numbers; they are left out of the
/// elements 0x71 to 0x74. LAC-CI and CI segments give an error, since
/// [`Gsm0808CellIdList2`] lacks the PLMN or LAI they start with:
/// [`SegmentCells`](crate::gsm::gsm0808::SegmentCells) has it.
pub fn gsm0808_enc_cell_id_list_segment(
    msg: &mut Msgb,
    ie_type: u8,
    ci: &Gsm0808CellIdListSegment,
) -> Result<u16, CellIdEncodeError> {
    if !segment_as_list(ci.cil.id_discr) {
        return Err(CellIdEncodeError::Kind(ci.cil.id_discr));
    }
    let mut value = list_octets(ci.cil.id_discr, &ci.cil.id_list)?;
    if !matches!(ie_type, 0x71..=0x74) {
        value.insert(0, ci.seq_last << 4 | ci.seq_number);
    }
    put_element(msg, ie_type, &value)
}

/// `gsm0808_dec_cell_id_list_segment`: reads the value of the plain segment element, 0x6d, and
/// returns its length, or -22. The sequence numbers are written even if the cells can't be
/// read. LAC-CI and CI segments give -22, for the reason
/// [`gsm0808_enc_cell_id_list_segment`] has. The other segment elements have no sequence
/// numbers, and [`gsm0808_dec_cell_id_list2`] reads them, apart from those two kinds.
pub fn gsm0808_dec_cell_id_list_segment(ci: &mut Gsm0808CellIdListSegment, elem: &[u8]) -> i32 {
    let Some((&sequence, cells)) = elem.split_first() else {
        return EINVAL;
    };
    ci.seq_last = sequence >> 4;
    ci.seq_number = sequence & 0x0f;
    if cells
        .first()
        .is_some_and(|first| !segment_as_list(u32::from(first & 0x0f)))
    {
        ci.cil = Gsm0808CellIdList2::default();
        return EINVAL;
    }
    match gsm0808_dec_cell_id_list2(&mut ci.cil, cells) {
        EINVAL => EINVAL,
        _ => elem.len() as i32,
    }
}

/// `gsm0808_cell_id_list_add`: appends the cells of `src` that `dst` doesn't have and returns
/// how many. Returns -22 if the kinds differ, unless `dst` is empty and not BSS, and -28 when
/// `dst` has 127 cells, with those that fit added.
pub fn gsm0808_cell_id_list_add(dst: &mut Gsm0808CellIdList2, src: &Gsm0808CellIdList2) -> i32 {
    if dst.id_list.is_empty() && dst.id_discr != CELL_IDENT_BSS {
        dst.id_discr = src.id_discr;
    } else if dst.id_discr != src.id_discr {
        return EINVAL;
    }
    let before = dst.id_list.len();
    for cell in &src.id_list {
        let octets = cell_octets(src.id_discr, cell);
        if dst
            .id_list
            .iter()
            .any(|known| cell_octets(dst.id_discr, known) == octets)
        {
            continue;
        }
        if dst.id_list.len() >= GSM0808_CELL_ID_LIST2_MAXLEN {
            return ENOSPC;
        }
        dst.id_list.push(*cell);
    }
    (dst.id_list.len() - before) as i32
}

/// `gsm0808_cell_id_to_list`: a list of one cell, or of none for NO-CELL, BSS and no cell.
pub fn gsm0808_cell_id_to_list(dst: &mut Gsm0808CellIdList2, src: Option<&Gsm0808CellId>) {
    let (id_discr, id_list) = match src {
        None => (CELL_IDENT_NO_CELL, Vec::new()),
        Some(src) if [CELL_IDENT_NO_CELL, CELL_IDENT_BSS].contains(&src.id_discr) => {
            (src.id_discr, Vec::new())
        }
        Some(src) => (src.id_discr, vec![src.id]),
    };
    *dst = Gsm0808CellIdList2 { id_discr, id_list };
}

/// `gsm0808_cell_id_to_cgi`: overwrites the parts of `cgi` that `cid` has and returns them as
/// `OSMO_CGI_PART_*` bits.
pub fn gsm0808_cell_id_to_cgi(cgi: &mut OsmoCellGlobalId, cid: &Gsm0808CellId) -> i32 {
    let parts = match cid.id_discr {
        CELL_IDENT_WHOLE_GLOBAL | CELL_IDENT_WHOLE_GLOBAL_PS => {
            OSMO_CGI_PART_PLMN | OSMO_CGI_PART_LAC | OSMO_CGI_PART_CI
        }
        CELL_IDENT_LAC_AND_CI => OSMO_CGI_PART_LAC | OSMO_CGI_PART_CI,
        CELL_IDENT_CI => OSMO_CGI_PART_CI,
        CELL_IDENT_LAI | CELL_IDENT_SAI => OSMO_CGI_PART_PLMN | OSMO_CGI_PART_LAC,
        CELL_IDENT_LAC => OSMO_CGI_PART_LAC,
        _ => 0,
    };
    if parts & OSMO_CGI_PART_PLMN != 0 {
        cgi.lai.plmn = cid.id.lai.plmn;
    }
    if parts & OSMO_CGI_PART_LAC != 0 {
        cgi.lai.lac = cid.id.lai.lac;
    }
    if parts & OSMO_CGI_PART_CI != 0 {
        cgi.cell_identity = cid.id.ci;
    }
    parts
}

/// `gsm0808_cell_id_from_cgi`. A SAI gets SAC 0 and a CGI-PS RAC 0, which the CGI doesn't
/// have.
pub fn gsm0808_cell_id_from_cgi(cid: &mut Gsm0808CellId, id_discr: u32, cgi: &OsmoCellGlobalId) {
    let mut id = Gsm0808CellIdU::default();
    match id_discr {
        CELL_IDENT_WHOLE_GLOBAL | CELL_IDENT_WHOLE_GLOBAL_PS => {
            id.lai = cgi.lai;
            id.ci = cgi.cell_identity;
        }
        CELL_IDENT_LAC_AND_CI => {
            id.lai.lac = cgi.lai.lac;
            id.ci = cgi.cell_identity;
        }
        CELL_IDENT_CI => id.ci = cgi.cell_identity,
        CELL_IDENT_LAI | CELL_IDENT_SAI => id.lai = cgi.lai,
        CELL_IDENT_LAC => id.lai.lac = cgi.lai.lac,
        _ => {}
    }
    *cid = Gsm0808CellId { id_discr, id };
}

/// `gsm0808_cell_ids_match`: whether the values both identifiers have are the same, or, for
/// `exact_match`, the kinds and all values. NO-CELL and BSS match themselves, as in C, though
/// C documents that they never match.
pub fn gsm0808_cell_ids_match(id1: &Gsm0808CellId, id2: &Gsm0808CellId, exact_match: bool) -> bool {
    let same_kind = id1.id_discr == id2.id_discr;
    if exact_match && !same_kind {
        return false;
    }
    let is = |kinds: &[u32]| kinds.contains(&id1.id_discr) || kinds.contains(&id2.id_discr);
    if is(&[
        CELL_IDENT_UTRAN_PLMN_LAC_RNC,
        CELL_IDENT_UTRAN_RNC,
        CELL_IDENT_UTRAN_LAC_RNC,
    ]) {
        return false;
    }
    if is(&[CELL_IDENT_NO_CELL, CELL_IDENT_BSS]) {
        return same_kind;
    }
    if same_kind
        && (id1.id_discr == CELL_IDENT_SAI && id1.id.sac != id2.id.sac
            || id1.id_discr == CELL_IDENT_WHOLE_GLOBAL_PS && id1.id.rac != id2.id.rac)
    {
        return false;
    }
    // As C does: fill in each from the other, so that only common values can differ.
    let merged = |first: &Gsm0808CellId, then: &Gsm0808CellId| {
        let mut cgi = OsmoCellGlobalId::default();
        gsm0808_cell_id_to_cgi(&mut cgi, first);
        gsm0808_cell_id_to_cgi(&mut cgi, then);
        cgi
    };
    osmo_cgi_cmp(&merged(id1, id2), &merged(id2, id1)) == 0
}

/// `gsm0808_cell_id_matches_list`: the index of the match after `match_nr` others, or -1.
pub fn gsm0808_cell_id_matches_list(
    id: &Gsm0808CellId,
    list: &Gsm0808CellIdList2,
    match_nr: u32,
    exact_match: bool,
) -> i32 {
    list.id_list
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            let entry = Gsm0808CellId {
                id_discr: list.id_discr,
                id: **entry,
            };
            gsm0808_cell_ids_match(id, &entry, exact_match)
        })
        .nth(match_nr as usize)
        .map_or(-1, |(index, _)| index as i32)
}

/// `gsm0808_cell_id_u_name`, without a buffer: the cell's values, or the name of a kind that
/// has none.
pub fn gsm0808_cell_id_u_name(id_discr: u32, u: &Gsm0808CellIdU) -> String {
    let Gsm0808CellIdU { lai, rac, ci, sac } = *u;
    match id_discr {
        CELL_IDENT_WHOLE_GLOBAL => osmo_cgi_name(&OsmoCellGlobalId {
            lai,
            cell_identity: ci,
        }),
        CELL_IDENT_LAC_AND_CI => format!("{}-{ci}", lai.lac),
        CELL_IDENT_CI => ci.to_string(),
        CELL_IDENT_LAI => osmo_lai_name(&lai),
        CELL_IDENT_LAC => lai.lac.to_string(),
        CELL_IDENT_SAI => osmo_sai_name(&OsmoServiceAreaId { lai, sac }),
        CELL_IDENT_WHOLE_GLOBAL_PS => osmo_cgi_ps_name(&OsmoCellGlobalIdPs {
            rai: OsmoRoutingAreaId { lac: lai, rac },
            cell_identity: ci,
        }),
        _ => gsm0808_cell_id_discr_name(id_discr).into_owned(),
    }
}

/// `gsm0808_cell_id_name`, and its variants with other buffers.
pub fn gsm0808_cell_id_name(cid: &Gsm0808CellId) -> String {
    format!(
        "{}:{}",
        gsm0808_cell_id_discr_name(cid.id_discr),
        gsm0808_cell_id_u_name(cid.id_discr, &cid.id)
    )
}

fn list_name(cil: &Gsm0808CellIdList2) -> String {
    let kind = gsm0808_cell_id_discr_name(cil.id_discr);
    let count = cil.id_list.len();
    if [CELL_IDENT_NO_CELL, CELL_IDENT_BSS].contains(&cil.id_discr) {
        return format!("{kind}[{count}]");
    }
    let cells: Vec<_> = cil
        .id_list
        .iter()
        .map(|cell| gsm0808_cell_id_u_name(cil.id_discr, cell))
        .collect();
    format!("{kind}[{count}]:{{{}}}", cells.join(", "))
}

/// `gsm0808_cell_id_list_name`, and its `_c` variant: at most 1023 characters.
pub fn gsm0808_cell_id_list_name(cil: &Gsm0808CellIdList2) -> String {
    let mut name = list_name(cil);
    name.truncate(1023);
    name
}

/// `gsm0808_cell_id_list_name_buf`: writes the name with a NUL after it, cut off to fit, and
/// returns the length of the whole name.
pub fn gsm0808_cell_id_list_name_buf(buf: &mut [u8], cil: &Gsm0808CellIdList2) -> i32 {
    let name = list_name(cil);
    if let Some(last) = buf.len().checked_sub(1) {
        let len = name.len().min(last);
        buf[..len].copy_from_slice(&name.as_bytes()[..len]);
        buf[len] = 0;
    }
    name.len() as i32
}

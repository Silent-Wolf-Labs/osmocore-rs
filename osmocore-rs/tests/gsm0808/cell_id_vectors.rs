use crate::cell_id_fixture::{self as fixture, Body, Cells, GUARD, Record, Source};
use osmocore_rs::base::msgb::Msgb;
use osmocore_rs::compat::gsm0808::*;
use osmocore_rs::compat::gsm23003::{OsmoCellGlobalId, OsmoLocationAreaId, OsmoPlmnId};
use osmocore_rs::gsm::gsm0808::{
    CellIdentifier, CellIdentifierError, CellIdentifierKind, CellIdentifierList,
    CellIdentifierListSegment, SegmentCells,
};
use osmocore_rs::gsm::gsm23003::{Cgi, CgiPs, LacCi, Lai, Mcc, Mnc, Plmn, Rai, Sai};
use osmocore_rs::gsm::tlv::TlvError;

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0808/cell_id_vectors.ndjson");

const EINVAL: i32 = -22;
const UTRAN: [u32; 3] = [8, 9, 10];

/// Runs `check` on every record it takes, and expects it to take the sections of these kinds.
fn replay(kinds: &[&str], mut check: impl FnMut(&Record) -> bool) {
    let count: usize = fixture::SECTIONS
        .iter()
        .filter(|(kind, _)| kinds.contains(kind))
        .map(|(_, count)| count)
        .sum();
    let records = fixture::validate(FIXTURE);
    assert_eq!(records.iter().filter(|r| check(r)).count(), count);
}

fn c_lai(values: &[u16]) -> OsmoLocationAreaId {
    OsmoLocationAreaId {
        plmn: OsmoPlmnId {
            mcc: values[0],
            mnc: values[1],
            mnc_3_digits: values[2] == 1,
        },
        lac: values[3],
    }
}

fn c_id(discr: u32, values: &[u16]) -> Gsm0808CellIdU {
    let mut id = Gsm0808CellIdU::default();
    match (discr, values) {
        (0, [.., ci]) => (id.lai, id.ci) = (c_lai(values), *ci),
        (1, [lac, ci]) => (id.lai.lac, id.ci) = (*lac, *ci),
        (2, [ci]) => id.ci = *ci,
        (4, _) => id.lai = c_lai(values),
        (5, [lac]) => id.lai.lac = *lac,
        (11, [.., sac]) => (id.lai, id.sac) = (c_lai(values), *sac),
        (128, [.., rac, ci]) => (id.lai, id.rac, id.ci) = (c_lai(values), *rac as u8, *ci),
        (_, []) => {}
        _ => panic!("kind {discr} with {values:?}"),
    }
    id
}

fn c_cell(cell: &Cells) -> Gsm0808CellId {
    assert_eq!(cell.cells.len(), 1);
    Gsm0808CellId {
        id_discr: cell.discr,
        id: c_id(cell.discr, &cell.cells[0]),
    }
}

fn c_list(list: &Cells) -> Gsm0808CellIdList2 {
    Gsm0808CellIdList2 {
        id_discr: list.discr,
        id_list: list.cells.iter().map(|v| c_id(list.discr, v)).collect(),
    }
}

fn lai(values: &[u16]) -> Option<Lai> {
    Some(Lai {
        plmn: Plmn::new(Mcc::new(values[0])?, Mnc::new(values[1], values[2] == 1)?),
        lac: values[3],
    })
}

/// The preferred type, or `None` for a kind it doesn't have or a PLMN that isn't decimal.
fn cell(discr: u32, values: &[u16]) -> Option<CellIdentifier> {
    Some(match discr {
        0 => CellIdentifier::Cgi(Cgi {
            lai: lai(values)?,
            ci: values[4],
        }),
        1 => CellIdentifier::LacCi(LacCi {
            lac: values[0],
            ci: values[1],
        }),
        2 => CellIdentifier::Ci(values[0]),
        3 => CellIdentifier::NoCell,
        4 => CellIdentifier::Lai(lai(values)?),
        5 => CellIdentifier::Lac(values[0]),
        6 => CellIdentifier::Bss,
        11 => CellIdentifier::Sai(Sai {
            lai: lai(values)?,
            sac: values[4],
        }),
        128 => CellIdentifier::CgiPs(CgiPs {
            rai: Rai {
                lai: lai(values)?,
                rac: values[4] as u8,
            },
            ci: values[5],
        }),
        _ => return None,
    })
}

fn one(cells: &Cells) -> Option<CellIdentifier> {
    cell(cells.discr, &cells.cells[0])
}

/// An empty list of a kind the preferred type has.
fn empty(discr: u32) -> Option<CellIdentifierList> {
    Some(match discr {
        0 => CellIdentifierList::Cgi(vec![]),
        1 => CellIdentifierList::LacCi(vec![]),
        2 => CellIdentifierList::Ci(vec![]),
        3 => CellIdentifierList::NoCell,
        4 => CellIdentifierList::Lai(vec![]),
        5 => CellIdentifierList::Lac(vec![]),
        6 => CellIdentifierList::Bss,
        11 => CellIdentifierList::Sai(vec![]),
        128 => CellIdentifierList::CgiPs(vec![]),
        _ => return None,
    })
}

/// The preferred list, built without its own `add`.
fn list(cells: &Cells) -> Option<CellIdentifierList> {
    let mut list = empty(cells.discr)?;
    for values in &cells.cells {
        match (&mut list, cell(cells.discr, values)?) {
            (CellIdentifierList::Cgi(l), CellIdentifier::Cgi(c)) => l.push(c),
            (CellIdentifierList::LacCi(l), CellIdentifier::LacCi(c)) => l.push(c),
            (CellIdentifierList::Ci(l), CellIdentifier::Ci(c)) => l.push(c),
            (CellIdentifierList::Lai(l), CellIdentifier::Lai(c)) => l.push(c),
            (CellIdentifierList::Lac(l), CellIdentifier::Lac(c)) => l.push(c),
            (CellIdentifierList::Sai(l), CellIdentifier::Sai(c)) => l.push(c),
            (CellIdentifierList::CgiPs(l), CellIdentifier::CgiPs(c)) => l.push(c),
            (CellIdentifierList::NoCell, CellIdentifier::NoCell)
            | (CellIdentifierList::Bss, CellIdentifier::Bss) => {}
            other => panic!("{other:?}"),
        }
    }
    Some(list)
}

/// Octets of one cell in a BSSMAP element, from the figures in TS 48.008 3.2.2.17 and
/// 3.2.2.27, or `None` for a kind neither Rust nor C has.
fn octets(discr: u32) -> Option<usize> {
    Some(match discr {
        0 | 11 => 7,
        1 => 4,
        2 | 5 => 2,
        3 | 6 => 0,
        4 => 5,
        _ => return None,
    })
}

fn message() -> Msgb {
    Msgb::new(1200).unwrap()
}

#[test]
fn fixture_is_well_formed() {
    let total: usize = fixture::SECTIONS.iter().map(|(_, count)| count).sum();
    assert_eq!(fixture::validate(FIXTURE).len(), total);
    fixture::check_corruptions(FIXTURE);
}

#[test]
fn names_match_c() {
    replay(&["discr_name", "cell_name", "list_name"], |record| {
        match &record.body {
            Body::DiscrName { value, text } => {
                assert_eq!(gsm0808_cell_id_discr_name(*value), *text);
                let kind = CellIdentifierKind::from_code(*value as u8);
                if let Some(kind) = kind.filter(|kind| *kind != CellIdentifierKind::Plmn) {
                    assert_eq!(kind.to_string(), *text);
                } else {
                    assert!(text.starts_with("unknown"), "{value}");
                }
            }
            Body::CellName { cell, text } => {
                assert_eq!(gsm0808_cell_id_name(&c_cell(cell)), *text);
                match one(cell) {
                    Some(id) => assert_eq!(id.to_string(), *text),
                    None => assert!(UTRAN.contains(&cell.discr)),
                }
            }
            Body::ListName {
                list: cells,
                size,
                rc,
                text,
            } => {
                let mut buf = vec![GUARD; size + 4];
                let c = c_list(cells);
                assert_eq!(gsm0808_cell_id_list_name_buf(&mut buf[..*size], &c), *rc);
                if *size > 0 {
                    assert_eq!(buf[..text.len()], *text.as_bytes());
                    assert_eq!(buf[text.len()], 0);
                    assert!(buf[text.len() + 1..].iter().all(|byte| *byte == GUARD));
                } else {
                    assert_eq!(buf, [GUARD; 4]);
                }
                if *size == 1024 {
                    assert_eq!(gsm0808_cell_id_list_name(&c), *text);
                }
                let name = list(cells).unwrap().to_string();
                assert_eq!(name.len() as i32, *rc);
                assert!(name.starts_with(text));
            }
            _ => return false,
        }
        true
    });
}

#[test]
fn single_values_match_c() {
    replay(&["item_decode", "item_encode"], |record| {
        match &record.body {
            Body::ItemDecode {
                input,
                rc,
                cell: cells,
            } => {
                let mut id = Gsm0808CellIdU::default();
                assert_eq!(gsm0808_decode_cell_id_u(&mut id, cells.discr, input), *rc);
                let kind = CellIdentifierKind::from_code(cells.discr as u8);
                let decoded = kind.map(|kind| CellIdentifier::decode_cell(kind, input));
                if *rc == 0 {
                    assert_eq!(id, c_cell(cells).id);
                    match one(cells) {
                        Some(expected) => assert_eq!(decoded, Some(Ok(expected))),
                        // LB-016: C takes hex digits in a PLMN.
                        None => {
                            assert!(input.starts_with(&[0xaa; 3]));
                            assert!(matches!(decoded, Some(Err(CellIdentifierError::Plmn(_)))));
                        }
                    }
                } else {
                    assert_eq!(id, Gsm0808CellIdU::default());
                    assert!(matches!(
                        decoded,
                        None | Some(Err(CellIdentifierError::Truncated
                            | CellIdentifierError::UnsupportedKind(_)))
                    ));
                }
            }
            Body::ItemEncode { cell, out } => {
                let mut msg = message();
                let c = c_cell(cell);
                gsm0808_msgb_put_cell_id_u(&mut msg, c.id_discr, &c.id).unwrap();
                assert_eq!(msg.data(), out);
                assert_eq!(one(cell).unwrap().encode_cell(), *out);
            }
            _ => return false,
        }
        true
    });
}

#[test]
fn elements_encode_as_in_c_unless_too_long() {
    let mut too_long = 0;
    let mut wrapped_result = 0;
    replay(&["list_encode", "cell_encode"], |record| {
        let mut msg = message();
        match &record.body {
            Body::ListEncode {
                list: cells,
                rc,
                out,
            } => {
                let encoded = gsm0808_enc_cell_id_list2(&mut msg, &c_list(cells));
                let preferred = list(cells).unwrap().encode();
                let needs_cells = ![3, 6].contains(&cells.discr);
                if out.len() > 257 {
                    // LB-061: C's length octet wraps.
                    too_long += 1;
                    assert_ne!(usize::from(out[1]), out.len() - 2);
                    assert_eq!(encoded, Err(CellIdEncodeError::Tlv(TlvError::ValueTooLong)));
                    assert!(msg.data().is_empty());
                    assert_eq!(preferred, Err(CellIdentifierError::TooLong));
                    return true;
                }
                if out.len() > 255 {
                    // LB-061: C's result wraps, though the element is right.
                    wrapped_result += 1;
                    assert_eq!(*rc, 1);
                }
                assert_eq!(encoded, Ok(out.len() as u16));
                assert_eq!(msg.data(), out);
                if needs_cells && cells.cells.is_empty() {
                    assert_eq!(preferred, Err(CellIdentifierError::NoCells));
                } else {
                    assert_eq!(preferred.unwrap(), out[2..]);
                }
            }
            Body::CellEncode { cell, rc, out } => {
                let encoded = gsm0808_enc_cell_id(&mut msg, &c_cell(cell));
                assert_eq!(encoded, Ok(u16::from(*rc)));
                assert_eq!(msg.data(), out);
                assert_eq!(one(cell).unwrap().encode(), out[2..]);
            }
            _ => return false,
        }
        true
    });
    assert_eq!((too_long, wrapped_result), (10, 2));
}

#[test]
fn lists_decode_as_in_c() {
    replay(&["list_decode"], |record| {
        let Body::ListDecode {
            input,
            rc,
            kept,
            list: cells,
        } = &record.body
        else {
            return false;
        };
        let before = Gsm0808CellIdList2 {
            id_discr: 77,
            id_list: vec![Gsm0808CellIdU::default()],
        };
        let mut c = before.clone();
        assert_eq!(gsm0808_dec_cell_id_list2(&mut c, input), *rc);
        assert_eq!(c, if *kept { before } else { c_list(cells) });

        let expected = match input.first().map(|octet| octet & 0x0f) {
            None => Err(CellIdentifierError::Truncated),
            Some(kind) => match octets(kind.into()) {
                None => Err(CellIdentifierError::UnsupportedKind(kind)),
                // TD-012: C takes most lists without a cell.
                Some(size) if input.len() <= size => Err(CellIdentifierError::Truncated),
                Some(_) => Ok(list(cells).unwrap()),
            },
        };
        assert_eq!(CellIdentifierList::decode(input), expected, "{input:02x?}");
        true
    });
}

#[test]
fn cells_decode_as_in_c_but_ignore_additional_octets() {
    let records = fixture::validate(FIXTURE);
    let mut additional = 0;
    replay(&["cell_decode"], |record| {
        let Body::CellDecode {
            input,
            rc,
            cell: cells,
        } = &record.body
        else {
            return false;
        };
        let mut c = Gsm0808CellId::default();
        let result = gsm0808_dec_cell_id(&mut c, input);
        let preferred = CellIdentifier::decode(input);
        let size = input
            .first()
            .and_then(|octet| octets((octet & 0x0f).into()));
        match size {
            // LB-067: C refuses the cell when what follows is as long as another.
            Some(size) if *rc == EINVAL && input.len() > size => {
                additional += 1;
                assert!(input.len() > 2 * size);
                // The same octets without the additional ones and the spare bits, which C
                // decodes.
                let plain = [&[input[0] & 0x0f], &input[1..=size]].concat();
                let cell = records
                    .iter()
                    .find_map(|record| match &record.body {
                        Body::CellDecode { input, cell, .. } if *input == plain => Some(cell),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(result, 1 + size as i32);
                assert_eq!(c, c_cell(cell));
                assert_eq!(preferred, Ok(one(cell).unwrap()));
            }
            _ => {
                assert_eq!(result, *rc, "{input:02x?}");
                if *rc > 0 {
                    assert_eq!(c, c_cell(cells));
                    assert_eq!(preferred, Ok(one(cells).unwrap()));
                } else {
                    assert_eq!(c, Gsm0808CellId::default());
                    assert!(preferred.is_err());
                }
            }
        }
        true
    });
    assert!(additional > 0);
}

#[test]
fn adding_to_lists_matches_c_apart_from_the_rac() {
    let mut racs = 0;
    replay(&["list_add", "to_list"], |record| {
        match &record.body {
            Body::ListAdd {
                dst,
                src,
                rc,
                result,
            } => {
                let mut c = c_list(dst);
                let added = gsm0808_cell_id_list_add(&mut c, &c_list(src));
                let mut preferred = list(dst).unwrap();
                let outcome = preferred.add(&list(src).unwrap());
                if dst.discr == 128 && *rc == 0 && dst.cells != src.cells && !src.cells.is_empty() {
                    // LB-066: C drops a CGI-PS that differs only in the RAC.
                    racs += 1;
                    let [old, new] = [&dst.cells[0], &src.cells[0]];
                    assert!(old[..4] == new[..4] && old[4] != new[4] && old[5] == new[5]);
                    let both = Cells {
                        discr: 128,
                        cells: vec![old.clone(), new.clone()],
                    };
                    assert_eq!((added, c), (1, c_list(&both)));
                    assert_eq!((outcome, preferred), (Ok(1), list(&both).unwrap()));
                    return true;
                }
                assert_eq!((added, c), (*rc, c_list(result)));
                match *rc {
                    EINVAL => {
                        assert_eq!(outcome, Err(CellIdentifierError::KindMismatch));
                        assert_eq!(preferred, list(dst).unwrap());
                    }
                    // Only C's array is full. The element's length is checked when encoding.
                    -28 => assert!(outcome.unwrap() > result.cells.len() - dst.cells.len()),
                    rc => {
                        assert_eq!(outcome, Ok(rc as usize));
                        assert_eq!(preferred, list(result).unwrap());
                    }
                }
            }
            Body::ToList { src, list: cells } => {
                let mut c = Gsm0808CellIdList2::default();
                gsm0808_cell_id_to_list(&mut c, src.as_ref().map(c_cell).as_ref());
                assert_eq!(c, c_list(cells));
                if let Some(cell) = src.as_ref().and_then(one) {
                    assert_eq!(CellIdentifierList::from(cell), list(cells).unwrap());
                }
            }
            _ => return false,
        }
        true
    });
    assert_eq!(racs, 2);
}

/// The PLMN and LAC before the cells of the segments here: 262-42 and 0x1234.
const LAI_OCTETS: [u8; 5] = [0x62, 0xf2, 0x24, 0x12, 0x34];

fn segment_lai() -> Lai {
    lai(&[262, 42, 0, 0x1234]).unwrap()
}

/// The preferred cells of a segment, or `None` for the kinds a segment doesn't have.
fn segment_cells(cells: &Cells) -> Option<SegmentCells> {
    Some(match list(cells)? {
        CellIdentifierList::Cgi(cells) => SegmentCells::Cgi(cells),
        CellIdentifierList::LacCi(cells) => SegmentCells::LacCi {
            plmn: segment_lai().plmn,
            cells,
        },
        CellIdentifierList::Ci(cells) => SegmentCells::Ci {
            lai: segment_lai(),
            cells,
        },
        CellIdentifierList::NoCell => SegmentCells::NoCell,
        CellIdentifierList::Lai(cells) => SegmentCells::Lai(cells),
        CellIdentifierList::Lac(cells) => SegmentCells::Lac(cells),
        CellIdentifierList::Bss => SegmentCells::Bss,
        CellIdentifierList::Sai(_) | CellIdentifierList::CgiPs(_) => return None,
    })
}

#[test]
fn segments_encode_as_the_specification_has_them() {
    replay(&["segment_encode"], |record| {
        let Body::SegmentEncode {
            ie_type,
            last,
            number,
            list: cells,
            out,
            ..
        } = &record.body
        else {
            return false;
        };
        // LB-062: C puts the identifier and length of a list into the segment.
        assert_eq!(out[3], 0x1a);
        assert_eq!(out[4], (out.len() - 5) as u8);
        // LB-064: it has the sequence octet in every element.
        assert_eq!(out[2], last << 4 | number);
        let plain = *ie_type == 0x6d;
        let sequence = if plain { &out[2..3] } else { &[][..] };
        // What C wrote of the cells, after the discriminator, is right for most kinds.
        let body = &out[6..];

        let mut msg = message();
        let c = Gsm0808CellIdListSegment {
            seq_last: *last,
            seq_number: *number,
            cil: c_list(cells),
        };
        let encoded = gsm0808_enc_cell_id_list_segment(&mut msg, *ie_type, &c);
        let value = [sequence, &out[5..]].concat();
        if [1, 2].contains(&cells.discr) {
            // LB-063: C leaves out the PLMN or LAI that the cells share.
            assert_eq!(encoded, Err(CellIdEncodeError::Kind(cells.discr)));
            assert!(msg.data().is_empty());
        } else if value.len() > 255 {
            assert_eq!(encoded, Err(CellIdEncodeError::Tlv(TlvError::ValueTooLong)));
            assert!(msg.data().is_empty());
        } else {
            assert_eq!(encoded, Ok(2 + value.len() as u16));
            assert_eq!(msg.data()[..2], [*ie_type, value.len() as u8]);
            assert_eq!(msg.data()[2..], value);
        }

        let Some(segment) = segment_cells(cells) else {
            assert!([11, 128].contains(&cells.discr));
            return true;
        };
        let encoded = if plain {
            CellIdentifierListSegment {
                last: *last,
                number: *number,
                cells: segment,
            }
            .encode()
        } else {
            segment.encode()
        };
        let shared = match cells.discr {
            1 => &LAI_OCTETS[..3],
            2 => &LAI_OCTETS[..],
            _ => &[],
        };
        if *number > 15 {
            assert_eq!(encoded, Err(CellIdentifierError::Sequence(*number)));
        } else if cells.cells.is_empty() && ![3, 6].contains(&cells.discr) {
            assert_eq!(encoded, Err(CellIdentifierError::NoCells));
        } else if value.len() > 255 {
            assert_eq!(encoded, Err(CellIdentifierError::TooLong));
        } else {
            let expected = [sequence, &[cells.discr as u8], shared, body].concat();
            assert_eq!(encoded.unwrap(), expected);
        }
        true
    });
}

/// The cells of the whole segments with the source `spec`, read by hand from the layouts in
/// TS 48.008 3.2.2.27a. The first octet of each is 0x21.
fn spec_segments() -> [(usize, SegmentCells); 8] {
    let lai = segment_lai();
    let other = Lai { lac: 0x4321, ..lai };
    let cell = |ci| LacCi { lac: 0x1234, ci };
    let plmn = Plmn::new(Mcc::new(310).unwrap(), Mnc::new(410, true).unwrap());
    [
        (
            16,
            SegmentCells::Cgi([5, 6].map(|ci| Cgi { lai, ci }).into()),
        ),
        (
            13,
            SegmentCells::LacCi {
                plmn: lai.plmn,
                cells: vec![cell(5), cell(6)],
            },
        ),
        (
            11,
            SegmentCells::Ci {
                lai,
                cells: vec![5, 6],
            },
        ),
        (2, SegmentCells::NoCell),
        (12, SegmentCells::Lai(vec![lai, other])),
        (6, SegmentCells::Lac(vec![0x1234, 0x4321])),
        (2, SegmentCells::Bss),
        (8, SegmentCells::Plmn(vec![lai.plmn, plmn])),
    ]
}

#[test]
fn segments_decode_as_the_specification_has_them() {
    let mut whole = 0;
    replay(&["segment_decode"], |record| {
        let Body::SegmentDecode {
            input,
            rc,
            last,
            number,
            list: cells,
        } = &record.body
        else {
            return false;
        };
        let mut c = Gsm0808CellIdListSegment {
            seq_last: GUARD,
            seq_number: GUARD,
            ..Default::default()
        };
        let result = gsm0808_dec_cell_id_list_segment(&mut c, input);
        assert_eq!((c.seq_last, c.seq_number), (*last, *number));
        let preferred = CellIdentifierListSegment::decode(input);
        let kind = input.get(1).map(|octet| octet & 0x0f);

        if record.source == Source::Encoder {
            // LB-062: C can't read its own segments, and nothing else should either.
            assert_eq!((*rc, result), (EINVAL, EINVAL));
            assert!(preferred.is_err());
            return true;
        }
        if matches!(kind, Some(1 | 2)) {
            // LB-063: C reads the shared PLMN or LAI as cells. Its struct can't hold it.
            assert_eq!(result, EINVAL);
            assert_eq!(c.cil, Gsm0808CellIdList2::default());
        } else {
            assert_eq!(result, *rc);
            assert_eq!(c.cil, c_list(cells));
        }
        match &preferred {
            Ok(segment) => {
                assert_eq!((segment.last, segment.number), (*last, *number));
                if !matches!(kind, Some(1 | 2 | 7)) {
                    assert_eq!(Some(&segment.cells), segment_cells(cells).as_ref());
                }
            }
            Err(CellIdentifierError::Truncated) => {}
            Err(CellIdentifierError::UnsupportedKind(code)) => {
                assert_eq!(Some(*code), kind);
                assert!(*code >= 8);
            }
            Err(error) => panic!("{error} for {input:02x?}"),
        }
        if record.source == Source::Spec
            && let Some(kind) = kind
        {
            let (len, expected) = &spec_segments()[usize::from(kind)];
            if input.len() == *len {
                whole += 1;
                assert_eq!(preferred.as_ref().map(|s| &s.cells), Ok(expected));
                assert_eq!(preferred.unwrap().encode().unwrap(), *input);
            }
        }
        true
    });
    assert_eq!(whole, 8);
}

#[test]
fn matching_agrees_with_c_apart_from_the_sac_and_rac() {
    let mut wrong = 0;
    // LB-065: two SAIs that differ in the SAC alone, or two CGI-PSs in the RAC.
    let ignored = |discr: [u32; 2], a: &[u16], b: &[u16]| {
        a != b && (discr == [11, 11] && a[..4] == b[..4])
            || (discr == [128, 128] && a[..4] == b[..4] && a[4] != b[4] && a[5] == b[5])
    };
    replay(&["match", "list_match"], |record| {
        match &record.body {
            Body::Match {
                a,
                b,
                matches,
                exact,
            } => {
                let (mut matches, mut exact) = (*matches, *exact);
                if ignored([a.discr, b.discr], &a.cells[0], &b.cells[0]) {
                    wrong += 1;
                    assert!(matches && exact);
                    (matches, exact) = (false, false);
                }
                let [c_a, c_b] = [a, b].map(c_cell);
                assert_eq!(gsm0808_cell_ids_match(&c_a, &c_b, false), matches);
                assert_eq!(gsm0808_cell_ids_match(&c_a, &c_b, true), exact);
                if let (Some(a), Some(b)) = (one(a), one(b)) {
                    assert_eq!(a.matches(&b), matches, "{a} {b}");
                    assert_eq!(a == b, exact, "{a} {b}");
                }
            }
            Body::ListMatch {
                cell: id,
                list: cells,
                matches,
                exact,
            } => {
                let expected = [matches, exact].map(|indices| {
                    let mut indices = indices.clone();
                    indices.retain(|index| {
                        !ignored([id.discr, cells.discr], &id.cells[0], &cells.cells[*index])
                    });
                    indices
                });
                let (c, c_cells) = (c_cell(id), c_list(cells));
                for (exact, expected) in [false, true].into_iter().zip(&expected) {
                    let found: Vec<_> = (0..)
                        .map(|nr| gsm0808_cell_id_matches_list(&c, &c_cells, nr, exact))
                        .take_while(|index| *index != -1)
                        .map(|index| index as usize)
                        .collect();
                    assert_eq!(found, *expected);
                }
                if let Some(cell) = one(id) {
                    let cells = list(cells).unwrap();
                    assert_eq!(cells.matching(&cell).collect::<Vec<_>>(), expected[0]);
                    let equal = cells.iter().enumerate().filter(|(_, entry)| *entry == cell);
                    assert_eq!(equal.map(|(i, _)| i).collect::<Vec<_>>(), expected[1]);
                }
            }
            _ => return false,
        }
        true
    });
    assert_eq!(wrong, 4);
}

#[test]
fn cgi_conversions_match_c() {
    fn c_cgi(cells: &Cells) -> OsmoCellGlobalId {
        let id = c_cell(cells).id;
        OsmoCellGlobalId {
            lai: id.lai,
            cell_identity: id.ci,
        }
    }
    fn cgi(cells: &Cells) -> Cgi {
        match one(cells) {
            Some(CellIdentifier::Cgi(cgi)) => cgi,
            other => panic!("{other:?}"),
        }
    }
    let base = Cells {
        discr: 0,
        cells: vec![vec![777, 7, 1, 7777, 7777]],
    };
    replay(&["to_cgi", "from_cgi"], |record| {
        match &record.body {
            Body::ToCgi {
                cell,
                rc,
                cgi: expected,
            } => {
                let mut c = c_cgi(&base);
                assert_eq!(gsm0808_cell_id_to_cgi(&mut c, &c_cell(cell)), *rc);
                assert_eq!(c, c_cgi(expected));
                if let Some(cell) = one(cell) {
                    let mut updated = cgi(&base);
                    cell.update_cgi(&mut updated);
                    assert_eq!(updated, cgi(expected));
                    let parts = i32::from(cell.lai().is_some()) * OSMO_CGI_PART_PLMN
                        + i32::from(cell.lac().is_some()) * OSMO_CGI_PART_LAC
                        + i32::from(cell.ci().is_some()) * OSMO_CGI_PART_CI;
                    assert_eq!(parts, *rc);
                }
            }
            Body::FromCgi {
                cgi: from,
                cell: cells,
            } => {
                let mut c = Gsm0808CellId::default();
                gsm0808_cell_id_from_cgi(&mut c, cells.discr, &c_cgi(from));
                assert_eq!(c, c_cell(cells));
                let made = CellIdentifierKind::from_code(cells.discr as u8)
                    .and_then(|kind| CellIdentifier::from_cgi(kind, &cgi(from)));
                // TD-014: C makes up a SAC or RAC of 0.
                let made_up = [11, 128].contains(&cells.discr);
                assert_eq!(made, one(cells).filter(|_| !made_up));
            }
            _ => return false,
        }
        true
    });
}

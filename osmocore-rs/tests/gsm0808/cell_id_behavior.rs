//! Cell identifier behavior that C has no observations of.

use osmocore_rs::base::msgb::Msgb;
use osmocore_rs::compat::gsm0808::*;
use osmocore_rs::gsm::gsm0808::{
    CellIdentifier, CellIdentifierError, CellIdentifierKind, CellIdentifierList,
    CellIdentifierListSegment, SegmentCells,
};
use osmocore_rs::gsm::gsm23003::{Cgi, CgiPs, LacCi, Lai, Mcc, Mnc, Plmn, Rai, Sai};

fn lai() -> Lai {
    Lai {
        plmn: Plmn::new(Mcc::new(310).unwrap(), Mnc::new(410, true).unwrap()),
        lac: 0xfffe,
    }
}

#[test]
fn every_kind_round_trips_at_its_longest() {
    let cis = |count: u16| (0..count).collect::<Vec<_>>();
    for (longest, list) in [
        (
            36,
            CellIdentifierList::Cgi(
                cis(36)
                    .into_iter()
                    .map(|ci| Cgi { lai: lai(), ci })
                    .collect(),
            ),
        ),
        (
            63,
            CellIdentifierList::LacCi(cis(63).into_iter().map(|ci| LacCi { lac: 1, ci }).collect()),
        ),
        (127, CellIdentifierList::Ci(cis(127))),
        (127, CellIdentifierList::Lac(cis(127))),
        (
            50,
            CellIdentifierList::Lai(
                cis(50)
                    .into_iter()
                    .map(|lac| Lai { lac, ..lai() })
                    .collect(),
            ),
        ),
        (
            36,
            CellIdentifierList::Sai(
                cis(36)
                    .into_iter()
                    .map(|sac| Sai { lai: lai(), sac })
                    .collect(),
            ),
        ),
        (0, CellIdentifierList::NoCell),
        (0, CellIdentifierList::Bss),
    ] {
        assert_eq!(list.len(), longest);
        let value = list.encode().unwrap();
        assert_eq!(CellIdentifierList::decode(&value), Ok(list.clone()));
        assert_eq!(list.iter().count(), longest);
        for cell in list.iter() {
            assert_eq!(CellIdentifier::decode(&cell.encode()), Ok(cell));
        }
    }
}

#[test]
fn a_cgi_ps_is_sent_as_its_cgi() {
    let cell = CgiPs {
        rai: Rai { lai: lai(), rac: 9 },
        ci: 7,
    };
    let cgi = CellIdentifier::Cgi(Cgi { lai: lai(), ci: 7 });
    assert_eq!(CellIdentifier::CgiPs(cell).encode(), cgi.encode());
    assert_eq!(
        CellIdentifierList::CgiPs(vec![cell]).encode(),
        CellIdentifierList::from(cgi).encode()
    );
    let octets = CellIdentifier::CgiPs(cell).encode_cell();
    assert_eq!(octets, [0x13, 0x00, 0x14, 0xff, 0xfe, 9, 0, 7]);
    assert_eq!(
        CellIdentifier::decode_cell(CellIdentifierKind::CgiPs, &octets),
        Ok(CellIdentifier::CgiPs(cell))
    );
}

#[test]
fn segments_round_trip_in_both_forms() {
    for cells in [
        SegmentCells::Cgi(vec![Cgi { lai: lai(), ci: 1 }]),
        SegmentCells::LacCi {
            plmn: lai().plmn,
            cells: vec![LacCi { lac: 1, ci: 2 }; 62],
        },
        SegmentCells::Ci {
            lai: lai(),
            cells: vec![3; 124],
        },
        SegmentCells::NoCell,
        SegmentCells::Lai(vec![lai(); 50]),
        SegmentCells::Lac(vec![4; 126]),
        SegmentCells::Bss,
        SegmentCells::Plmn(vec![lai().plmn; 84]),
    ] {
        let value = cells.encode().unwrap();
        assert_eq!(SegmentCells::decode(&value), Ok(cells.clone()));
        let segment = CellIdentifierListSegment {
            last: 15,
            number: 14,
            cells,
        };
        let numbered = segment.encode().unwrap();
        assert_eq!(numbered, [&[0xfe][..], &value].concat());
        assert_eq!(CellIdentifierListSegment::decode(&numbered), Ok(segment));
    }
}

#[test]
fn segments_cut_off_in_the_shared_values_are_refused() {
    // The PLMN is 3 octets and the LAI 5, and a cell has to follow.
    for (kind, len) in [(1, 7), (2, 7)] {
        let value = [kind, 0x13, 0x00, 0x14, 0xff, 0xfe, 0, 7];
        assert!(SegmentCells::decode(&value).is_ok());
        for cut in 0..=len {
            assert_eq!(
                SegmentCells::decode(&value[..cut]),
                Err(CellIdentifierError::Truncated)
            );
        }
    }
    for (last, number, wrong) in [(16, 0, 16), (0, 255, 255)] {
        let segment = CellIdentifierListSegment {
            last,
            number,
            cells: SegmentCells::Bss,
        };
        assert_eq!(segment.encode(), Err(CellIdentifierError::Sequence(wrong)));
    }
}

#[test]
fn a_list_takes_the_kind_of_the_first_added() {
    let lacs = CellIdentifierList::Lac(vec![1, 1, 2]);
    for mut list in [CellIdentifierList::NoCell, CellIdentifierList::Ci(vec![])] {
        assert_eq!(list.add(&lacs), Ok(2));
        assert_eq!(list, CellIdentifierList::Lac(vec![1, 2]));
    }
    let mut bss = CellIdentifierList::Bss;
    assert_eq!(bss.add(&lacs), Err(CellIdentifierError::KindMismatch));
    assert_eq!(bss, CellIdentifierList::Bss);
}

#[test]
fn compat_encoders_write_nothing_when_they_fail() {
    let mut msg = Msgb::new(5).unwrap();
    let lac = Gsm0808CellId {
        id_discr: CELL_IDENT_LAC,
        ..Default::default()
    };
    let cgi = Gsm0808CellId::default();
    assert!(matches!(
        gsm0808_enc_cell_id(&mut msg, &cgi),
        Err(CellIdEncodeError::Tlv(_))
    ));
    // C aborts for these.
    for kind in [7, 8, 9, 10, 12, 423] {
        let cell = Gsm0808CellId {
            id_discr: kind,
            ..Default::default()
        };
        let error = Err(CellIdEncodeError::Kind(kind));
        assert_eq!(gsm0808_enc_cell_id(&mut msg, &cell), error);
        assert_eq!(
            gsm0808_msgb_put_cell_id_u(&mut msg, kind, &cell.id),
            Err(CellIdEncodeError::Kind(kind))
        );
    }
    assert!(msg.data().is_empty());
    assert_eq!(gsm0808_enc_cell_id(&mut msg, &lac), Ok(5));
    assert_eq!(msg.data(), [0x05, 0x03, 0x05, 0x00, 0x00]);
}

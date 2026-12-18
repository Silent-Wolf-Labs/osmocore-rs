use crate::protocol_fixture::{self as fixture, Body, GUARD, Gcr, Record, Source, Table};
use osmocore_rs::base::msgb::Msgb;
use osmocore_rs::compat::gsm0808::*;
use osmocore_rs::compat::gsm29205::*;
use osmocore_rs::compat::tlv::tlv_parse;
use osmocore_rs::gsm::gsm0808::{Cause, ElementId, FieldElementId};
use osmocore_rs::gsm::gsm29205::GlobalCallReference;
use osmocore_rs::gsm::tlv::{TlvDef, TlvDefinition, TlvParsed, TlvType};

const FIXTURE: &str = include_str!("../compatibility/vectors/gsm0808/protocol_vectors.ndjson");

/// Elements C's table gives the wrong format, with C's format and the one TS 48.008 gives
/// (LB-055 and LB-056).
const WRONG_FORMATS: [(ElementId, TlvDef, TlvDef); 5] = [
    (
        ElementId::ConnectionReleaseRequested,
        TlvDef::new(TlvType::Tv),
        TlvDef::new(TlvType::T),
    ),
    (
        ElementId::LclsCorrelationNotNeeded,
        TlvDef::new(TlvType::Tv),
        TlvDef::new(TlvType::T),
    ),
    (
        ElementId::LclsBreakRequest,
        TlvDef::new(TlvType::Tv),
        TlvDef::new(TlvType::T),
    ),
    (
        ElementId::ResourceAvailable,
        TlvDef::fixed(21),
        TlvDef::fixed(20),
    ),
    (
        ElementId::TraceReference,
        TlvDef::new(TlvType::Tv),
        TlvDef::fixed(2),
    ),
];

fn records() -> Vec<Record> {
    fixture::validate(FIXTURE)
}

/// Runs `check` on every record it takes, and expects it to take `count`.
fn replay(count: usize, mut check: impl FnMut(&Record) -> bool) {
    let checked = records().iter().filter(|record| check(record)).count();
    assert_eq!(checked, count);
}

fn definition(table: Table) -> &'static TlvDefinition {
    match table {
        Table::Bssmap => gsm0808_att_tlvdef(),
        Table::FieldElements => &GSM0808_OLD_BSS_TO_NEW_BSS_INFO_ATT_TLVDEF,
    }
}

/// C's `enum tlv_type`.
fn tlv_def(kind: u8, fixed_len: u8) -> TlvDef {
    TlvDef {
        kind: [
            TlvType::None,
            TlvType::Fixed,
            TlvType::T,
            TlvType::Tv,
            TlvType::Tlv,
            TlvType::Tl16v,
            TlvType::Tvlv,
            TlvType::SingleTv,
            TlvType::VtvlvGan,
        ][usize::from(kind)],
        fixed_len,
    }
}

/// The table C has.
fn c_definition(table: Table) -> TlvDefinition {
    let mut definition = TlvDefinition::new();
    for record in records() {
        if let Body::Definition {
            table: recorded,
            tag,
            kind,
            fixed_len,
        } = record.body
            && recorded == table
        {
            definition.set(tag, tlv_def(kind, fixed_len));
        }
    }
    definition
}

#[test]
fn fixture_is_well_formed() {
    let total: usize = fixture::SECTIONS.iter().map(|(_, count)| count).sum();
    assert_eq!(records().len(), total);
    fixture::check_corruptions(FIXTURE);
}

#[test]
fn definitions_match_c_apart_from_its_bugs() {
    let c = c_definition(Table::Bssmap);
    for tag in 0..=255 {
        let expected = match WRONG_FORMATS.iter().find(|(id, ..)| id.code() == tag) {
            Some((_, wrong, right)) => {
                assert_eq!(c.get(tag), *wrong, "{tag:#04x}");
                *right
            }
            None => c.get(tag),
        };
        assert_eq!(gsm0808_att_tlvdef().get(tag), expected, "{tag:#04x}");
        assert_eq!(
            ElementId::from_code(tag).map_or(TlvDef::default(), ElementId::def),
            expected
        );
    }

    // C leaves field elements it doesn't know undefined, so they can't be skipped (LB-057).
    let c = c_definition(Table::FieldElements);
    for tag in 0..=255 {
        let expected = match FieldElementId::from_code(tag) {
            Some(id) => {
                assert_eq!(id.def(), c.get(tag), "{tag:#04x}");
                c.get(tag)
            }
            None => {
                assert_eq!(c.get(tag), TlvDef::default(), "{tag:#04x}");
                TlvDef::new(TlvType::Tlv)
            }
        };
        assert_eq!(definition(Table::FieldElements).get(tag), expected);
    }
}

#[test]
fn names_match_c() {
    replay(2816 + 512, |record| {
        let (actual, text) = match &record.body {
            Body::Name { table, value, text } => {
                let value = *value;
                let name = match table.as_str() {
                    "bssap" => gsm0808_bssap_name(value),
                    "bssmap" => gsm0808_bssmap_name(value),
                    "cause" => gsm0808_cause_name(value),
                    "cause_class" => gsm0808_cause_class_name(value),
                    "dlci_sapi" => gsm0406_dlci_sapi_name(value),
                    "lcls_config" => gsm0808_lcls_config_name(value),
                    "lcls_control" => gsm0808_lcls_control_name(value),
                    "lcls_status" => gsm0808_lcls_status_name(value),
                    "speech_codec_type" => gsm0808_speech_codec_type_name(value),
                    "permitted_speech" => gsm0808_permitted_speech_name(value),
                    "chosen_enc_alg" => gsm0808_chosen_enc_alg_name(value),
                    other => panic!("unknown table {other}"),
                };
                (name.into_owned(), text)
            }
            Body::Location {
                octet: true,
                value,
                text,
            } => (gsm0808_diagnostics_octet_location_str(*value), text),
            Body::Location { value, text, .. } => {
                (gsm0808_diagnostics_bit_location_str(*value), text)
            }
            _ => return false,
        };
        // C misspells one message (LB-059).
        assert_eq!(actual, text.replace("CIRC GORUP", "CIRC GROUP"));
        true
    });
}

#[test]
fn cause_classes_match_c() {
    replay(256, |record| {
        let Body::CauseClass { cause, class, ext } = record.body else {
            return false;
        };
        assert_eq!(gsm0808_cause_class(cause), class);
        assert_eq!(gsm0808_cause_ext(cause), ext);
        if let Some(cause) = Cause::from_octet(cause) {
            assert_eq!(cause.class().code(), class);
        }
        true
    });
}

#[test]
fn cause_encoding_matches_c() {
    replay(2298, |record| {
        let Body::CauseEncode { cause, rc, ref out } = record.body else {
            return false;
        };
        let mut msg = Msgb::new(64).unwrap();
        assert_eq!(gsm0808_enc_cause(&mut msg, cause), Ok(rc));
        assert_eq!(msg.data(), out);

        // Where C writes a whole cause, the preferred type is the same.
        let [high, low] = cause.to_be_bytes();
        let preferred = match high {
            0 => Cause::from_octet(low),
            _ => Cause::decode(&[high, low])
                .ok()
                .filter(|c| c.octet().is_none()),
        };
        if let Some(preferred) = preferred {
            assert_eq!(preferred.encode(), out[2..]);
        }
        true
    });
}

#[test]
fn cause_decoding_matches_c_apart_from_its_bugs() {
    let mut cut_off = 0;
    let mut additional = 0;
    replay(779, |record| {
        let Body::CauseGet { ref value, rc } = record.body else {
            return false;
        };
        let mut parsed = TlvParsed::new();
        parsed.set(ElementId::Cause.code(), value.as_deref());
        let expected = match value.as_deref() {
            // C takes the first octet of a two-octet cause alone as the cause (LB-058).
            Some([first @ 0x80..=0xff]) => {
                assert_eq!(rc, i32::from(*first));
                cut_off += 1;
                -74
            }
            // C refuses octets after a one-octet cause (LB-058). TS 48.008 3.1.19.3 ignores
            // them.
            Some([first @ 0..0x80, _, ..]) => {
                assert_eq!(rc, -22);
                additional += 1;
                i32::from(*first)
            }
            _ => rc,
        };
        assert_eq!(gsm0808_get_cause(&parsed), expected, "{value:02x?}");

        let preferred = value.as_deref().map(Cause::decode);
        match preferred {
            Some(Ok(cause)) => {
                let octet = cause.octet().or(cause.national_octet()).unwrap();
                assert_eq!(i32::from(octet), expected);
            }
            _ => assert!(expected < 0),
        }
        true
    });
    assert_eq!((cut_off, additional), (128, 256));
}

type Elements = Vec<(u8, Vec<u8>)>;

fn parse(definition: &TlvDefinition, input: &[u8]) -> (i32, Elements) {
    let mut parsed = TlvParsed::new();
    let rc = tlv_parse(&mut parsed, definition, input, 0, 0);
    let elements = parsed.iter().map(|ie| (ie.tag, ie.value.to_vec()));
    (rc, elements.collect())
}

/// The results TS 48.008 gives for the messages laid out as it has them, where C's tables
/// have the wrong format.
fn expected_from_spec(input: &[u8]) -> Option<(i32, Elements)> {
    let elements: &[(u8, &[u8])] = match input {
        // RESOURCE INDICATION. C takes the Cell Identifier's tag into Resource Available.
        [0x1c, ..] => &[
            (
                0x03,
                &[0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7, 0, 8, 0, 9, 0, 10],
            ),
            (0x05, &[0x02, 0x12, 0x34]),
            (0x1c, &[0x01]),
            (0x22, &[0x00, 0x10, 0x00, 0x20]),
        ],
        // MSC INVOKE TRACE. C takes half of the Trace Reference as a tag.
        [0x25, ..] => &[
            (0x25, &[0x01]),
            (0x26, b"abc"),
            (0x27, &[0x12, 0x34]),
            (0x28, &[0x00, 0x05]),
        ],
        // BLOCK. C expects a value after Connection Release Requested.
        [0x01, 0x00, 0x21, ..] => &[(0x01, &[0x00, 0x21]), (0x04, &[0x07]), (0x36, &[])],
        // Field elements, of which C stops at the unassigned one.
        [0x01, 0x01, 0x05, 0x40, ..] => &[(0x01, &[0x05]), (0x0d, &[0x00]), (0x40, &[0xaa, 0xbb])],
        _ => return None,
    };
    let elements: Elements = elements
        .iter()
        .map(|(tag, value)| (*tag, value.to_vec()))
        .collect();
    Some((elements.len() as i32, elements))
}

#[test]
fn parsing_matches_c_apart_from_its_tables() {
    let tables = [Table::Bssmap, Table::FieldElements].map(|table| (table, c_definition(table)));
    let mut corrected = 0;
    replay(1035, |record| {
        let Body::Parse {
            table,
            ref input,
            rc,
            ref elements,
        } = record.body
        else {
            return false;
        };
        let recorded = (rc, elements.clone());
        // With C's table, the parser gives C's result.
        let c = &tables.iter().find(|(t, _)| *t == table).unwrap().1;
        assert_eq!(parse(c, input), recorded, "{input:02x?}");

        let actual = parse(definition(table), input);
        if actual != recorded {
            corrected += 1;
        }
        match record.source {
            Source::Spec => {
                let expected = expected_from_spec(input).unwrap_or(recorded);
                assert_eq!(actual, expected);
            }
            // C's own messages parse, the flags at their ends included.
            Source::Builder => {
                assert!(actual.0 > 0);
                assert_eq!(actual.0 as usize, actual.1.len());
                let flag = match input.last() {
                    Some(0x8e) => vec![(0x8e, Vec::new())],
                    Some(0x8c) => vec![(0x8c, Vec::new())],
                    _ => Vec::new(),
                };
                assert_eq!(actual.1, [elements.clone(), flag].concat());
            }
            Source::Sweep | Source::Upstream => {
                // Only an element with a corrected format parses differently. The sweep's bytes
                // leave an unassigned 0x00 after the three of LastUsedEutranPlmnId.
                let wrong = match table {
                    Table::Bssmap => WRONG_FORMATS.iter().any(|(id, ..)| id.code() == input[0]),
                    Table::FieldElements => {
                        let id = FieldElementId::from_code(input[0]);
                        id.is_none() || id == Some(FieldElementId::LastUsedEutranPlmnId)
                    }
                };
                assert!(wrong || actual == recorded, "{input:02x?}");
            }
        }
        true
    });
    // Each corrected tag once alone and once with more, except that a fixed length and TV
    // fail alike for a tag alone; 236 unassigned field elements, and the one after
    // LastUsedEutranPlmnId; 4 messages of the
    // specification and 2 of C's builders.
    assert_eq!(corrected, 5 + 3 + 2 * 236 + 1 + 4 + 2);
}

fn c_gcr(gcr: &Gcr) -> OsmoGcrParsed {
    OsmoGcrParsed {
        net_len: gcr.net_len,
        net: gcr.net,
        node: gcr.node,
        cr: gcr.cr,
    }
}

fn preferred_gcr(gcr: &Gcr) -> Option<GlobalCallReference> {
    let net = gcr.net.get(..usize::from(gcr.net_len))?;
    GlobalCallReference::new(net, gcr.node, gcr.cr).ok()
}

#[test]
fn gcr_encoding_matches_c() {
    replay(11, |record| {
        let Body::GcrEncode {
            ref gcr,
            rc,
            ref out,
        } = record.body
        else {
            return false;
        };
        let mut msg = Msgb::new(64).unwrap();
        assert_eq!(osmo_enc_gcr(&mut msg, Some(&c_gcr(gcr))), Ok(rc));
        assert_eq!(msg.data(), out);
        let preferred = preferred_gcr(gcr).map(|gcr| gcr.encode());
        assert_eq!(preferred.unwrap_or_default(), *out);
        true
    });
}

#[test]
fn gcr_decoding_matches_c_apart_from_its_bug() {
    let mut wrong_node_len = 0;
    replay(2359, |record| {
        let Body::GcrDecode {
            ref input,
            rc,
            ref gcr,
        } = record.body
        else {
            return false;
        };
        let mut expected = (rc, c_gcr(gcr));
        // C ignores the length of the node ID (LB-060).
        if (rc > 0 || rc == -2) && input[1 + usize::from(gcr.net_len)] != 2 {
            wrong_node_len += 1;
            expected.0 = -2;
            expected.1.node = u16::from_be_bytes([GUARD; 2]);
            expected.1.cr = [GUARD; 5];
        }
        let mut decoded = OsmoGcrParsed {
            net_len: GUARD,
            net: [GUARD; 5],
            node: u16::from_be_bytes([GUARD; 2]),
            cr: [GUARD; 5],
        };
        let actual = osmo_dec_gcr(&mut decoded, input);
        assert_eq!((actual, decoded), expected, "{input:02x?}");

        match GlobalCallReference::decode(input) {
            Ok(preferred) => {
                assert_eq!(preferred.encoded_len() as i32, expected.0);
                assert_eq!(Some(preferred), preferred_gcr(gcr));
                assert_eq!(preferred.encode(), input[..preferred.encoded_len()]);
            }
            Err(_) => assert!(expected.0 < 0),
        }
        true
    });
    // Every wrong length for each network ID length, and the three references whose network ID
    // is cut short, which moves the length elsewhere.
    assert_eq!(wrong_node_len, 3 * 255 + 3);
}

#[test]
fn gcr_comparison_matches_c() {
    replay(16, |record| {
        let Body::GcrEqual { a, b, equal } = &record.body else {
            return false;
        };
        assert_eq!(osmo_gcr_eq(&c_gcr(a), &c_gcr(b)), *equal);
        assert_eq!(preferred_gcr(a) == preferred_gcr(b), *equal);
        true
    });
}

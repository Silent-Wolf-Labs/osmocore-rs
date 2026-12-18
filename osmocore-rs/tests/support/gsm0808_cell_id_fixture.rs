//! Shared fixture reader for BSSMAP's Cell Identifiers, their lists and list segments.
//! Checks the shape of the C observations; the expected results come only from the recording.

pub const FINGERPRINT: u64 = 0x51c2af3d7ad43c67;
pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
/// Record counts in file order. Each kind has one contiguous section.
pub const SECTIONS: &[(&str, usize)] = &[
    ("discr_name", 256),
    ("item_decode", 260),
    ("item_encode", 22),
    ("list_encode", 53),
    ("list_decode", 689),
    ("list_add", 229),
    ("to_list", 26),
    ("cell_encode", 22),
    ("cell_decode", 560),
    ("segment_encode", 142),
    ("segment_decode", 622),
    ("match", 690),
    ("list_match", 225),
    ("to_cgi", 40),
    ("from_cgi", 256),
    ("cell_name", 25),
    ("list_name", 75),
];
/// Records of upstream's own inputs.
pub const UPSTREAM_COUNT: usize = 81;
/// The byte a segment holds before it is decoded.
pub const GUARD: u8 = 0x55;

/// Where a record's input comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The harness's sweeps.
    Sweep,
    /// Upstream's test tables and captures.
    Upstream,
    /// Segments laid out by hand as TS 48.008 has them.
    Spec,
    /// The output of C's own encoder.
    Encoder,
}

/// Cells of one kind, C's `enum CELL_IDENT`. Each cell has its values in the order MCC, MNC,
/// three-digit flag, LAC, RAC, CI or SAC, without those its kind lacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cells {
    pub discr: u32,
    pub cells: Vec<Vec<u16>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// `gsm0808_cell_id_discr_name`.
    DiscrName { value: u32, text: String },
    /// `gsm0808_decode_cell_id_u`. A failure has no cell.
    ItemDecode {
        input: Vec<u8>,
        rc: i32,
        cell: Cells,
    },
    /// `gsm0808_msgb_put_cell_id_u`.
    ItemEncode { cell: Cells, out: Vec<u8> },
    /// `gsm0808_enc_cell_id_list2`.
    ListEncode { list: Cells, rc: u8, out: Vec<u8> },
    /// `gsm0808_dec_cell_id_list2`. `kept` means that C left its output alone, rather than
    /// clearing it.
    ListDecode {
        input: Vec<u8>,
        rc: i32,
        kept: bool,
        list: Cells,
    },
    /// `gsm0808_cell_id_list_add`.
    ListAdd {
        dst: Cells,
        src: Cells,
        rc: i32,
        result: Cells,
    },
    /// `gsm0808_cell_id_to_list`, with a null pointer for `None`.
    ToList { src: Option<Cells>, list: Cells },
    /// `gsm0808_enc_cell_id`.
    CellEncode { cell: Cells, rc: u8, out: Vec<u8> },
    /// `gsm0808_dec_cell_id`. A failure has no cell.
    CellDecode {
        input: Vec<u8>,
        rc: i32,
        cell: Cells,
    },
    /// `gsm0808_enc_cell_id_list_segment`.
    SegmentEncode {
        ie_type: u8,
        last: u8,
        number: u8,
        list: Cells,
        rc: u8,
        out: Vec<u8>,
    },
    /// `gsm0808_dec_cell_id_list_segment`. A failure has no cells.
    SegmentDecode {
        input: Vec<u8>,
        rc: i32,
        last: u8,
        number: u8,
        list: Cells,
    },
    /// `gsm0808_cell_ids_match`, without and with `exact_match`.
    Match {
        a: Cells,
        b: Cells,
        matches: bool,
        exact: bool,
    },
    /// Every index `gsm0808_cell_id_matches_list` gives, without and with `exact_match`.
    ListMatch {
        cell: Cells,
        list: Cells,
        matches: Vec<usize>,
        exact: Vec<usize>,
    },
    /// `gsm0808_cell_id_to_cgi` onto the CGI 777-007-7777-7777.
    ToCgi { cell: Cells, rc: i32, cgi: Cells },
    /// `gsm0808_cell_id_from_cgi`.
    FromCgi { cgi: Cells, cell: Cells },
    /// `gsm0808_cell_id_name`.
    CellName { cell: Cells, text: String },
    /// `gsm0808_cell_id_list_name_buf` with a buffer of `size`.
    ListName {
        list: Cells,
        size: usize,
        rc: i32,
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub source: Source,
    pub body: Body,
}

impl Record {
    fn kind(&self) -> &'static str {
        match self.body {
            Body::DiscrName { .. } => "discr_name",
            Body::ItemDecode { .. } => "item_decode",
            Body::ItemEncode { .. } => "item_encode",
            Body::ListEncode { .. } => "list_encode",
            Body::ListDecode { .. } => "list_decode",
            Body::ListAdd { .. } => "list_add",
            Body::ToList { .. } => "to_list",
            Body::CellEncode { .. } => "cell_encode",
            Body::CellDecode { .. } => "cell_decode",
            Body::SegmentEncode { .. } => "segment_encode",
            Body::SegmentDecode { .. } => "segment_decode",
            Body::Match { .. } => "match",
            Body::ListMatch { .. } => "list_match",
            Body::ToCgi { .. } => "to_cgi",
            Body::FromCgi { .. } => "from_cgi",
            Body::CellName { .. } => "cell_name",
            Body::ListName { .. } => "list_name",
        }
    }
}

/// How many values a cell of this kind has.
fn values(discr: u32) -> usize {
    match discr {
        0 | 11 => 5,
        1 => 2,
        2 | 5 => 1,
        4 => 4,
        128 => 6,
        _ => 0,
    }
}

fn fingerprint(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

fn fields(line: &str) -> Result<Vec<(&str, &str)>, String> {
    let body = line
        .strip_prefix('{')
        .and_then(|line| line.strip_suffix('}'))
        .ok_or_else(|| format!("not an object: {line}"))?;
    body.split(',')
        .map(|field| {
            let (key, value) = field
                .split_once(':')
                .ok_or_else(|| format!("bad field {field}"))?;
            let key = key
                .strip_prefix('"')
                .and_then(|key| key.strip_suffix('"'))
                .ok_or_else(|| format!("bad key {key}"))?;
            Ok((key, value))
        })
        .collect()
}

fn parsed<T: std::str::FromStr + ToString>(value: &str) -> Result<T, String> {
    let number: T = value.parse().map_err(|_| format!("bad number {value}"))?;
    if number.to_string() == value {
        Ok(number)
    } else {
        Err(format!("non-canonical number {value}"))
    }
}

fn quoted(value: &str) -> Result<&str, String> {
    value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .ok_or_else(|| format!("not a string {value}"))
}

fn hex_digits(text: &str) -> Result<Vec<u8>, String> {
    let digit = |byte: u8| match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        _ => Err(format!("bad hex {text}")),
    };
    if !text.len().is_multiple_of(2) {
        return Err(format!("odd hex {text}"));
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| Ok(digit(pair[0])? * 16 + digit(pair[1])?))
        .collect()
}

/// Takes fields in order, each of which must have the expected key.
struct Cursor<'a, 'b> {
    fields: &'b [(&'a str, &'a str)],
}

impl<'a> Cursor<'a, '_> {
    fn raw(&mut self, key: &str) -> Result<&'a str, String> {
        match self.fields.split_first() {
            Some(((actual, value), rest)) if *actual == key => {
                self.fields = rest;
                Ok(value)
            }
            Some(((actual, _), _)) => Err(format!("expected key {key}, got {actual}")),
            None => Err(format!("missing key {key}")),
        }
    }

    fn number<T: std::str::FromStr + ToString>(&mut self, key: &str) -> Result<T, String> {
        parsed(self.raw(key)?)
    }

    fn flag(&mut self, key: &str) -> Result<bool, String> {
        match self.raw(key)? {
            "0" => Ok(false),
            "1" => Ok(true),
            other => Err(format!("bad flag {other}")),
        }
    }

    fn string(&mut self, key: &str) -> Result<&'a str, String> {
        quoted(self.raw(key)?)
    }

    fn hex(&mut self, key: &str) -> Result<Vec<u8>, String> {
        hex_digits(self.string(key)?)
    }

    fn text(&mut self, key: &str) -> Result<String, String> {
        String::from_utf8(self.hex(key)?).map_err(|_| format!("{key} isn't text"))
    }

    /// Numbers with a space between them.
    fn indices(&mut self, key: &str) -> Result<Vec<usize>, String> {
        self.string(key)?
            .split_terminator(' ')
            .map(parsed)
            .collect()
    }

    fn cells(&mut self, prefix: &str) -> Result<Cells, String> {
        let discr = self.number(&format!("{prefix}discr"))?;
        let cells = self
            .string(&format!("{prefix}cells"))?
            .split_terminator(' ')
            .map(|cell| {
                let cell = match cell {
                    "-" => Vec::new(),
                    cell => cell.split('.').map(parsed).collect::<Result<_, _>>()?,
                };
                if cell.len() == values(discr) {
                    Ok(cell)
                } else {
                    Err(format!("cell of kind {discr} has {} values", cell.len()))
                }
            })
            .collect::<Result<_, String>>()?;
        Ok(Cells { discr, cells })
    }

    /// [`cells`](Self::cells) with exactly one cell.
    fn cell(&mut self, prefix: &str) -> Result<Cells, String> {
        let cells = self.cells(prefix)?;
        if cells.cells.len() == 1 {
            Ok(cells)
        } else {
            Err(format!("{} cells, not one", cells.cells.len()))
        }
    }

    fn end(&self) -> Result<(), String> {
        match self.fields.first() {
            None => Ok(()),
            Some((key, _)) => Err(format!("unexpected key {key}")),
        }
    }
}

fn record(line: &str) -> Result<Record, String> {
    let fields = fields(line)?;
    let mut cursor = Cursor { fields: &fields };
    let kind = cursor.string("kind")?;
    let source = match cursor.string("source")? {
        "sweep" => Source::Sweep,
        "upstream" => Source::Upstream,
        "spec" => Source::Spec,
        "encoder" => Source::Encoder,
        other => return Err(format!("bad source {other}")),
    };
    let body = match kind {
        "discr_name" => Body::DiscrName {
            value: cursor.number("value")?,
            text: cursor.text("text")?,
        },
        "item_decode" => Body::ItemDecode {
            input: cursor.hex("input")?,
            rc: cursor.number("rc")?,
            cell: cursor.cells("")?,
        },
        "item_encode" => Body::ItemEncode {
            cell: cursor.cell("")?,
            out: cursor.hex("out")?,
        },
        "list_encode" => Body::ListEncode {
            list: cursor.cells("")?,
            rc: cursor.number("rc")?,
            out: cursor.hex("out")?,
        },
        "list_decode" => Body::ListDecode {
            input: cursor.hex("input")?,
            rc: cursor.number("rc")?,
            kept: cursor.flag("kept")?,
            list: cursor.cells("")?,
        },
        "list_add" => Body::ListAdd {
            dst: cursor.cells("dst_")?,
            src: cursor.cells("src_")?,
            rc: cursor.number("rc")?,
            result: cursor.cells("")?,
        },
        "to_list" => {
            let present = cursor.flag("present")?;
            let src = cursor.cells("src_")?;
            if src.cells.len() != usize::from(present) {
                return Err("a present cell is one cell, an absent one none".to_owned());
            }
            Body::ToList {
                src: present.then_some(src),
                list: cursor.cells("")?,
            }
        }
        "cell_encode" => Body::CellEncode {
            cell: cursor.cell("")?,
            rc: cursor.number("rc")?,
            out: cursor.hex("out")?,
        },
        "cell_decode" => Body::CellDecode {
            input: cursor.hex("input")?,
            rc: cursor.number("rc")?,
            cell: cursor.cells("")?,
        },
        "segment_encode" => Body::SegmentEncode {
            ie_type: cursor.number("ie_type")?,
            last: cursor.number("last")?,
            number: cursor.number("number")?,
            list: cursor.cells("")?,
            rc: cursor.number("rc")?,
            out: cursor.hex("out")?,
        },
        "segment_decode" => Body::SegmentDecode {
            input: cursor.hex("input")?,
            rc: cursor.number("rc")?,
            last: cursor.number("last")?,
            number: cursor.number("number")?,
            list: cursor.cells("")?,
        },
        "match" => Body::Match {
            a: cursor.cell("a_")?,
            b: cursor.cell("b_")?,
            matches: cursor.flag("match")?,
            exact: cursor.flag("exact")?,
        },
        "list_match" => Body::ListMatch {
            cell: cursor.cell("a_")?,
            list: cursor.cells("")?,
            matches: cursor.indices("matches")?,
            exact: cursor.indices("exact")?,
        },
        "to_cgi" => Body::ToCgi {
            cell: cursor.cell("")?,
            rc: cursor.number("rc")?,
            cgi: cursor.cell("to_")?,
        },
        "from_cgi" => Body::FromCgi {
            cgi: cursor.cell("from_")?,
            cell: cursor.cell("")?,
        },
        "cell_name" => Body::CellName {
            cell: cursor.cell("")?,
            text: cursor.text("text")?,
        },
        "list_name" => Body::ListName {
            list: cursor.cells("")?,
            size: cursor.number("size")?,
            rc: cursor.number("rc")?,
            text: cursor.text("text")?,
        },
        other => return Err(format!("unknown kind {other}")),
    };
    cursor.end()?;
    Ok(Record { source, body })
}

/// Whether `out` is an element of this type whose length octet is right modulo 256, as C
/// writes it and returns its size.
fn element(ie_type: u8, rc: u8, out: &[u8]) -> bool {
    out.len() >= 3 && out[0] == ie_type && out[1] == (out.len() - 2) as u8 && rc == out.len() as u8
}

/// Whether a decode gave cells only if it succeeded, and read no more than its input.
fn decoded(input: &[u8], rc: i32, cells: &Cells) -> bool {
    match rc {
        -22 => cells.cells.is_empty(),
        rc => rc >= 0 && rc as usize <= input.len(),
    }
}

fn check(record: &Record) -> Result<(), String> {
    let consistent = match &record.body {
        Body::DiscrName { text, .. } | Body::CellName { text, .. } => !text.is_empty(),
        Body::ItemDecode { input, rc, cell } => {
            [-22, 0].contains(rc)
                && decoded(input, *rc, cell)
                && cell.cells.len() == usize::from(*rc == 0)
        }
        Body::ItemEncode { .. } => true,
        Body::ListEncode { rc, out, .. } => element(26, *rc, out),
        Body::ListDecode {
            input,
            rc,
            kept,
            list,
        } => decoded(input, *rc, list) && *kept == input.is_empty() && *rc != 0,
        Body::ListAdd {
            dst, rc, result, ..
        } => {
            let added = result.cells.len().checked_sub(dst.cells.len());
            result.cells.starts_with(&dst.cells)
                && match rc {
                    -28 => result.cells.len() == 127,
                    -22 => result == dst,
                    rc => added == usize::try_from(*rc).ok(),
                }
        }
        Body::ToList { list, .. } => list.cells.len() <= 1,
        Body::CellEncode { rc, out, .. } => element(5, *rc, out),
        Body::CellDecode { input, rc, cell } => {
            decoded(input, *rc, cell) && cell.cells.len() == usize::from(*rc > 0)
        }
        Body::SegmentEncode {
            ie_type, rc, out, ..
        } => element(*ie_type, *rc, out),
        Body::SegmentDecode {
            input,
            rc,
            last,
            number,
            list,
        } => {
            let sequence = input.first().map_or((GUARD, GUARD), |o| (o >> 4, o & 0x0f));
            decoded(input, *rc, list) && (*last, *number) == sequence
        }
        Body::Match { matches, exact, .. } => *matches || !exact,
        Body::ListMatch {
            list,
            matches,
            exact,
            ..
        } => {
            matches.is_sorted_by(|a, b| a < b)
                && matches.iter().all(|index| *index < list.cells.len())
                && exact.iter().all(|index| matches.contains(index))
        }
        Body::ToCgi { rc, cgi, .. } => (0..=7).contains(rc) && cgi.discr == 0,
        Body::FromCgi { cgi, .. } => cgi.discr == 0,
        Body::ListName { size, rc, text, .. } => {
            text.len() == usize::try_from(*rc).map_or(0, |rc| rc.min(size.saturating_sub(1)))
        }
    };
    if consistent {
        Ok(())
    } else {
        Err(format!("inconsistent record {record:?}"))
    }
}

pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut lines = text.lines();
    let metadata = format!(r#"{{"schema":"gsm0808_cell_id-v1","libosmocore_commit":"{COMMIT}"}}"#);
    if lines.next() != Some(metadata.as_str()) {
        return Err("metadata must name the schema and pinned revision".to_owned());
    }
    let records = lines.map(record).collect::<Result<Vec<_>, _>>()?;
    let mut remaining = records.as_slice();
    for (kind, count) in SECTIONS {
        if remaining.len() < *count || remaining[..*count].iter().any(|r| r.kind() != *kind) {
            return Err(format!("expected {count} {kind} records here"));
        }
        remaining = &remaining[*count..];
    }
    if !remaining.is_empty() {
        return Err(format!(
            "{} records after the last section",
            remaining.len()
        ));
    }
    records.iter().try_for_each(check)?;
    let upstream = records
        .iter()
        .filter(|record| record.source == Source::Upstream)
        .count();
    if upstream != UPSTREAM_COUNT {
        return Err(format!(
            "expected {UPSTREAM_COUNT} upstream records, found {upstream}"
        ));
    }
    Ok(records)
}

pub fn validate(text: &str) -> Vec<Record> {
    assert_eq!(
        fingerprint(text),
        FINGERPRINT,
        "direct C observations changed"
    );
    parse(text).expect("committed fixture must be well formed")
}

/// Each edit breaks one rule, and `parse` must report it.
pub fn check_corruptions(text: &str) {
    let replace = |from: &str, to: &str| {
        assert!(text.contains(from), "corruption target {from} is missing");
        text.replacen(from, to, 1)
    };
    let lines = text.lines().collect::<Vec<_>>();
    let truncated = lines[..lines.len() - 1].join("\n");
    let extended = format!("{text}{}\n", lines[lines.len() - 1]);
    for corrupt in [
        replace("gsm0808_cell_id-v1", "gsm0808_cell_id-v2"),
        replace(COMMIT, "0000000000000000000000000000000000000000"),
        replace(r#""kind":"discr_name""#, r#""kind":"cell_name""#),
        replace(r#""kind":"match""#, r#""kind":"other""#),
        replace(r#""source":"upstream""#, r#""source":"sweep""#),
        replace(r#""source":"encoder""#, r#""source":"other""#),
        replace(
            r#""value":0,"text":"434749""#,
            r#""value":00,"text":"434749""#,
        ),
        replace(r#""value":0,"text":"434749""#, r#""value":0,"text":"""#),
        replace(
            r#""rc":-22,"discr":0,"cells":"""#,
            r#""rc":-23,"discr":0,"cells":"""#,
        ),
        replace(r#""cells":"262.42.0.4660.5""#, r#""cells":"262.42.0.4660""#),
        replace(
            r#""cells":"262.42.0.4660.5""#,
            r#""cells":"262.42.0.4660.65536""#,
        ),
        replace(r#""rc":3,"out":"1a0100""#, r#""rc":4,"out":"1a0100""#),
        replace(r#""rc":3,"out":"1a0100""#, r#""rc":3,"out":"1a0200""#),
        replace(r#""rc":-22,"kept":1"#, r#""rc":-22,"kept":0"#),
        replace(r#""rc":-28,"#, r#""rc":-27,"#),
        replace(
            r#""present":0,"src_discr":0,"src_cells":"""#,
            r#""present":1,"src_discr":0,"src_cells":"""#,
        ),
        replace(r#""last":85,"number":85"#, r#""last":84,"number":85"#),
        replace(r#""match":0,"exact":0"#, r#""match":0,"exact":1"#),
        replace(
            r#""matches":"0 7","exact":"0 7""#,
            r#""matches":"7 0","exact":"0 7""#,
        ),
        replace(
            r#""matches":"0 7","exact":"0 7""#,
            r#""matches":"0 8","exact":"0 8""#,
        ),
        replace(r#""rc":7,"to_discr":0"#, r#""rc":8,"to_discr":0"#),
        replace(r#""size":1,"rc":"#, r#""size":2,"rc":"#),
        truncated,
        extended,
    ] {
        assert!(parse(&corrupt).is_err(), "corruption was accepted");
    }
}

//! Shared fixture reader for the BSSMAP protocol tables, names and causes, and the Global
//! Call Reference. Checks the shape of the C observations; the expected results come only
//! from the recording.

pub const FINGERPRINT: u64 = 0x66319cdc92edc9b4;
pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
/// Record counts in file order. Each kind has one contiguous section.
pub const SECTIONS: &[(&str, usize)] = &[
    ("definition", 512),
    ("name", 2816),
    ("location", 512),
    ("cause_class", 256),
    ("cause_encode", 2298),
    ("cause_get", 779),
    ("parse", 1035),
    ("gcr_encode", 11),
    ("gcr_decode", 2359),
    ("gcr_equal", 16),
];
/// Records of upstream's own test calls, replayed.
pub const UPSTREAM_COUNT: usize = 10;
/// The byte a Global Call Reference holds before it is decoded.
pub const GUARD: u8 = 0x55;

/// The tables of element formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    Bssmap,
    FieldElements,
}

/// Where a record's input comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The harness's sweeps.
    Sweep,
    /// Upstream's tests, replayed.
    Upstream,
    /// Messages laid out by hand as TS 48.008 has them.
    Spec,
    /// Messages from libosmogsm's own builders.
    Builder,
}

/// `struct osmo_gcr_parsed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gcr {
    pub net_len: u8,
    pub net: [u8; 5],
    pub node: u16,
    pub cr: [u8; 5],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// The table's entry for `tag`. `kind` is C's `enum tlv_type`.
    Definition {
        table: Table,
        tag: u8,
        kind: u8,
        fixed_len: u8,
    },
    /// The text a name function gives `value`.
    Name {
        table: String,
        value: u8,
        text: String,
    },
    /// The text for the error pointer's `octet` or `bit`.
    Location {
        octet: bool,
        value: u8,
        text: String,
    },
    /// `gsm0808_cause_class` and `gsm0808_cause_ext`.
    CauseClass { cause: u8, class: u8, ext: bool },
    /// `gsm0808_enc_cause`.
    CauseEncode { cause: u16, rc: u8, out: Vec<u8> },
    /// `gsm0808_get_cause` with a Cause element of `value`, or with none.
    CauseGet { value: Option<Vec<u8>>, rc: i32 },
    /// `tlv_parse` with the table. `elements` are those it returned, by tag.
    Parse {
        table: Table,
        input: Vec<u8>,
        rc: i32,
        elements: Vec<(u8, Vec<u8>)>,
    },
    /// `osmo_enc_gcr`.
    GcrEncode { gcr: Gcr, rc: u8, out: Vec<u8> },
    /// `osmo_dec_gcr` into a struct of guard bytes.
    GcrDecode { input: Vec<u8>, rc: i32, gcr: Gcr },
    /// `osmo_gcr_eq`.
    GcrEqual { a: Gcr, b: Gcr, equal: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub source: Source,
    pub body: Body,
}

impl Record {
    fn kind(&self) -> &'static str {
        match self.body {
            Body::Definition { .. } => "definition",
            Body::Name { .. } => "name",
            Body::Location { .. } => "location",
            Body::CauseClass { .. } => "cause_class",
            Body::CauseEncode { .. } => "cause_encode",
            Body::CauseGet { .. } => "cause_get",
            Body::Parse { .. } => "parse",
            Body::GcrEncode { .. } => "gcr_encode",
            Body::GcrDecode { .. } => "gcr_decode",
            Body::GcrEqual { .. } => "gcr_equal",
        }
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

/// Elements as `tag=value` in hex, in the order of their tags.
fn elements(text: &str) -> Result<Vec<(u8, Vec<u8>)>, String> {
    let elements = text
        .split_terminator(' ')
        .map(|element| {
            let (tag, value) = element
                .split_once('=')
                .ok_or_else(|| format!("bad element {element}"))?;
            match hex_digits(tag)?.as_slice() {
                [tag] => Ok((*tag, hex_digits(value)?)),
                _ => Err(format!("bad tag {tag}")),
            }
        })
        .collect::<Result<Vec<_>, String>>()?;
    if elements.is_sorted_by(|a, b| a.0 < b.0) {
        Ok(elements)
    } else {
        Err(format!("elements out of order: {text}"))
    }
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

    fn octets<const N: usize>(&mut self, key: &str) -> Result<[u8; N], String> {
        self.hex(key)?
            .try_into()
            .map_err(|bytes: Vec<u8>| format!("{key} holds {} bytes, not {N}", bytes.len()))
    }

    fn text(&mut self, key: &str) -> Result<String, String> {
        String::from_utf8(self.hex(key)?).map_err(|_| format!("{key} isn't text"))
    }

    fn table(&mut self) -> Result<Table, String> {
        match self.string("table")? {
            "bssmap" => Ok(Table::Bssmap),
            "field_elements" => Ok(Table::FieldElements),
            other => Err(format!("bad table {other}")),
        }
    }

    fn gcr(&mut self, prefix: &str) -> Result<Gcr, String> {
        Ok(Gcr {
            net_len: self.number(&format!("{prefix}net_len"))?,
            net: self.octets(&format!("{prefix}net"))?,
            node: self.number(&format!("{prefix}node"))?,
            cr: self.octets(&format!("{prefix}cr"))?,
        })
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
        "builder" => Source::Builder,
        other => return Err(format!("bad source {other}")),
    };
    let body = match kind {
        "definition" => Body::Definition {
            table: cursor.table()?,
            tag: cursor.number("tag")?,
            kind: cursor.number("type")?,
            fixed_len: cursor.number("fixed_len")?,
        },
        "name" => Body::Name {
            table: cursor.string("table")?.to_owned(),
            value: cursor.number("value")?,
            text: cursor.text("text")?,
        },
        "location" => Body::Location {
            octet: match cursor.string("part")? {
                "octet" => true,
                "bit" => false,
                other => return Err(format!("bad part {other}")),
            },
            value: cursor.number("value")?,
            text: cursor.text("text")?,
        },
        "cause_class" => Body::CauseClass {
            cause: cursor.number("cause")?,
            class: cursor.number("class")?,
            ext: cursor.flag("ext")?,
        },
        "cause_encode" => Body::CauseEncode {
            cause: cursor.number("cause")?,
            rc: cursor.number("rc")?,
            out: cursor.hex("out")?,
        },
        "cause_get" => {
            let present = cursor.flag("present")?;
            let rc = cursor.number("rc")?;
            let value = cursor.hex("value")?;
            if !present && !value.is_empty() {
                return Err("an absent cause has no value".to_owned());
            }
            Body::CauseGet {
                value: present.then_some(value),
                rc,
            }
        }
        "parse" => Body::Parse {
            table: cursor.table()?,
            input: cursor.hex("input")?,
            rc: cursor.number("rc")?,
            elements: elements(cursor.string("elements")?)?,
        },
        "gcr_encode" => Body::GcrEncode {
            gcr: cursor.gcr("")?,
            rc: cursor.number("rc")?,
            out: cursor.hex("out")?,
        },
        "gcr_decode" => Body::GcrDecode {
            input: cursor.hex("input")?,
            rc: cursor.number("rc")?,
            gcr: cursor.gcr("")?,
        },
        "gcr_equal" => Body::GcrEqual {
            a: cursor.gcr("a_")?,
            b: cursor.gcr("b_")?,
            equal: cursor.flag("equal")?,
        },
        other => return Err(format!("unknown kind {other}")),
    };
    cursor.end()?;
    Ok(Record { source, body })
}

fn check(record: &Record) -> Result<(), String> {
    let consistent = match &record.body {
        // Only TLV_TYPE_FIXED has a length, and TLV_TYPE_vTvLV_GAN is the last type.
        Body::Definition {
            kind, fixed_len, ..
        } => *kind <= 8 && (*kind == 1) == (*fixed_len != 0),
        Body::Name { text, .. } | Body::Location { text, .. } => !text.is_empty(),
        Body::CauseClass { class, .. } => *class <= 7,
        Body::CauseEncode { cause, rc, out } => {
            usize::from(*rc) == out.len()
                && out.len() >= 3
                && out[0] == 4
                && usize::from(out[1]) == out.len() - 2
                && out.last() == Some(&cause.to_be_bytes()[1])
        }
        Body::CauseGet { rc, .. } => [-74, -22].contains(rc) || (0..=255).contains(rc),
        // More elements than tags means that some were repeated.
        Body::Parse {
            input,
            rc,
            elements,
            ..
        } => {
            [-3, -2, -1].contains(rc)
                || (*rc >= elements.len() as i32 && *rc as usize <= input.len())
        }
        Body::GcrEncode { rc, out, .. } => usize::from(*rc) == out.len(),
        Body::GcrDecode { input, rc, gcr } => match rc {
            -74 | -22 => {
                gcr.node == u16::from_be_bytes([GUARD; 2])
                    && gcr.net == [GUARD; 5]
                    && gcr.cr == [GUARD; 5]
            }
            -2 => gcr.cr == [GUARD; 5],
            rc => (13..=15).contains(rc) && *rc as usize <= input.len(),
        },
        Body::GcrEqual { .. } => true,
    };
    if consistent {
        Ok(())
    } else {
        Err(format!("inconsistent record {record:?}"))
    }
}

pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut lines = text.lines();
    let metadata = format!(r#"{{"schema":"gsm0808_protocol-v1","libosmocore_commit":"{COMMIT}"}}"#);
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
        replace("gsm0808_protocol-v1", "gsm0808_protocol-v2"),
        replace(COMMIT, "0000000000000000000000000000000000000000"),
        replace(r#""kind":"definition""#, r#""kind":"name""#),
        replace(r#""kind":"location""#, r#""kind":"other""#),
        replace(r#""source":"upstream""#, r#""source":"sweep""#),
        replace(r#""source":"spec""#, r#""source":"other""#),
        replace(
            r#""table":"field_elements","tag""#,
            r#""table":"other","tag""#,
        ),
        replace(r#""type":1,"fixed_len":2"#, r#""type":1,"fixed_len":0"#),
        replace(r#""type":4,"fixed_len":0"#, r#""type":9,"fixed_len":0"#),
        replace(r#""value":0,"text":"4d"#, r#""value":00,"text":"4d"#),
        replace(r#""value":1,"text":"44544150""#, r#""value":1,"text":"""#),
        replace(r#""part":"bit""#, r#""part":"byte""#),
        replace(r#""class":7"#, r#""class":8"#),
        replace(r#""ext":1"#, r#""ext":2"#),
        replace(
            r#""cause":65,"rc":3,"out":"040141""#,
            r#""cause":65,"rc":4,"out":"040141""#,
        ),
        replace(
            r#""cause":65,"rc":3,"out":"040141""#,
            r#""cause":65,"rc":3,"out":"040142""#,
        ),
        replace(
            r#""present":0,"rc":-74,"value":"""#,
            r#""present":0,"rc":-74,"value":"00""#,
        ),
        replace(r#""rc":-22,"value":"#, r#""rc":-23,"value":"#),
        replace(r#""elements":"8d=02""#, r#""elements":"8d""#),
        replace(
            r#""elements":"0b=010a11 89="#,
            r#""elements":"89=010a11 0b="#,
        ),
        replace(r#""rc":13,"out":"03"#, r#""rc":12,"out":"03"#),
        replace(
            r#""rc":-74,"net_len":85,"net":"5555555555""#,
            r#""rc":-74,"net_len":85,"net":"5155555555""#,
        ),
        replace(r#""equal":1"#, r#""equal":true"#),
        truncated,
        extended,
    ] {
        assert!(parse(&corrupt).is_err(), "corruption was accepted");
    }
}

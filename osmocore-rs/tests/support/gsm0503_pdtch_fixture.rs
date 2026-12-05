//! Shared reader for the GSM 05.03 PDTCH CS-1 to CS-4 fixture. Checks the shape of the
//! C observations; the expected results come only from the recording.

pub const FINGERPRINT: u64 = 0x4a512162d378ab6b;
pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
/// Bytes after each destination, which the harness fills with `FILL`.
pub const GUARD: usize = 4;
pub const FILL: u8 = 0xa5;
pub const BURST_BITS: usize = 116;
pub const BURSTS_LEN: usize = 4 * BURST_BITS;
/// Block lengths of CS-1 to CS-4, in that order.
pub const BLOCK_BYTES: [usize; 4] = [23, 34, 40, 54];
pub const MAX_BLOCK: usize = 54;
/// `upstream` decodes replaying the GPRS blocks of `test_pdtch` in
/// `tests/coding/coding_test.ok`.
pub const UPSTREAM_DECODES: usize = 8;

/// Record groups in file order, with their sizes.
pub const SECTIONS: &[(&str, usize)] = &[
    ("table", 7),
    ("upstream", 16),
    ("encode", 1267),
    ("decode", 495),
];

/// The tables, in file order, with their lengths.
pub const TABLES: [(&str, usize); 7] = [
    ("gsm0503_pdtch_hl_hn_ubit", 32),
    ("gsm0503_pdtch_hl_hn_sbit", 32),
    ("gsm0503_usf2six", 48),
    ("gsm0503_usf2twelve_ubit", 96),
    ("gsm0503_usf2twelve_sbit", 96),
    ("gsm0503_puncture_cs2", 588),
    ("gsm0503_puncture_cs3", 676),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// Soft-bit tables hold signed values.
    Table { name: String, values: Vec<i16> },
    /// `gsm0503_pdtch_encode()` into bursts that start as `FILL`.
    Encode {
        case: String,
        len: usize,
        data: Vec<u8>,
        rc: i32,
        /// Includes the guard bytes.
        bursts: Vec<u8>,
    },
    /// `gsm0503_pdtch_decode()`. `usf` starts as 0xff, and `n_errors` and
    /// `n_bits_total` as -1; every decode sets all three.
    Decode {
        case: String,
        input: Vec<i8>,
        rc: i32,
        usf: u8,
        n_errors: i32,
        n_bits_total: i32,
        /// Includes the guard bytes.
        data: Vec<u8>,
    },
}

impl Record {
    fn section(&self) -> &'static str {
        match self {
            Record::Table { .. } => "table",
            Record::Encode { case, .. } | Record::Decode { case, .. } if case == "upstream" => {
                "upstream"
            }
            Record::Encode { case, .. } if !case.ends_with("_source") => "encode",
            _ => "decode",
        }
    }
}

fn fingerprint(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

fn hex(text: &str) -> Result<Vec<u8>, String> {
    let lowercase = text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if !lowercase || !text.len().is_multiple_of(2) {
        return Err(format!("bad hex {text}"));
    }
    (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&text[index..index + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

fn soft(bytes: Vec<u8>) -> Vec<i8> {
    bytes.into_iter().map(|byte| byte as i8).collect()
}

/// Splits a flat JSON object into keys and raw values, keeping string quotes.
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

fn string(value: &str) -> Result<&str, String> {
    value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .filter(|value| !value.contains('"'))
        .ok_or_else(|| format!("not a string: {value}"))
}

fn parsed<T: std::str::FromStr + ToString>(value: &str) -> Result<T, String> {
    let number: T = value.parse().map_err(|_| format!("bad number {value}"))?;
    if number.to_string() == value {
        Ok(number)
    } else {
        Err(format!("non-canonical number {value}"))
    }
}

fn record(line: &str) -> Result<Record, String> {
    let fields = fields(line)?;
    let keys: Vec<&str> = fields.iter().map(|(key, _)| *key).collect();
    let expect = |expected: &[&str]| {
        if keys == expected {
            Ok(())
        } else {
            Err(format!("unexpected fields {keys:?}"))
        }
    };
    let value = |index: usize| fields[index].1;
    let text = |index: usize| string(fields[index].1).map(str::to_owned);
    let bytes = |index: usize| string(fields[index].1).and_then(hex);
    match fields.first().map(|(_, kind)| *kind) {
        Some(r#""table""#) => {
            expect(&["kind", "name", "values"])?;
            Ok(Record::Table {
                name: text(1)?,
                values: string(value(2))?
                    .split(' ')
                    .map(parsed)
                    .collect::<Result<_, _>>()?,
            })
        }
        Some(r#""encode""#) => {
            expect(&["kind", "case", "len", "data", "rc", "bursts"])?;
            let len: usize = parsed(value(2))?;
            let data = bytes(3)?;
            if len != data.len() {
                return Err("encode length differs from its data".to_owned());
            }
            Ok(Record::Encode {
                case: text(1)?,
                len,
                data,
                rc: parsed(value(4))?,
                bursts: bytes(5)?,
            })
        }
        Some(r#""decode""#) => {
            expect(&[
                "kind",
                "case",
                "input",
                "rc",
                "usf",
                "n_errors",
                "n_bits_total",
                "data",
            ])?;
            Ok(Record::Decode {
                case: text(1)?,
                input: soft(bytes(2)?),
                rc: parsed(value(3))?,
                usf: parsed(value(4))?,
                n_errors: parsed(value(5))?,
                n_bits_total: parsed(value(6))?,
                data: bytes(7)?,
            })
        }
        other => Err(format!("unknown kind {other:?}")),
    }
}

fn guard<T: Copy + Into<i16>>(what: &str, output: &[T], len: usize) -> Result<(), String> {
    if output.len() != len + GUARD {
        return Err(format!("{what}: destination must include the guard"));
    }
    if output[len..]
        .iter()
        .any(|byte| (*byte).into() & 0xff != i16::from(FILL))
    {
        return Err(format!("{what}: wrote past the requested length"));
    }
    Ok(())
}

fn soft_input(what: &str, input: &[i8]) -> Result<(), String> {
    if input.len() != BURSTS_LEN {
        return Err(format!("{what}: input must be four bursts"));
    }
    if input.contains(&-128) {
        return Err(format!("{what}: -128 is outside the sbit_t range"));
    }
    Ok(())
}

/// Checks that only the decoded bytes were written.
fn decoded(what: &str, data: &[u8], capacity: usize, rc: i32) -> Result<(), String> {
    guard(what, data, capacity)?;
    let len = usize::try_from(rc).unwrap_or(0);
    if data[len..].iter().any(|byte| *byte != FILL) {
        return Err(format!("{what}: wrote past the decoded frame"));
    }
    Ok(())
}

fn check_tables(records: &[Record]) -> Result<(), String> {
    let mut tables = Vec::new();
    for (record, (expected, len)) in records.iter().zip(TABLES) {
        let Record::Table { name, values } = record else {
            return Err(format!("expected the {expected} table"));
        };
        if name != expected || values.len() != len {
            return Err(format!("{name}: unexpected table"));
        }
        tables.push(values.as_slice());
    }
    let bits = |values: &[i16]| values.iter().all(|v| matches!(v, 0 | 1));
    // A soft-bit table holds 127 for each 0 and -127 for each 1 of its bit table.
    let soft_of = |ubits: &[i16], sbits: &[i16]| {
        ubits
            .iter()
            .zip(sbits)
            .all(|(u, s)| *s == if *u == 0 { 127 } else { -127 })
    };
    // Each USF code starts with the USF, least significant bit first, and the codes
    // differ.
    let usf_codes = |values: &[i16], width: usize| {
        let rows: Vec<&[i16]> = values.chunks(width).collect();
        rows.iter()
            .enumerate()
            .all(|(i, row)| rows[..i].iter().all(|other| other != row))
    };
    let punctured = |values: &[i16]| values.iter().filter(|v| **v == 0).count() == 456;
    let [hl_hn, hl_hn_soft, six, twelve, twelve_soft, cs2, cs3] = tables[..] else {
        unreachable!("seven tables");
    };
    let six_starts_with_usf = six
        .chunks(6)
        .enumerate()
        .all(|(usf, row)| (0..3).all(|bit| row[bit] == ((usf >> bit) & 1) as i16));
    let valid = bits(hl_hn)
        && soft_of(hl_hn, hl_hn_soft)
        && bits(six)
        && six_starts_with_usf
        && usf_codes(six, 6)
        && bits(twelve)
        && soft_of(twelve, twelve_soft)
        && usf_codes(twelve, 12)
        && bits(cs2)
        && punctured(cs2)
        && bits(cs3)
        && punctured(cs3);
    if valid {
        Ok(())
    } else {
        Err("tables are inconsistent".to_owned())
    }
}

fn check(record: &Record) -> Result<(), String> {
    match record {
        Record::Table { .. } => Ok(()),
        Record::Encode {
            case,
            len,
            rc,
            bursts,
            ..
        } => {
            let valid = BLOCK_BYTES.contains(len);
            if *rc != if valid { BURSTS_LEN as i32 } else { -1 } {
                return Err(format!("{case}: unexpected result {rc}"));
            }
            guard(case, bursts, BURSTS_LEN)?;
            let bursts = &bursts[..BURSTS_LEN];
            // Every position, flags included, or on error none.
            let written = if valid {
                bursts.iter().all(|bit| *bit <= 1)
            } else {
                bursts.iter().all(|bit| *bit == FILL)
            };
            if !written {
                return Err(format!("{case}: unexpected bursts"));
            }
            Ok(())
        }
        Record::Decode {
            case,
            input,
            rc,
            usf,
            n_errors,
            n_bits_total,
            data,
        } => {
            soft_input(case, input)?;
            // CS-4 has no convolutional code; its 12 USF bits aren't counted.
            let consistent = match rc {
                -1 => matches!(n_bits_total, 444 | 456),
                23 | 34 | 40 => *n_bits_total == 456,
                54 => *n_bits_total == 444,
                _ => false,
            };
            if !consistent || !(0..=*n_bits_total).contains(n_errors) || *usf > 7 {
                return Err(format!("{case}: inconsistent decode result"));
            }
            decoded(case, data, MAX_BLOCK, *rc)
        }
    }
}

/// Check everything but the fingerprint, so corrupted copies reach these checks.
pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut lines = text.lines();
    let metadata = format!(r#"{{"schema":"gsm0503-pdtch-v1","libosmocore_commit":"{COMMIT}"}}"#);
    if lines.next() != Some(metadata.as_str()) {
        return Err("metadata must name the schema and pinned revision".to_owned());
    }
    let records = lines.map(record).collect::<Result<Vec<_>, _>>()?;
    let mut remaining = records.as_slice();
    for (section, count) in SECTIONS {
        if remaining.len() < *count || remaining[..*count].iter().any(|r| r.section() != *section) {
            return Err(format!("expected {count} {section} records here"));
        }
        remaining = &remaining[*count..];
    }
    if !remaining.is_empty() {
        return Err(format!(
            "{} records after the last section",
            remaining.len()
        ));
    }
    check_tables(&records)?;
    records.iter().try_for_each(check)?;
    let count = |matches: &dyn Fn(&Record) -> bool| records.iter().filter(|r| matches(r)).count();
    if count(&|r| matches!(r, Record::Decode { case, .. } if case == "upstream"))
        != UPSTREAM_DECODES
    {
        return Err("unexpected number of upstream replays".to_owned());
    }
    for rc in [-1, 23, 34, 40, 54] {
        if count(&|r| matches!(r, Record::Decode { rc: actual, .. } if *actual == rc)) == 0 {
            return Err(format!("must record a decode returning {rc}"));
        }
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
    let edit_line = |kind: &str, from: &str, to: &str| {
        let line = lines
            .iter()
            .find(|line| line.contains(kind) && line.contains(from))
            .unwrap_or_else(|| panic!("no {kind} line contains {from}"));
        text.replacen(line, &line.replacen(from, to, 1), 1)
    };
    let swapped = {
        let mut swapped = lines.clone();
        swapped.swap(2, 3);
        swapped.join("\n") + "\n"
    };
    for (index, corrupt) in [
        replace("gsm0503-pdtch-v1", "gsm0503-pdtch-v2"),
        replace(COMMIT, "0000000000000000000000000000000000000000"),
        replace(
            r#""name":"gsm0503_usf2six""#,
            r#""name":"gsm0503_usf2twelve_ubit""#,
        ),
        replace(r#""values":"-127 -127 -127"#, r#""values":"127 -127 -127"#),
        replace(
            r#""values":"0 0 0 0 0 0 1 0 0 1 0 1"#,
            r#""values":"0 0 0 0 0 0 0 0 0 1 0 1"#,
        ),
        replace(r#""case":"upstream""#, r#""case":"replayed""#),
        replace(
            r#""case":"walking_bit_cs1""#,
            r#""case":"walking_bit_cs1_source""#,
        ),
        edit_line(r#""kind":"encode""#, r#""rc":464"#, r#""rc":-1"#),
        edit_line(r#""kind":"encode""#, r#""len":23"#, r#""len":22"#),
        edit_line(r#""kind":"encode""#, r#""rc":-1"#, r#""rc":464"#),
        edit_line(r#""kind":"encode""#, "a5a5a5a5\"}", "a5a5a500\"}"),
        edit_line(r#""kind":"decode""#, r#""rc":34"#, r#""rc":54"#),
        edit_line(
            r#""kind":"decode""#,
            r#""n_bits_total":444"#,
            r#""n_bits_total":456"#,
        ),
        edit_line(r#""kind":"decode""#, r#""n_errors":0"#, r#""n_errors":-1"#),
        edit_line(r#""kind":"decode""#, r#""usf":7"#, r#""usf":255"#),
        edit_line(r#""kind":"decode""#, "a5a5a5a5\"}", "a5a5a500\"}"),
        edit_line(r#""kind":"decode""#, r#""input":"7f"#, r#""input":"80"#),
        edit_line(r#""kind":"encode""#, r#""rc":464"#, r#""rc":464,"extra":1"#),
        truncated,
        extended,
        swapped,
    ]
    .into_iter()
    .enumerate()
    {
        assert!(
            parse(&corrupt).is_err(),
            "accepted corrupted fixture {index}"
        );
    }
}

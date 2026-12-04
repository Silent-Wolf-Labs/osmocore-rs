//! Shared reader for the GSM 05.03 TCH/HS and FACCH/H fixture. Checks the shape of the
//! C observations; the expected results come only from the recording.

pub const FINGERPRINT: u64 = 0xc7a849b6e34e7c0e;
pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
/// Bytes after each destination, which the harness fills with `FILL`.
pub const GUARD: usize = 4;
pub const FILL: u8 = 0xa5;
pub const BURST_BITS: usize = 116;
pub const BURST_DATA_BITS: usize = 114;
/// A FACCH/H block spans six bursts; speech uses the first four.
pub const BURSTS_LEN: usize = 6 * BURST_BITS;
pub const INTERLEAVED_LEN: usize = 4 * BURST_DATA_BITS;
pub const CODED_LEN: usize = 228;
pub const HR_BYTES: usize = 14;
/// An HR frame after RFC 5993's ToC octet, which the encoder skips.
pub const HR_RFC5993_BYTES: usize = HR_BYTES + 1;
pub const FACCH_BYTES: usize = 23;
/// Bits of a speech block in its four bursts: half of each burst's data and one
/// stealing flag per burst. The encoders leave the other positions alone.
pub const SPEECH_BLOCK_BITS: usize = CODED_LEN + 4;
/// Bits of a FACCH/H block in its six bursts: 456 coded bits and eight stealing flags.
pub const FACCH_BLOCK_BITS: usize = 456 + 8;
/// Coded bits the speech decoder compares, the convolutionally coded ones.
pub const SPEECH_CONV_BITS: i32 = 211;
/// `upstream` decodes replaying `test_hr`, and `upstream_offset` FACCH/H decodes
/// replaying `test_facch`, in `tests/coding/coding_test.ok`.
pub const UPSTREAM_DECODES: usize = 4;
pub const UPSTREAM_FACCH_DECODES: usize = 9;

/// Record groups in file order, with their sizes.
pub const SECTIONS: &[(&str, usize)] = &[
    ("table", 3),
    ("interleave", 6),
    ("upstream", 20),
    ("encode", 260),
    ("decode", 520),
];

/// The tables, in file order, with their lengths. The interleaving table holds `j`,
/// then `B`, for each of the 228 coded bits.
pub const TABLES: [(&str, usize); 3] = [
    ("gsm620_unvoiced_bitorder", 112),
    ("gsm620_voiced_bitorder", 112),
    ("gsm0503_tch_hr_interleaving", 456),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    Table {
        name: String,
        values: Vec<u16>,
    },
    /// `gsm0503_tch_hr_interleave()`, or with `inverse` `_deinterleave()`.
    Interleave {
        inverse: bool,
        case: String,
        input: Vec<u8>,
        /// Includes the guard bytes.
        output: Vec<u8>,
    },
    /// `gsm0503_tch_hr_encode()` into bursts that start as `FILL`. `len` is the length
    /// passed, which may be negative; `data` holds that many bytes.
    Encode {
        case: String,
        len: i32,
        data: Vec<u8>,
        rc: i32,
        /// Includes the guard bytes.
        bursts: Vec<u8>,
    },
    /// `gsm0503_tch_hr_decode2()`. `n_errors` and `n_bits_total` start as -1.
    Decode {
        case: String,
        odd: bool,
        input: Vec<i8>,
        rc: i32,
        n_errors: i32,
        n_bits_total: i32,
        /// Includes the guard bytes.
        data: Vec<u8>,
    },
    /// `gsm0503_tch_hr_facch_encode()` into bursts that start as `FILL`.
    FacchEncode {
        case: String,
        data: Vec<u8>,
        rc: i32,
        /// Includes the guard bytes.
        bursts: Vec<u8>,
    },
    /// `gsm0503_tch_hr_facch_decode()`. `n_errors` and `n_bits_total` start as -1.
    FacchDecode {
        case: String,
        input: Vec<i8>,
        rc: i32,
        n_errors: i32,
        n_bits_total: i32,
        /// Includes the guard bytes.
        data: Vec<u8>,
    },
    /// Upstream's `test_facch`: three FACCH/H blocks encoded four bursts apart into
    /// sixteen zeroed bursts.
    FacchOffsets {
        data: Vec<u8>,
        bursts: Vec<u8>,
    },
}

impl Record {
    fn section(&self) -> &'static str {
        match self {
            Record::Table { .. } => "table",
            Record::Interleave { .. } => "interleave",
            Record::FacchOffsets { .. } => "upstream",
            Record::Encode { case, .. } | Record::Decode { case, .. } if case == "upstream" => {
                "upstream"
            }
            Record::FacchDecode { case, .. } if case == "upstream_offset" => "upstream",
            Record::Encode { case, .. } | Record::FacchEncode { case, .. }
                if !case.ends_with("_source") =>
            {
                "encode"
            }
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

fn flag(value: &str) -> Result<bool, String> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(format!("bad flag {value}")),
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
        Some(kind @ (r#""interleave""# | r#""deinterleave""#)) => {
            expect(&["kind", "case", "in", "out"])?;
            Ok(Record::Interleave {
                inverse: kind == r#""deinterleave""#,
                case: text(1)?,
                input: bytes(2)?,
                output: bytes(3)?,
            })
        }
        Some(r#""encode""#) => {
            expect(&["kind", "case", "len", "data", "rc", "bursts"])?;
            let len: i32 = parsed(value(2))?;
            let data = bytes(3)?;
            if usize::try_from(len).unwrap_or(0) != data.len() {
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
                "odd",
                "input",
                "rc",
                "n_errors",
                "n_bits_total",
                "data",
            ])?;
            Ok(Record::Decode {
                case: text(1)?,
                odd: flag(value(2))?,
                input: soft(bytes(3)?),
                rc: parsed(value(4))?,
                n_errors: parsed(value(5))?,
                n_bits_total: parsed(value(6))?,
                data: bytes(7)?,
            })
        }
        Some(r#""facch_encode""#) => {
            expect(&["kind", "case", "data", "rc", "bursts"])?;
            Ok(Record::FacchEncode {
                case: text(1)?,
                data: bytes(2)?,
                rc: parsed(value(3))?,
                bursts: bytes(4)?,
            })
        }
        Some(r#""facch_decode""#) => {
            expect(&[
                "kind",
                "case",
                "input",
                "rc",
                "n_errors",
                "n_bits_total",
                "data",
            ])?;
            Ok(Record::FacchDecode {
                case: text(1)?,
                input: soft(bytes(2)?),
                rc: parsed(value(3))?,
                n_errors: parsed(value(4))?,
                n_bits_total: parsed(value(5))?,
                data: bytes(6)?,
            })
        }
        Some(r#""facch_offsets""#) => {
            expect(&["kind", "data", "bursts"])?;
            Ok(Record::FacchOffsets {
                data: bytes(1)?,
                bursts: bytes(2)?,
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

/// Checks a block's bursts: exactly `written` positions written with bits.
fn block_bursts(what: &str, bursts: &[u8], written: usize) -> Result<(), String> {
    guard(what, bursts, BURSTS_LEN)?;
    let bursts = &bursts[..BURSTS_LEN];
    if bursts.iter().any(|bit| *bit > 1 && *bit != FILL) {
        return Err(format!("{what}: bursts must be unpacked bits"));
    }
    let count = bursts.iter().filter(|bit| **bit != FILL).count();
    if count != written {
        return Err(format!("{what}: wrote {count} burst positions"));
    }
    Ok(())
}

fn soft_input(what: &str, input: &[i8]) -> Result<(), String> {
    if input.len() != BURSTS_LEN {
        return Err(format!("{what}: input must be six bursts"));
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

fn check_table(record: &Record, (expected, len): (&str, usize)) -> Result<(), String> {
    let Record::Table { name, values } = record else {
        return Err(format!("expected the {expected} table"));
    };
    if name != expected || values.len() != len {
        return Err(format!("{name}: unexpected table"));
    }
    let permutation = |values: &[u16]| {
        let mut sorted = values.to_vec();
        sorted.sort_unstable();
        sorted.iter().enumerate().all(|(i, v)| usize::from(*v) == i)
    };
    let valid = match name.as_str() {
        "gsm620_unvoiced_bitorder" | "gsm620_voiced_bitorder" => {
            // Both orders put the two mode bits, 34 and 35, at 94 and 93, which the
            // decoder reads to pick the order.
            permutation(values) && values[93] == 35 && values[94] == 34
        }
        _ => {
            // Each burst position is used once, with bursts 0 and 1 taking even and
            // bursts 2 and 3 odd data bits.
            let mut positions: Vec<(u16, u16)> =
                values.chunks(2).map(|pair| (pair[1], pair[0])).collect();
            let halves = positions.iter().all(|&(burst, j)| {
                burst < 4 && usize::from(j) < BURST_DATA_BITS && (j % 2 == 1) == (burst >= 2)
            });
            positions.sort_unstable();
            positions.dedup();
            halves && positions.len() == CODED_LEN
        }
    };
    if !valid {
        return Err(format!("{name}: table values are inconsistent"));
    }
    Ok(())
}

fn check(record: &Record) -> Result<(), String> {
    match record {
        Record::Table { .. } => Ok(()),
        Record::Interleave {
            inverse,
            case,
            input,
            output,
        } => {
            let (input_len, output_len) = if *inverse {
                (INTERLEAVED_LEN, CODED_LEN)
            } else {
                (CODED_LEN, INTERLEAVED_LEN)
            };
            if input.len() != input_len {
                return Err(format!("{case}: unexpected interleaver input"));
            }
            guard(case, output, output_len)
        }
        Record::Encode {
            case,
            len,
            rc,
            bursts,
            ..
        } => {
            let written = match usize::try_from(*len) {
                Ok(0 | HR_BYTES | HR_RFC5993_BYTES) => SPEECH_BLOCK_BITS,
                Ok(FACCH_BYTES) => FACCH_BLOCK_BITS,
                _ => 0,
            };
            if *rc != if written > 0 { 0 } else { -1 } {
                return Err(format!("{case}: unexpected result {rc}"));
            }
            block_bursts(case, bursts, written)
        }
        Record::FacchEncode {
            case,
            data,
            rc,
            bursts,
        } => {
            if data.len() != FACCH_BYTES || *rc != 0 {
                return Err(format!("{case}: unexpected FACCH/H encode"));
            }
            block_bursts(case, bursts, FACCH_BLOCK_BITS)
        }
        Record::Decode {
            case,
            odd,
            input,
            rc,
            n_errors,
            n_bits_total,
            data,
        } => {
            soft_input(case, input)?;
            // An odd frame never decodes as FACCH.
            let consistent = match rc {
                -1 => *n_bits_total == SPEECH_CONV_BITS || (*n_bits_total == 456 && !*odd),
                14 => *n_bits_total == SPEECH_CONV_BITS,
                23 => *n_bits_total == 456 && !*odd,
                _ => false,
            };
            if !consistent || !(0..=*n_bits_total).contains(n_errors) {
                return Err(format!("{case}: inconsistent decode result"));
            }
            decoded(case, data, FACCH_BYTES, *rc)
        }
        Record::FacchDecode {
            case,
            input,
            rc,
            n_errors,
            n_bits_total,
            data,
        } => {
            soft_input(case, input)?;
            let consistent = match (rc, n_bits_total) {
                (-1, -1) => *n_errors == -1,
                (-1 | 23, 456) => (0..=456).contains(n_errors),
                _ => false,
            };
            if !consistent {
                return Err(format!("{case}: inconsistent FACCH/H decode result"));
            }
            decoded(case, data, FACCH_BYTES, *rc)
        }
        Record::FacchOffsets { data, bursts } => {
            if data.len() != FACCH_BYTES
                || bursts.len() != 16 * BURST_BITS
                || bursts.iter().any(|bit| *bit > 1)
            {
                return Err("facch_offsets: unexpected record".to_owned());
            }
            Ok(())
        }
    }
}

/// Check everything but the fingerprint, so corrupted copies reach these checks.
pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut lines = text.lines();
    let metadata = format!(r#"{{"schema":"gsm0503-tch-hr-v1","libosmocore_commit":"{COMMIT}"}}"#);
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
    for (record, table) in records.iter().zip(TABLES) {
        check_table(record, table)?;
    }
    records.iter().try_for_each(check)?;
    let count = |matches: &dyn Fn(&Record) -> bool| records.iter().filter(|r| matches(r)).count();
    if count(&|r| matches!(r, Record::Decode { case, .. } if case == "upstream"))
        != UPSTREAM_DECODES
        || count(&|r| matches!(r, Record::FacchDecode { case, .. } if case == "upstream_offset"))
            != UPSTREAM_FACCH_DECODES
    {
        return Err("unexpected number of upstream replays".to_owned());
    }
    for rc in [-1, 14, 23] {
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
        swapped.swap(3, 4);
        swapped.join("\n") + "\n"
    };
    for (index, corrupt) in [
        replace("gsm0503-tch-hr-v1", "gsm0503-tch-hr-v2"),
        replace(COMMIT, "0000000000000000000000000000000000000000"),
        replace(
            r#""name":"gsm620_voiced_bitorder""#,
            r#""name":"gsm620_unvoiced_bitorder""#,
        ),
        replace(r#""values":"3 25 "#, r#""values":"3 3 "#),
        replace(r#""values":"0 0 1 2 "#, r#""values":"0 0 0 2 "#),
        replace(r#""case":"upstream""#, r#""case":"replayed""#),
        replace(
            r#""case":"walking_bit_unvoiced""#,
            r#""case":"walking_bit_unvoiced_source""#,
        ),
        edit_line(r#""kind":"encode""#, r#""rc":0"#, r#""rc":-1"#),
        edit_line(r#""kind":"encode""#, r#""len":14"#, r#""len":13"#),
        edit_line(r#""kind":"encode""#, r#""len":-1"#, r#""len":1"#),
        edit_line(r#""kind":"encode""#, "a5a5a5a5\"}", "a5a5a500\"}"),
        edit_line(r#""kind":"facch_encode""#, r#""rc":0"#, r#""rc":1"#),
        edit_line(r#""kind":"decode""#, r#""rc":14"#, r#""rc":23"#),
        edit_line(
            r#""kind":"decode""#,
            r#""n_bits_total":211"#,
            r#""n_bits_total":456"#,
        ),
        edit_line(r#""kind":"decode""#, r#""odd":0,"#, r#""odd":2,"#),
        edit_line(r#""kind":"decode""#, r#""n_errors":0"#, r#""n_errors":-1"#),
        edit_line(r#""kind":"decode""#, "a5a5a5a5\"}", "a5a5a500\"}"),
        edit_line(r#""kind":"decode""#, r#""input":"7f"#, r#""input":"80"#),
        edit_line(
            r#""kind":"facch_decode""#,
            r#""n_bits_total":-1"#,
            r#""n_bits_total":456"#,
        ),
        edit_line(r#""kind":"facch_decode""#, r#""rc":23"#, r#""rc":14"#),
        edit_line(r#""kind":"interleave""#, "a5a5a5a5\"}", "a5a5a5\"}"),
        edit_line(
            r#""kind":"facch_offsets""#,
            r#""bursts":"0"#,
            r#""bursts":"02"#,
        ),
        edit_line(r#""kind":"encode""#, r#""rc":0"#, r#""rc":0,"extra":1"#),
        {
            // A FACCH result from an odd frame.
            let line = lines
                .iter()
                .find(|line| line.contains(r#""kind":"decode""#) && line.contains(r#""rc":23"#))
                .expect("a FACCH decode");
            text.replacen(line, &line.replacen(r#""odd":0"#, r#""odd":1"#, 1), 1)
        },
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

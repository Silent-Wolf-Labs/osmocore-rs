//! Shared reader for the GSM 05.03 RACH and SCH fixture. Checks the shape of the C
//! observations; the expected results come only from the recording.

pub const FINGERPRINT: u64 = 0x5b874a919387895b;
pub const COMMIT: &str = "950430e829a3dc1d162aa241bc0505745c5a7311";
/// Bytes after each burst and SCH destination, which the harness fills with `FILL`.
pub const GUARD: usize = 4;
pub const FILL: u8 = 0xa5;
pub const RACH_BITS: usize = 36;
pub const SCH_BITS: usize = 78;
pub const SCH_INFO_BYTES: usize = 4;
/// What a RACH decode's RA destination holds when C leaves it alone.
pub const RA8_FILL: u16 = FILL as u16;
pub const RA11_FILL: u16 = u16::from_le_bytes([FILL, FILL]);
/// Upstream's `test_rach` and `test_rach_ext`: every RA with three BSICs, encoded and
/// decoded.
pub const UPSTREAM_RACH: usize = 3 * (256 + 2048);
/// Upstream's 11-bit bursts in `coding_test.c`, and its `test_sch` blocks.
pub const UPSTREAM_SAMPLES: usize = 6;
pub const UPSTREAM_SCH: usize = 3;

/// Record groups in file order, with their sizes.
pub const SECTIONS: &[(&str, usize)] = &[
    (
        "upstream",
        2 * UPSTREAM_RACH + UPSTREAM_SAMPLES + 2 * UPSTREAM_SCH,
    ),
    ("encode", 181),
    ("decode", 439),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// `gsm0503_rach_ext_encode()` into a burst that starts as `FILL`.
    RachEncode {
        case: String,
        ra: u16,
        bsic: u8,
        is_11bit: bool,
        rc: i32,
        /// Includes the guard bytes.
        burst: Vec<u8>,
    },
    /// `gsm0503_rach_decode_ber()`, or with `is_11bit` `gsm0503_rach_ext_decode_ber()`.
    /// `ra` is what the destination held afterwards; it starts as `FILL` in every byte,
    /// and `n_errors` and `n_bits_total` as -1.
    RachDecode {
        case: String,
        bsic: u8,
        is_11bit: bool,
        input: Vec<i8>,
        rc: i32,
        ra: u16,
        n_errors: i32,
        n_bits_total: i32,
    },
    /// `gsm0503_sch_encode()` into a burst that starts as `FILL`.
    SchEncode {
        case: String,
        info: Vec<u8>,
        rc: i32,
        /// Includes the guard bytes.
        burst: Vec<u8>,
    },
    /// `gsm0503_sch_decode()` into a destination that starts as `FILL`.
    SchDecode {
        case: String,
        input: Vec<i8>,
        rc: i32,
        /// Includes the guard bytes.
        info: Vec<u8>,
    },
}

impl Record {
    pub fn case(&self) -> &str {
        match self {
            Record::RachEncode { case, .. }
            | Record::RachDecode { case, .. }
            | Record::SchEncode { case, .. }
            | Record::SchDecode { case, .. } => case,
        }
    }

    fn section(&self) -> &'static str {
        match self {
            _ if matches!(self.case(), "upstream" | "upstream_sample") => "upstream",
            Record::RachEncode { case, .. } | Record::SchEncode { case, .. }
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
        Some(r#""rach_encode""#) => {
            expect(&["kind", "case", "ra", "bsic", "is_11bit", "rc", "burst"])?;
            Ok(Record::RachEncode {
                case: text(1)?,
                ra: parsed(value(2))?,
                bsic: parsed(value(3))?,
                is_11bit: flag(value(4))?,
                rc: parsed(value(5))?,
                burst: bytes(6)?,
            })
        }
        Some(r#""rach_decode""#) => {
            expect(&[
                "kind",
                "case",
                "bsic",
                "is_11bit",
                "input",
                "rc",
                "ra",
                "n_errors",
                "n_bits_total",
            ])?;
            Ok(Record::RachDecode {
                case: text(1)?,
                bsic: parsed(value(2))?,
                is_11bit: flag(value(3))?,
                input: soft(bytes(4)?),
                rc: parsed(value(5))?,
                ra: parsed(value(6))?,
                n_errors: parsed(value(7))?,
                n_bits_total: parsed(value(8))?,
            })
        }
        Some(r#""sch_encode""#) => {
            expect(&["kind", "case", "info", "rc", "burst"])?;
            Ok(Record::SchEncode {
                case: text(1)?,
                info: bytes(2)?,
                rc: parsed(value(3))?,
                burst: bytes(4)?,
            })
        }
        Some(r#""sch_decode""#) => {
            expect(&["kind", "case", "input", "rc", "info"])?;
            Ok(Record::SchDecode {
                case: text(1)?,
                input: soft(bytes(2)?),
                rc: parsed(value(3))?,
                info: bytes(4)?,
            })
        }
        other => Err(format!("unknown kind {other:?}")),
    }
}

fn guard(what: &str, output: &[u8], len: usize) -> Result<(), String> {
    if output.len() != len + GUARD {
        return Err(format!("{what}: destination must include the guard"));
    }
    if output[len..].iter().any(|byte| *byte != FILL) {
        return Err(format!("{what}: wrote past the requested length"));
    }
    Ok(())
}

/// Checks that an encoder wrote every bit of its burst and nothing after it.
fn burst(what: &str, burst: &[u8], len: usize) -> Result<(), String> {
    guard(what, burst, len)?;
    if burst[..len].iter().any(|bit| *bit > 1) {
        return Err(format!("{what}: bursts must be unpacked bits"));
    }
    Ok(())
}

fn soft_input(what: &str, input: &[i8], len: usize) -> Result<(), String> {
    if input.len() != len {
        return Err(format!("{what}: input must be one burst"));
    }
    if input.contains(&-128) {
        return Err(format!("{what}: -128 is outside the sbit_t range"));
    }
    Ok(())
}

fn check(record: &Record) -> Result<(), String> {
    match record {
        Record::RachEncode {
            case, rc, burst: b, ..
        } => {
            if *rc != 0 {
                return Err(format!("{case}: RACH encoding never fails"));
            }
            burst(case, b, RACH_BITS)
        }
        Record::RachDecode {
            case,
            is_11bit,
            input,
            rc,
            ra,
            n_errors,
            n_bits_total,
            ..
        } => {
            soft_input(case, input, RACH_BITS)?;
            let (limit, fill) = if *is_11bit {
                (1 << 11, RA11_FILL)
            } else {
                (1 << 8, RA8_FILL)
            };
            let consistent = match rc {
                0 => *ra < limit,
                -1 => *ra == fill,
                _ => false,
            };
            if !consistent
                || *n_bits_total != RACH_BITS as i32
                || !(0..=*n_bits_total).contains(n_errors)
            {
                return Err(format!("{case}: inconsistent RACH decode result"));
            }
            Ok(())
        }
        Record::SchEncode {
            case,
            info,
            rc,
            burst: b,
        } => {
            if info.len() != SCH_INFO_BYTES || *rc != 0 {
                return Err(format!("{case}: unexpected SCH encode"));
            }
            burst(case, b, SCH_BITS)
        }
        Record::SchDecode {
            case,
            input,
            rc,
            info,
        } => {
            soft_input(case, input, SCH_BITS)?;
            guard(case, info, SCH_INFO_BYTES)?;
            // Only bit 0 of the last byte holds information, and only it is written.
            let consistent = match rc {
                0 => info[3] & 0xfe == FILL & 0xfe,
                -1 => info.iter().all(|byte| *byte == FILL),
                _ => false,
            };
            if !consistent {
                return Err(format!("{case}: inconsistent SCH decode result"));
            }
            Ok(())
        }
    }
}

/// Checks that each upstream replay decoded the RA it encoded.
fn upstream_pairs(records: &[Record]) -> Result<(), String> {
    let mut pairs = 0;
    for pair in records.windows(2) {
        if let [
            Record::RachEncode {
                case: encoded,
                ra: sent,
                bsic: sent_bsic,
                is_11bit: sent_11bit,
                ..
            },
            Record::RachDecode {
                case: decoded,
                ra,
                bsic,
                is_11bit,
                rc: 0,
                ..
            },
        ] = pair
            && encoded == "upstream"
            && decoded == "upstream"
            && (sent, sent_bsic, sent_11bit) == (ra, bsic, is_11bit)
        {
            pairs += 1;
        }
    }
    if pairs != UPSTREAM_RACH {
        return Err(format!("{pairs} upstream RACH round trips"));
    }
    Ok(())
}

/// Check everything but the fingerprint, so corrupted copies reach these checks.
pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut lines = text.lines();
    let metadata = format!(r#"{{"schema":"gsm0503-rach-sch-v1","libosmocore_commit":"{COMMIT}"}}"#);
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
    records.iter().try_for_each(check)?;
    upstream_pairs(&records)?;
    let count = |matches: &dyn Fn(&Record) -> bool| records.iter().filter(|r| matches(r)).count();
    if count(&|r| matches!(r, Record::RachDecode { case, rc: 0, .. } if case == "upstream_sample"))
        != UPSTREAM_SAMPLES
        || count(&|r| matches!(r, Record::SchDecode { case, rc: 0, .. } if case == "upstream"))
            != UPSTREAM_SCH
    {
        return Err("unexpected number of upstream replays".to_owned());
    }
    for is_11bit in [false, true] {
        for rc in [0, -1] {
            let found = count(&|r| {
                matches!(r, Record::RachDecode { is_11bit: f, rc: c, .. }
                    if *f == is_11bit && *c == rc)
            });
            if found == 0 {
                return Err(format!("must record a RACH decode returning {rc}"));
            }
        }
    }
    if count(&|r| matches!(r, Record::SchDecode { rc: -1, .. })) == 0 {
        return Err("must record a failed SCH decode".to_owned());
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
        swapped.swap(1, 2);
        swapped.join("\n") + "\n"
    };
    let rach_failure = r#""rc":-1,"ra":165,"#;
    for (index, corrupt) in [
        replace("gsm0503-rach-sch-v1", "gsm0503-rach-sch-v2"),
        replace(COMMIT, "0000000000000000000000000000000000000000"),
        replace(r#""case":"upstream""#, r#""case":"replayed""#),
        replace(r#""case":"every_bsic""#, r#""case":"every_bsic_source""#),
        edit_line(r#""kind":"rach_encode""#, r#""rc":0"#, r#""rc":-1"#),
        edit_line(
            r#""kind":"rach_encode""#,
            r#""is_11bit":0"#,
            r#""is_11bit":2"#,
        ),
        edit_line(r#""kind":"rach_encode""#, "a5a5a5a5\"}", "a5a5a500\"}"),
        edit_line(r#""kind":"rach_encode""#, r#""burst":"0"#, r#""burst":"02"#),
        edit_line(r#""kind":"rach_decode""#, r#""ra":0,"#, r#""ra":1,"#),
        edit_line(
            r#""kind":"rach_decode""#,
            rach_failure,
            r#""rc":-1,"ra":0,"#,
        ),
        edit_line(
            r#""kind":"rach_decode""#,
            r#""n_bits_total":36"#,
            r#""n_bits_total":42"#,
        ),
        edit_line(
            r#""kind":"rach_decode""#,
            r#""n_errors":0"#,
            r#""n_errors":-1"#,
        ),
        edit_line(
            r#""kind":"rach_decode""#,
            r#""input":"7f"#,
            r#""input":"80"#,
        ),
        edit_line(r#""kind":"sch_encode""#, r#""rc":0"#, r#""rc":1"#),
        edit_line(r#""kind":"sch_decode""#, r#""rc":0"#, r#""rc":-1"#),
        edit_line(r#""kind":"sch_decode""#, "a5a5a5a5\"}", "a5a5a500\"}"),
        edit_line(r#""kind":"sch_encode""#, r#""rc":0"#, r#""rc":0,"extra":1"#),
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

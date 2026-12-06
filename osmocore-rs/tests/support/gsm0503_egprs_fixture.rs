//! Shared reader for the GSM 05.03 EGPRS fixture. Checks the shape of the C
//! observations; the expected results come only from the recording.

pub const FINGERPRINT: u64 = 0x52d3813df9d0de95;
pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
/// Bytes after each destination, which the harness fills with `FILL`.
pub const GUARD: usize = 4;
pub const FILL: u8 = 0xa5;
/// Unpacked bits in four GMSK bursts, MCS-1 to MCS-4.
pub const GMSK_LEN: usize = 464;
/// Unpacked bits in four 8PSK bursts, MCS-5 to MCS-9.
pub const PSK_LEN: usize = 1392;
/// The decode destination: the longest uplink block, MCS-9.
pub const MAX_UL: usize = 155;
/// C's return codes.
pub const EOVERFLOW: i32 = -75;
pub const EIO: i32 = -5;
pub const ENOTSUP: i32 = -95;
pub const EINVAL: i32 = -22;
pub const EFAULT: i32 = -14;

/// For MCS-1 to MCS-9: downlink and uplink bytes, the bits of one data block's mother
/// code, which C counts as `n_bits_total`, and the coded data bits each sends.
pub const MCS: [(usize, usize, i32, i32); 9] = [
    (27, 27, 588, 372),
    (33, 33, 732, 372),
    (42, 42, 948, 372),
    (49, 49, 1116, 372),
    (60, 61, 1404, 1248),
    (78, 79, 1836, 1248),
    (118, 119, 1404, 612),
    (142, 143, 1692, 612),
    (154, 155, 1836, 612),
];

/// Record groups in file order, with their sizes.
pub const SECTIONS: &[(&str, usize)] = &[("upstream", 2), ("encode", 467), ("decode", 327)];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// `gsm0503_pdtch_egprs_encode()` into bursts that start as `FILL`.
    Encode {
        case: String,
        data: Vec<u8>,
        rc: i32,
        /// 464 or, unless 464 bits were written, 1392 bits, then the guard bytes.
        bursts: Vec<u8>,
    },
    /// `gsm0503_pdtch_egprs_decode()` of `nbits` soft bits into a destination that
    /// starts as `FILL`. `n_errors` and `n_bits_total` start as -1.
    Decode {
        case: String,
        input: Vec<i8>,
        rc: i32,
        n_errors: i32,
        n_bits_total: i32,
        /// `MAX_UL` bytes, then the guard bytes.
        data: Vec<u8>,
    },
}

impl Record {
    fn section(&self) -> &'static str {
        match self {
            Record::Encode { case, .. } | Record::Decode { case, .. } if case == "upstream" => {
                "upstream"
            }
            Record::Encode { .. } => "encode",
            Record::Decode { .. } => "decode",
        }
    }
}

/// The MCS, 1 to 9, of a downlink block length.
pub fn downlink_mcs(len: usize) -> Option<usize> {
    MCS.iter()
        .position(|mcs| mcs.0 == len)
        .map(|index| index + 1)
}

/// The MCS, 1 to 9, of a decode's return value: the uplink block's bytes.
pub fn uplink_mcs(rc: i32) -> Option<usize> {
    MCS.iter()
        .position(|mcs| usize::try_from(rc) == Ok(mcs.1))
        .map(|index| index + 1)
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

/// Splits a flat JSON object into keys and raw values.
fn fields(line: &str) -> Result<Vec<(&str, &str)>, String> {
    let body = line
        .strip_prefix('{')
        .and_then(|line| line.strip_suffix('}'))
        .ok_or_else(|| format!("not an object: {line}"))?;
    let mut fields = Vec::new();
    let mut rest = body;
    while !rest.is_empty() {
        let (key, value) = rest
            .split_once(':')
            .ok_or_else(|| format!("bad field {rest}"))?;
        let end = value.find(',').unwrap_or(value.len());
        let key = key
            .strip_prefix('"')
            .and_then(|key| key.strip_suffix('"'))
            .ok_or_else(|| format!("bad key {key}"))?;
        fields.push((key, &value[..end]));
        rest = &value[end..];
        if let Some(next) = rest.strip_prefix(',') {
            if next.is_empty() {
                return Err("trailing comma".to_owned());
            }
            rest = next;
        }
    }
    Ok(fields)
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
        Some(r#""encode""#) => {
            expect(&["kind", "case", "len", "data", "rc", "bursts"])?;
            let data = bytes(3)?;
            if parsed::<usize>(value(2))? != data.len() {
                return Err("encode length differs from its data".to_owned());
            }
            Ok(Record::Encode {
                case: text(1)?,
                data,
                rc: parsed(value(4))?,
                bursts: bytes(5)?,
            })
        }
        Some(r#""decode""#) => {
            expect(&[
                "kind",
                "case",
                "nbits",
                "input",
                "rc",
                "n_errors",
                "n_bits_total",
                "data",
            ])?;
            let input: Vec<i8> = bytes(3)?.into_iter().map(|byte| byte as i8).collect();
            if parsed::<usize>(value(2))? != input.len() {
                return Err("decode length differs from its input".to_owned());
            }
            Ok(Record::Decode {
                case: text(1)?,
                input,
                rc: parsed(value(4))?,
                n_errors: parsed(value(5))?,
                n_bits_total: parsed(value(6))?,
                data: bytes(7)?,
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

fn check(record: &Record) -> Result<(), String> {
    match record {
        Record::Encode {
            case,
            data,
            rc,
            bursts,
        } => {
            let mcs = downlink_mcs(data.len());
            let written = match (*rc, mcs) {
                (-1, _) => None,
                (464, Some(1..=4)) => Some(GMSK_LEN),
                (1392, Some(5..=9)) => Some(PSK_LEN),
                _ => return Err(format!("{case}: unexpected encode result {rc}")),
            };
            let len = written.unwrap_or(PSK_LEN);
            guard(case, bursts, len)?;
            match written {
                None if bursts.iter().any(|byte| *byte != FILL) => {
                    Err(format!("{case}: a refused encode wrote bursts"))
                }
                Some(len) if bursts[..len].iter().any(|bit| *bit > 1) => {
                    Err(format!("{case}: expected {len} unpacked bits"))
                }
                _ => Ok(()),
            }
        }
        Record::Decode {
            case,
            input,
            rc,
            n_errors,
            n_bits_total,
            data,
        } => {
            if input.contains(&-128) {
                return Err(format!("{case}: -128 is outside the sbit_t range"));
            }
            guard(case, data, MAX_UL)?;
            let burst_len = matches!(input.len(), GMSK_LEN | PSK_LEN);
            let consistent = match *rc {
                EOVERFLOW => !burst_len && data.iter().all(|byte| *byte == FILL),
                EIO | ENOTSUP | EINVAL => burst_len && *n_errors == 0 && *n_bits_total == 0,
                EFAULT => {
                    // The first data block failed, or for MCS-7 to MCS-9 the second.
                    let totals = MCS.iter().flat_map(|mcs| [mcs.2, 2 * mcs.2]);
                    burst_len
                        && totals.into_iter().any(|total| total == *n_bits_total)
                        && (0..=*n_bits_total).contains(n_errors)
                }
                rc => match uplink_mcs(rc) {
                    Some(mcs) => {
                        let (_, _, total, _) = MCS[mcs - 1];
                        let blocks = if mcs >= 7 { 2 } else { 1 };
                        let len = if mcs <= 4 { GMSK_LEN } else { PSK_LEN };
                        input.len() == len
                            && *n_bits_total == blocks * total
                            && (0..=*n_bits_total).contains(n_errors)
                    }
                    None => false,
                },
            };
            if !consistent || (*rc == EOVERFLOW && (*n_errors, *n_bits_total) != (0, 0)) {
                return Err(format!("{case}: inconsistent decode result {rc}"));
            }
            Ok(())
        }
    }
}

/// Check everything but the fingerprint, so corrupted copies reach these checks.
pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut lines = text.lines();
    let metadata = format!(r#"{{"schema":"gsm0503-egprs-v1","libosmocore_commit":"{COMMIT}"}}"#);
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
    // Upstream encodes its MCS-1 block, which the uplink decoder rejects.
    match &records[..2] {
        [
            Record::Encode { rc: 464, .. },
            Record::Decode { rc: EIO, .. },
        ] => Ok(records),
        _ => Err("unexpected upstream replay".to_owned()),
    }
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
        swapped.swap(100, 600);
        swapped.join("\n") + "\n"
    };
    for (index, corrupt) in [
        replace("gsm0503-egprs-v1", "gsm0503-egprs-v2"),
        replace(COMMIT, "0000000000000000000000000000000000000000"),
        replace(r#""case":"upstream""#, r#""case":"replayed""#),
        edit_line(r#""kind":"encode""#, r#""rc":464"#, r#""rc":1392"#),
        edit_line(r#""kind":"encode""#, r#""rc":-1"#, r#""rc":464"#),
        edit_line(r#""kind":"encode""#, "a5a5a5a5\"}", "a5a5a500\"}"),
        edit_line(r#""kind":"encode""#, r#""len":27"#, r#""len":28"#),
        edit_line(
            r#""case":"invalid_length""#,
            r#""bursts":"a5"#,
            r#""bursts":"00"#,
        ),
        edit_line(r#""case":"usf_mcs5""#, r#""bursts":"0"#, r#""bursts":"02"#),
        edit_line(r#""kind":"decode""#, r#""rc":27"#, r#""rc":33"#),
        edit_line(
            r#""kind":"decode""#,
            r#""n_bits_total":588"#,
            r#""n_bits_total":372"#,
        ),
        edit_line(r#""kind":"decode""#, r#""n_errors":0"#, r#""n_errors":-1"#),
        edit_line(
            r#""kind":"decode""#,
            r#""rc":-5,"n_errors":0"#,
            r#""rc":-5,"n_errors":1"#,
        ),
        edit_line(r#""kind":"decode""#, "a5a5a5a5\"}", "a5a5a500\"}"),
        edit_line(r#""kind":"decode""#, r#""input":"7f"#, r#""input":"80"#),
        edit_line(r#""kind":"decode""#, r#""nbits":464"#, r#""nbits":465"#),
        edit_line(r#""case":"invalid_length""#, r#""rc":-75"#, r#""rc":-5"#),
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

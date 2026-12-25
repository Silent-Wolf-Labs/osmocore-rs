//! Shared reader for the BSSLAP (3GPP TS 48.071) fixture. Checks the shape of the C
//! observations; the expected results come only from the recording.

pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
const SCHEMA: &str = "bsslap-v1";
const FINGERPRINT: u64 = 0xcddc30a52c36ee41;

/// The sections in file order: the kind of record, the count, and the keys after the kind.
pub const SECTIONS: [(&str, usize, &[&str]); 3] = [
    ("name", 256, &["type", "text"]),
    (
        "encode",
        2338,
        &["type", "cell_id", "ta", "chan_desc", "cause", "rc", "out"],
    ),
    (
        "decode",
        3991,
        &[
            "in",
            "rc",
            "type",
            "cell_id",
            "ta",
            "chan_desc",
            "cause",
            "err_rc",
            "err_type",
            "err_iei",
            "err_cause",
            "log",
        ],
    ),
];

/// The fields of a message, or `None` for one that its message type doesn't have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fields {
    pub message_type: u8,
    pub cell_id: Option<u16>,
    pub timing_advance: Option<u8>,
    pub channel: Option<[u8; 3]>,
    pub cause: Option<u8>,
}

/// C's `struct osmo_bsslap_err`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodeError {
    pub rc: i32,
    pub message_type: i32,
    pub iei: i32,
    pub cause: u8,
    pub log: String,
}

/// One observation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// The name of a message type.
    Name { message_type: u8, text: String },
    /// A message, the result, and the octets appended.
    Encode {
        fields: Fields,
        rc: i32,
        out: Vec<u8>,
    },
    /// Octets, the result, and what C wrote, also after an error.
    Decode {
        octets: Vec<u8>,
        rc: i32,
        fields: Fields,
        error: Option<DecodeError>,
    },
}

fn fingerprint(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

/// The values of a line that has exactly these keys.
fn values<'a>(line: &'a str, kind: &str, keys: &[&str]) -> Result<Vec<&'a str>, String> {
    let bad = || format!("expected a {kind} record with {keys:?}: {line}");
    let body = line
        .strip_prefix(&format!("{{\"kind\":\"{kind}\",\""))
        .and_then(|line| line.strip_suffix("\"}"))
        .ok_or_else(bad)?;
    let mut values = Vec::new();
    let mut names = keys.iter();
    for field in body.split("\",\"") {
        let (key, value) = field.split_once("\":\"").ok_or_else(bad)?;
        if names.next() != Some(&key) || value.contains('"') {
            return Err(bad());
        }
        values.push(value);
    }
    names.next().is_none().then_some(values).ok_or_else(bad)
}

fn number<T: std::str::FromStr + ToString>(text: &str) -> Result<T, String> {
    text.parse()
        .ok()
        .filter(|number: &T| number.to_string() == text)
        .ok_or_else(|| format!("bad number {text}"))
}

fn hex(text: &str) -> Result<Vec<u8>, String> {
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

/// `None` for "-".
fn optional<T>(
    text: &str,
    read: impl FnOnce(&str) -> Result<T, String>,
) -> Result<Option<T>, String> {
    (text != "-").then(|| read(text)).transpose()
}

fn fields(values: &[&str]) -> Result<Fields, String> {
    let octets = |text: &str| {
        let octets = hex(text)?;
        octets
            .try_into()
            .map_err(|_| format!("not 3 octets {text}"))
    };
    let fields = Fields {
        message_type: number(values[0])?,
        cell_id: optional(values[1], number)?,
        timing_advance: optional(values[2], number)?,
        channel: optional(values[3], octets)?,
        cause: optional(values[4], number)?,
    };
    let present = (
        fields.cell_id.is_some(),
        fields.timing_advance.is_some(),
        fields.channel.is_some(),
        fields.cause.is_some(),
    );
    let expected = match fields.message_type {
        2 => (true, true, false, false),
        10 | 12 => (false, false, false, true),
        11 => (true, true, true, true),
        13 => (false, true, false, false),
        _ => (false, false, false, false),
    };
    if present == expected {
        Ok(fields)
    } else {
        Err(format!("fields of another message {fields:?}"))
    }
}

fn record(kind: &str, keys: &[&str], line: &str) -> Result<Record, String> {
    let values = values(line, kind, keys)?;
    let inconsistent = || format!("inconsistent record {line}");
    match kind {
        "name" => {
            let text = values[1].to_owned();
            let message_type = number(values[0])?;
            (!text.is_empty())
                .then_some(Record::Name { message_type, text })
                .ok_or_else(inconsistent)
        }
        "encode" => {
            let (fields, rc, out) = (fields(&values[..5])?, number(values[5])?, hex(values[6])?);
            let written = if rc == -95 { 1 } else { rc };
            if written != out.len() as i32 || out.first() != Some(&fields.message_type) {
                return Err(inconsistent());
            }
            Ok(Record::Encode { fields, rc, out })
        }
        "decode" => {
            let octets = hex(values[0])?;
            let rc = number(values[1])?;
            let fields = fields(&values[2..7])?;
            let error = match values[7..] {
                ["-", "-", "-", "-", "-"] => None,
                [rc, message_type, iei, cause, log] => Some(DecodeError {
                    rc: number(rc)?,
                    message_type: number(message_type)?,
                    iei: number(iei)?,
                    cause: number(cause)?,
                    log: log.to_owned(),
                }),
                _ => unreachable!("the keys match"),
            };
            let expected_rc = error.as_ref().map_or(0, |error| error.rc);
            let logged = error
                .as_ref()
                .is_none_or(|error| error.rc == -22 && error.log.starts_with("Error decoding "));
            let first = octets.first().copied().unwrap_or(0);
            if rc != expected_rc || !logged || fields.message_type != first {
                return Err(inconsistent());
            }
            Ok(Record::Decode {
                octets,
                rc,
                fields,
                error,
            })
        }
        _ => unreachable!("no such section"),
    }
}

pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut lines = text.lines();
    let metadata = format!(r#"{{"schema":"{SCHEMA}","libosmocore_commit":"{COMMIT}"}}"#);
    if lines.next() != Some(metadata.as_str()) {
        return Err("metadata must name the schema and pinned revision".to_owned());
    }
    let mut records = Vec::new();
    for (kind, count, keys) in SECTIONS {
        for _ in 0..count {
            let line = lines.next().ok_or("the fixture ends early")?;
            records.push(record(kind, keys, line)?);
        }
    }
    match lines.next() {
        None => Ok(records),
        Some(line) => Err(format!("after the last section: {line}")),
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

/// `parse` must report every edit that breaks a rule.
pub fn check_corruptions(text: &str) {
    let replace = |from: &str, to: &str| {
        assert!(text.contains(from), "corruption target {from} is missing");
        text.replacen(from, to, 1)
    };
    let lines = text.lines().collect::<Vec<_>>();
    let mut corrupt = vec![
        lines[..lines.len() - 1].join("\n"),
        format!("{text}{}\n", lines[lines.len() - 1]),
    ];
    corrupt.extend(
        [
            (SCHEMA, "bsslap-v2"),
            (COMMIT, "0000000000000000000000000000000000000000"),
            (r#""kind":"encode""#, r#""kind":"decode""#),
            (r#""type":"1""#, r#""type":"01""#),
            (r#""type":"1""#, r#""type":"256""#),
            (r#""text":"TA Request""#, r#""text":"""#),
            (r#""cell_id":"4660""#, r#""cell_id":"-""#),
            (r#""cell_id":"4660""#, r#""cell":"4660""#),
            (r#""chan_desc":"0ab2f5""#, r#""chan_desc":"0ab2""#),
            (r#""chan_desc":"0ab2f5""#, r#""chan_desc":"0ab2fg""#),
            (r#""rc":"-95""#, r#""rc":"2""#),
            (r#""rc":"6""#, r#""rc":"7""#),
            (r#""out":"02091234012a""#, r#""out":"03091234012a""#),
            (r#""in":"01""#, r#""in":"02""#),
            (r#""err_rc":"-22""#, r#""err_rc":"-5""#),
            (r#""err_cause":"3""#, r#""err_cause":"-""#),
            (r#""log":"Error"#, r#""log":"error"#),
        ]
        .map(|(from, to)| replace(from, to)),
    );
    for (index, corrupt) in corrupt.iter().enumerate() {
        assert!(parse(corrupt).is_err(), "corruption {index} was accepted");
    }
}

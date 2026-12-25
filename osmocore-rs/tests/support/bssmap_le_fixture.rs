//! Shared reader for the BSSMAP-LE (3GPP TS 49.031) fixture. Checks the shape of the C
//! observations; the expected results come only from the recording.

pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
const SCHEMA: &str = "bssmap-le-v1";
const FINGERPRINT: u64 = 0xe461e69c4e44ad38;

/// The sections in file order: the kind of record, the count, and the keys after the kind.
pub const SECTIONS: [(&str, usize, &[&str]); 4] = [
    ("name", 256, &["type", "text"]),
    ("msgt", 518, &["in", "rc"]),
    ("encode", 4498, &["discr", "type", "pdu", "text", "out"]),
    ("decode", 10626, &["in", "rc", "type", "pdu", "log"]),
];

/// The fields of a message: the parts of each value, in the order of the harness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fields {
    pub message_type: u8,
    values: Vec<(String, Vec<String>)>,
}

impl Fields {
    /// The parts of the field, or `None` if the message doesn't have it.
    pub fn get(&self, key: &str) -> Option<&[String]> {
        let found = self.values.iter().find(|(name, _)| name == key);
        found.map(|(_, parts)| parts.as_slice())
    }
}

/// One observation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// The name of a message type.
    Name { message_type: u8, text: String },
    /// Octets and the message type found in them.
    MessageType { octets: Vec<u8>, rc: i32 },
    /// A message, its description, and its octets, or `None` if it wasn't encoded.
    Encode {
        discriminator: u8,
        fields: Fields,
        text: String,
        out: Option<Vec<u8>>,
    },
    /// Octets, the result, what C wrote, also after an error, and the text of the error.
    Decode {
        octets: Vec<u8>,
        rc: i32,
        fields: Fields,
        log: Option<String>,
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

/// The parts of a field, which have a number each unless they are octets.
fn parts(key: &str, value: &str) -> Result<Vec<String>, String> {
    let bad = || format!("bad field {key}={value}");
    let parts: Vec<_> = value.split('.').map(str::to_owned).collect();
    let (count, octets) = match key {
        "cause" | "client" | "priority" => (1, None),
        "qos" | "estimate" => (1, Some(0)),
        "location" | "imsi" | "imei" => (2, None),
        "lcs" => (3, None),
        "apdu" => (5, Some(3)),
        "cell" => (7, None),
        _ => return Err(bad()),
    };
    for (index, part) in parts.iter().enumerate() {
        let digits = matches!(key, "imsi" | "imei") && index == 1;
        if octets == Some(index) {
            hex(part)?;
        } else if !digits && !(key == "lcs" && index == 2 && part == "-") {
            number::<i64>(part)?;
        }
    }
    (parts.len() == count).then_some(parts).ok_or_else(bad)
}

fn fields(message_type: &str, text: &str) -> Result<Fields, String> {
    let message_type = number(message_type)?;
    let (mandatory, optional): (&[&str], &[&str]) = match message_type {
        0x2a => (&["apdu"], &[]),
        0x2b => (
            &["location", "cell"],
            &["client", "priority", "qos", "apdu", "imsi", "imei"],
        ),
        0x2d => (&[], &["estimate", "lcs"]),
        0x2e => (&[], &["lcs"]),
        0x30 => (&["cause"], &[]),
        _ => (&[], &[]),
    };
    let mut keys = mandatory.iter().chain(optional);
    let mut values = Vec::new();
    for field in text.split(' ').filter(|field| !field.is_empty()) {
        let bad = || format!("unexpected field {field} of message {message_type}");
        let (key, value) = field.split_once('=').ok_or_else(bad)?;
        keys.find(|name| **name == key).ok_or_else(bad)?;
        values.push((key.to_owned(), parts(key, value)?));
    }
    let fields = Fields {
        message_type,
        values,
    };
    if mandatory.iter().any(|key| fields.get(key).is_none()) {
        return Err(format!("message {message_type} lacks a field: {text}"));
    }
    Ok(fields)
}

fn record(kind: &str, keys: &[&str], line: &str) -> Result<Record, String> {
    let values = values(line, kind, keys)?;
    let inconsistent = || format!("inconsistent record {line}");
    let checked = |ok: bool, record| if ok { Ok(record) } else { Err(inconsistent()) };
    match kind {
        "name" => {
            let text = values[1].to_owned();
            let message_type = number(values[0])?;
            checked(!text.is_empty(), Record::Name { message_type, text })
        }
        "msgt" => {
            let (octets, rc) = (hex(values[0])?, number(values[1])?);
            let code = octets.get(2).copied().map(i32::from);
            checked(
                rc == -1 || Some(rc) == code,
                Record::MessageType { octets, rc },
            )
        }
        "encode" => {
            let discriminator = number(values[0])?;
            let fields = fields(values[1], values[2])?;
            let text = values[3].to_owned();
            let out = (values[4] != "-").then(|| hex(values[4])).transpose()?;
            let header = out.as_ref().is_none_or(|out| {
                let start = [discriminator, out.len() as u8 - 2, fields.message_type];
                out.starts_with(&start)
            });
            checked(
                header && text.starts_with("BSS"),
                Record::Encode {
                    discriminator,
                    fields,
                    text,
                    out,
                },
            )
        }
        "decode" => {
            let (octets, rc) = (hex(values[0])?, number(values[1])?);
            let fields = fields(values[2], values[3])?;
            let log = (values[4] != "-").then(|| values[4].to_owned());
            let logged = match &log {
                None => rc == 0,
                Some(log) => rc == -22 && log.starts_with("Error decoding BSSAP-LE: "),
            };
            let code = octets.get(2).copied().unwrap_or(0);
            let read = fields.message_type == 0 || fields.message_type == code;
            checked(
                logged && read,
                Record::Decode {
                    octets,
                    rc,
                    fields,
                    log,
                },
            )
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
            (SCHEMA, "bssmap-le-v2"),
            (COMMIT, "0000000000000000000000000000000000000000"),
            (r#""kind":"encode""#, r#""kind":"decode""#),
            (r#""type":"1""#, r#""type":"01""#),
            (r#""type":"1""#, r#""type":"256""#),
            (r#""text":"RESET""#, r#""text":"""#),
            (r#""in":"000130","rc":"48""#, r#""in":"000130","rc":"49""#),
            ("location=0.0 ", ""),
            ("location=0.0 ", "location=0 "),
            ("client=48", "client=x"),
            ("client=48", "customer=48"),
            ("qos=03928580", "qos=0392858"),
            ("priority=1 qos=03928580", "qos=03928580 priority=1"),
            ("apdu=13.0.23.000000.0", "apdu=13.0.23.000000"),
            (r#""text":"BSSMAP-LE"#, r#""text":"bssmap-le"#),
            (r#""out":"000b2b"#, r#""out":"000c2b"#),
            (r#""out":"000b2b"#, r#""out":"000b2c"#),
            (r#""rc":"-22""#, r#""rc":"0""#),
            (r#""rc":"-22""#, r#""rc":"-5""#),
            (r#""log":"-""#, r#""log":"Error""#),
        ]
        .map(|(from, to)| replace(from, to)),
    );
    for (index, corrupt) in corrupt.iter().enumerate() {
        assert!(parse(corrupt).is_err(), "corruption {index} was accepted");
    }
}

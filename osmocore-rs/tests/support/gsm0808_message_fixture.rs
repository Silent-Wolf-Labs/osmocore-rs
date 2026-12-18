//! Shared fixture reader for the builders of the BSSMAP messages about a connection and of
//! DTAP. Checks the shape of the C observations; the expected results come only from the
//! recording.

pub const FINGERPRINT: u64 = 0x9ec601a772b05195;
pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
/// Record counts and the arguments each record has, in file order. Each kind has one
/// contiguous section.
pub const SECTIONS: &[(&str, usize, &[&str])] = &[
    ("complete_layer3", 84, &["message", "cell", "codecs"]),
    ("reset", 1, &[]),
    ("reset_ack", 1, &[]),
    ("clear_complete", 1, &[]),
    ("classmark_request", 1, &[]),
    ("clear_request", 256, &["cause"]),
    ("clear_command_old", 256, &["cause"]),
    ("clear_command", 512, &["cause", "csfb"]),
    ("cipher_reject", 256, &["cause"]),
    ("cipher_reject_ext", 128, &["class", "extension"]),
    ("sapi_reject", 256, &["link_id", "cause"]),
    ("cipher_command", 22, &["encryption", "mode", "kc128"]),
    ("cipher_complete", 294, &["message", "algorithm"]),
    ("classmark_update", 55, &["classmark2", "classmark3"]),
    ("lcls_control", 81, &["config", "control"]),
    ("lcls_control_ack", 9, &["status"]),
    ("lcls_notification", 18, &["status", "break"]),
    (
        "assignment_request",
        201,
        &[
            "channel_type",
            "cic",
            "address",
            "codecs",
            "call_id",
            "kc128",
            "lcls",
        ],
    ),
    (
        "assignment_complete",
        68,
        &[
            "rr_cause",
            "channel",
            "algorithm",
            "speech",
            "address",
            "codec",
            "codecs",
            "status",
        ],
    ),
    ("assignment_failure", 526, &["cause", "rr_cause", "codecs"]),
    ("paging", 303, &["imsi", "tmsi", "cells", "needed"]),
    ("paging_old", 9, &["lacs"]),
    ("common_id", 18, &["imsi", "selected", "last_eutran"]),
    ("dtap", 274, &["message", "link_id"]),
    ("dtap_prepend", 274, &["message", "link_id"]),
];

/// A message C built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// Where the L3 header starts, from the start of the message.
    pub l3: Option<usize>,
    /// Where the L4 header starts.
    pub l4: Option<usize>,
    pub octets: Vec<u8>,
}

/// One call of a builder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub kind: &'static str,
    arguments: Vec<(&'static str, String)>,
    /// What C returned, or `None` for a null pointer.
    pub message: Option<Message>,
}

impl Record {
    /// An argument as recorded, or `None` for a null pointer.
    pub fn get(&self, key: &str) -> Option<&str> {
        let (_, value) = self
            .arguments
            .iter()
            .find(|(name, _)| *name == key)
            .unwrap_or_else(|| panic!("{} has no {key}", self.kind));
        (value != "-").then_some(value)
    }

    /// An argument in decimal.
    pub fn number<T: std::str::FromStr>(&self, key: &str) -> Option<T> {
        let value = self.get(key)?;
        let number = value.parse().ok();
        Some(number.unwrap_or_else(|| panic!("{key} is {value}")))
    }

    /// An argument in hex.
    pub fn hex(&self, key: &str) -> Option<Vec<u8>> {
        Some(hex_digits(self.get(key)?).expect("checked when read"))
    }
}

fn fingerprint(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

fn fields(line: &str) -> Result<Vec<(&str, &str)>, String> {
    let body = line
        .strip_prefix("{\"")
        .and_then(|line| line.strip_suffix("\"}"))
        .ok_or_else(|| format!("not an object of strings: {line}"))?;
    body.split("\",\"")
        .map(|field| {
            field
                .split_once("\":\"")
                .filter(|(key, value)| !key.contains('"') && !value.contains('"'))
                .ok_or_else(|| format!("bad field {field}"))
        })
        .collect()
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

/// Whether an argument has the form its name calls for.
fn well_formed(key: &str, value: &str) -> bool {
    let number = |text: &str| {
        text.parse::<u32>()
            .is_ok_and(|number| number.to_string() == text)
    };
    match key {
        "imsi" => {
            value.len() <= 32
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_graphic() || byte == b' ')
        }
        "cell" => value.split('.').count() == 5 && value.split('.').all(number),
        "selected" | "last_eutran" => {
            value == "-" || value.split('.').count() == 3 && value.split('.').all(number)
        }
        "cause" | "csfb" | "class" | "extension" | "link_id" | "algorithm" | "config"
        | "control" | "status" | "break" | "channel" | "speech" => number(value),
        "cic" | "call_id" | "tmsi" => value == "-" || number(value),
        "codec" | "codecs" | "lcls" if value == "!" => true,
        _ => value == "-" || hex_digits(value).is_ok(),
    }
}

fn offset(value: &str) -> Result<Option<usize>, String> {
    match value {
        "-" => Ok(None),
        text => match text.parse::<usize>() {
            Ok(number) if number.to_string() == text => Ok(Some(number)),
            _ => Err(format!("bad offset {text}")),
        },
    }
}

/// Whether the header and the layers are what C's builders give. The length octet wraps.
fn consistent(record: &Record) -> bool {
    let Some(Message { l3, l4, octets }) = &record.message else {
        return matches!(
            record.kind,
            "complete_layer3"
                | "lcls_control"
                | "assignment_request"
                | "assignment_complete"
                | "assignment_failure"
                | "common_id"
        );
    };
    let dtap = record.kind.starts_with("dtap");
    let header = if dtap { 3 } else { 2 };
    let expected_l3 = match record.kind {
        "clear_command_old" => Some(2),
        "dtap_prepend" => None,
        _ => Some(0),
    };
    octets.len() >= header
        && octets[0] == u8::from(dtap)
        && octets[header - 1] == (octets.len() - header) as u8
        && *l3 == expected_l3
        && l4.is_none_or(|l4| record.kind == "cipher_complete" && l4 <= octets.len())
        && (!dtap || record.number("link_id") == Some(octets[1]))
        && (record.kind != "dtap_prepend" || record.hex("message").as_deref() == Some(&octets[3..]))
}

fn record(kind: &'static str, keys: &[&'static str], line: &str) -> Result<Record, String> {
    let fields = fields(line)?;
    let names = fields.iter().map(|(key, _)| *key);
    let expected = ["kind"].iter().chain(keys).chain(&["l3", "l4", "out"]);
    if !names.eq(expected.copied()) || fields[0].1 != kind {
        return Err(format!("expected a {kind} record with {keys:?}: {line}"));
    }
    let arguments = &fields[1..=keys.len()];
    if let Some((key, value)) = arguments
        .iter()
        .find(|(key, value)| !well_formed(key, value))
    {
        return Err(format!("bad {key} {value}"));
    }
    let [(_, l3), (_, l4), (_, out)] = fields[1 + keys.len()..] else {
        unreachable!("the names match");
    };
    let message = match (l3, l4, out) {
        ("-", "-", "-") => None,
        _ => Some(Message {
            l3: offset(l3)?,
            l4: offset(l4)?,
            octets: hex_digits(out)?,
        }),
    };
    let record = Record {
        kind,
        arguments: keys
            .iter()
            .zip(arguments)
            .map(|(key, (_, value))| (*key, (*value).to_owned()))
            .collect(),
        message,
    };
    if consistent(&record) {
        Ok(record)
    } else {
        Err(format!("inconsistent record {record:?}"))
    }
}

pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut lines = text.lines();
    let metadata = format!(r#"{{"schema":"gsm0808_message-v1","libosmocore_commit":"{COMMIT}"}}"#);
    if lines.next() != Some(metadata.as_str()) {
        return Err("metadata must name the schema and pinned revision".to_owned());
    }
    let mut records = Vec::new();
    for (kind, count, keys) in SECTIONS {
        for _ in 0..*count {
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
        replace("gsm0808_message-v1", "gsm0808_message-v2"),
        replace(COMMIT, "0000000000000000000000000000000000000000"),
        replace(r#""kind":"reset""#, r#""kind":"reset_ack""#),
        replace(r#""kind":"paging","imsi""#, r#""kind":"paging","tmsi""#),
        replace(r#""cause":"1""#, r#""cause":"01""#),
        replace(r#""cause":"1""#, r#""cause":1"#),
        replace(
            r#""cell":"310.410.1.4660.65244""#,
            r#""cell":"310.410.1.4660""#,
        ),
        replace(r#""selected":"310.410.1""#, r#""selected":"310.410.x""#),
        replace(r#""codecs":"!""#, r#""codecs":"?""#),
        replace(r#""mode":"00""#, r#""mode":"0""#),
        replace(r#""l3":"2""#, r#""l3":"0""#),
        replace(r#""l3":"0","l4":"8""#, r#""l3":"0","l4":"11""#),
        replace(r#""out":"000430040120""#, r#""out":"000530040120""#),
        replace(r#""out":"000430040120""#, r#""out":"010430040120""#),
        replace(
            r#""l3":"0","l4":"-","out":"000430040120""#,
            r#""l3":"-","l4":"-","out":"-""#,
        ),
        truncated,
        extended,
    ] {
        assert!(parse(&corrupt).is_err(), "corruption was accepted");
    }
}

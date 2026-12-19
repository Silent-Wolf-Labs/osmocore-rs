//! Shared reader for the fixtures of the builders of BSSMAP messages and of DTAP: those about
//! a connection, those for handovers, and those of group calls and location services with their
//! elements. Checks the shape of the C observations; the expected results come only from the
//! recording.

pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";

/// A kind of record: its name, its count, and the arguments each record has.
pub type Section = (&'static str, usize, &'static [&'static str]);

/// What a fixture has to look like.
pub struct Fixture {
    schema: &'static str,
    fingerprint: u64,
    /// The sections in file order. Each kind has one, and it's contiguous.
    pub sections: &'static [Section],
    /// Edits that each break one rule.
    corruptions: &'static [(&'static str, &'static str)],
}

pub const MESSAGES: Fixture = Fixture {
    schema: "gsm0808_message-v1",
    fingerprint: 0x9ec601a772b05195,
    sections: &[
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
    ],
    corruptions: &[
        (r#""kind":"reset""#, r#""kind":"reset_ack""#),
        (r#""kind":"paging","imsi""#, r#""kind":"paging","tmsi""#),
        (r#""cause":"1""#, r#""cause":"01""#),
        (r#""cause":"1""#, r#""cause":1"#),
        (
            r#""cell":"310.410.1.4660.65244""#,
            r#""cell":"310.410.1.4660""#,
        ),
        (r#""selected":"310.410.1""#, r#""selected":"310.410.x""#),
        (r#""codecs":"!""#, r#""codecs":"?""#),
        (r#""mode":"00""#, r#""mode":"0""#),
        (r#""l3":"2""#, r#""l3":"0""#),
        (r#""l3":"0","l4":"8""#, r#""l3":"0","l4":"11""#),
        (r#""out":"000430040120""#, r#""out":"000530040120""#),
        (r#""out":"000430040120""#, r#""out":"010430040120""#),
        (
            r#""l3":"0","l4":"-","out":"000430040120""#,
            r#""l3":"-","l4":"-","out":"-""#,
        ),
    ],
};

pub const HANDOVER: Fixture = Fixture {
    schema: "gsm0808_handover-v1",
    fingerprint: 0xb954efb1850038e9,
    sections: &[
        (
            "handover_required",
            337,
            &[
                "cause",
                "cells",
                "current_channel",
                "speech_version",
                "info",
                "extra",
                "channel2",
                "eutran",
            ],
        ),
        ("handover_required_reject", 259, &["cause"]),
        (
            "handover_request",
            158,
            &[
                "channel_type",
                "encryption",
                "classmark1",
                "classmark2",
                "classmark3",
                "serving",
                "target",
                "cause",
                "current_channel",
                "speech_version",
                "chosen_algorithm",
                "info",
                "extra",
                "channel2",
                "eutran",
                "raw",
                "imsi",
                "address",
                "codecs",
                "call_id",
                "kc128",
                "gcr",
            ],
        ),
        (
            "handover_request_ack",
            84,
            &[
                "message",
                "chosen_channel",
                "chosen_algorithm",
                "speech_version",
                "address",
                "codecs",
                "codec",
            ],
        ),
        (
            "handover_request_ack_old",
            26,
            &[
                "message",
                "chosen_channel",
                "chosen_algorithm",
                "speech_version",
            ],
        ),
        ("handover_command", 51, &["message", "cell_id", "raw"]),
        ("handover_detect", 1, &[]),
        ("handover_succeeded", 1, &[]),
        (
            "handover_complete",
            100,
            &[
                "rr_cause",
                "codec",
                "codecs",
                "chosen_algorithm",
                "chosen_channel",
                "lcls_status",
            ],
        ),
        ("handover_failure", 281, &["cause", "rr_cause", "codecs"]),
        (
            "handover_performed",
            301,
            &[
                "cause",
                "cell_id",
                "chosen_channel",
                "chosen_algorithm",
                "speech_version",
                "codec",
                "lcls_status",
            ],
        ),
    ],
    corruptions: &[
        (
            r#""kind":"handover_detect""#,
            r#""kind":"handover_succeeded""#,
        ),
        (r#""cause":"1""#, r#""cause":"01""#),
        (r#""info":"1""#, r#""info":"x""#),
        (r#""extra":"010""#, r#""extra":"01""#),
        (r#""extra":"010""#, r#""extra":"012""#),
        (r#""eutran":"310.410.1""#, r#""eutran":"310.410""#),
        (r#""current_channel":"18""#, r#""current_channel":"1""#),
        (r#""codec":"!""#, r#""codec":"?""#),
        (r#""l3":"0""#, r#""l3":"2""#),
        (r#""l4":"-""#, r#""l4":"2""#),
        (r#""out":"00011b""#, r#""out":"00021b""#),
        (r#""out":"00011b""#, r#""out":"01011b""#),
        (
            r#""l3":"0","l4":"-","out":"00011b""#,
            r#""l3":"-","l4":"-","out":"-""#,
        ),
    ],
};

pub const GROUP_CALL: Fixture = Fixture {
    schema: "gsm0808_group_call-v1",
    fingerprint: 0xe09dea19f88328a2,
    sections: &[
        ("callref_encode", 512, &["fields", "rc"]),
        ("callref_decode", 530, &["in", "rc", "fields"]),
        ("priority_encode", 256, &["fields", "rc"]),
        ("priority_decode", 261, &["in", "rc", "fields"]),
        ("flags_encode", 256, &["fields", "rc"]),
        ("flags_decode", 261, &["in", "rc", "fields"]),
        ("data_identity_encode", 256, &["fields", "rc"]),
        ("data_identity_decode", 261, &["in", "rc", "fields"]),
        ("talker_encode", 137, &["talker", "bits", "rc"]),
        ("talker_decode", 298, &["in", "rc", "talker", "bits"]),
        ("requirement_encode", 256, &["fields", "rc"]),
        ("requirement_decode", 259, &["in", "rc", "fields"]),
        ("msisdn_encode", 15, &["msisdn", "rc"]),
        ("msisdn_decode", 275, &["before", "in", "rc", "msisdn"]),
        ("setup", 5, &["callref", "priority", "flags"]),
        ("setup_ack", 33, &["flags"]),
        ("setup_refuse", 259, &["cause"]),
        (
            "assign_req",
            119,
            &[
                "channel_type",
                "requirement",
                "cell_id",
                "callref",
                "priority",
                "circuit",
                "dtx",
                "encryption",
                "vstk_rand",
                "vstk",
                "segment",
                "address",
                "call_id",
                "codecs",
            ],
        ),
        (
            "assign_res",
            74,
            &[
                "channel_type",
                "cell_id",
                "chosen_channel",
                "circuit",
                "pool",
                "address",
                "codec",
                "call_id",
            ],
        ),
        (
            "assign_fail",
            301,
            &["cause", "pool", "pools_present", "pools", "codecs"],
        ),
        (
            "uplink_request",
            77,
            &["talker_priority", "cell_id", "message", "mi"],
        ),
        (
            "uplink_request_ack",
            28,
            &["talker_priority", "emergency", "talker", "bits"],
        ),
        (
            "uplink_request_cnf",
            41,
            &["cell_id", "talker", "bits", "message"],
        ),
        (
            "uplink_app_data",
            31,
            &["cell_id", "message", "transmitted"],
        ),
        ("uplink_release_ind", 265, &["cause", "talker_priority"]),
        (
            "uplink_reject_cmd",
            267,
            &["cause", "current", "rejected", "talker", "bits"],
        ),
        ("uplink_release_cmd", 259, &["cause"]),
        (
            "uplink_seized_cmd",
            267,
            &["cause", "talker_priority", "emergency", "talker", "bits"],
        ),
        ("additional_info", 14, &["talker", "bits"]),
        ("area_cell_info", 80, &["segment", "requirement"]),
        (
            "assign_stat",
            56,
            &[
                "established",
                "to_be_established",
                "released",
                "not_established",
                "cell_status",
            ],
        ),
        ("sms", 13, &["message"]),
        (
            "notification_data",
            24,
            &["data", "data_identity", "msisdn"],
        ),
    ],
    corruptions: &[
        (r#""kind":"sms""#, r#""kind":"smt""#),
        (r#""fields":"18.52.86.0"#, r#""fields":"18.52.86.x"#),
        (r#""rc":"-22""#, r#""rc":"-022""#),
        (r#""rc":"7""#, r#""rc":"8""#),
        (
            r#""in":"03","rc":"-22","fields":"-""#,
            r#""in":"03","rc":"-22","fields":"0""#,
        ),
        (
            r#""in":"03","rc":"1","fields":"1.1.0.0.0""#,
            r#""in":"03","rc":"1","fields":"-""#,
        ),
        (r#""requirement":"1""#, r#""requirement":"01""#),
        (r#""talker":"03""#, r#""talker":"3""#),
        (r#""bits":"60""#, r#""bits":"x""#),
        (r#""mi":"4.305463004""#, r#""mi":"4""#),
        (r#""out":"000105""#, r#""out":"000205""#),
        (r#""out":"000105""#, r#""out":"010105""#),
        (
            r#""l3":"0","l4":"-","out":"000105""#,
            r#""l3":"-","l4":"-","out":"-""#,
        ),
    ],
};

pub const LOCATION: Fixture = Fixture {
    schema: "gsm0808_location-v1",
    fingerprint: 0x798396762338f467,
    sections: &[
        ("lat_enc", 250, &["deg", "code"]),
        ("lat_dec", 326, &["code", "deg"]),
        ("lon_enc", 258, &["deg", "code"]),
        ("lon_dec", 326, &["code", "deg"]),
        ("unc_enc", 385, &["mm", "code"]),
        ("unc_dec", 256, &["code", "mm"]),
        ("gad_read", 379, &["in", "rc", "error_type", "log"]),
        ("gad_write", 256, &["raw", "rc"]),
        ("gad_enc", 29, &["type", "lat", "lon", "unc", "rc", "raw"]),
        (
            "gad_dec",
            513,
            &[
                "raw",
                "rc",
                "type",
                "lat",
                "lon",
                "unc",
                "error_type",
                "log",
            ],
        ),
        ("gad_name", 17, &["type", "text"]),
        ("gad_text", 41, &["type", "lat", "lon", "unc", "text"]),
        ("location_type_encode", 40, &["info", "method", "rc"]),
        ("location_type_dec", 1537, &["in", "rc", "info", "method"]),
        ("lcs_cause_encode", 512, &["cause", "diagnostic", "rc"]),
        (
            "lcs_cause_dec",
            1025,
            &["in", "rc", "present", "cause", "diagnostic"],
        ),
        ("location_request", 216, &["info", "method", "mi"]),
        (
            "location_response",
            1281,
            &["estimate", "present", "cause", "diagnostic"],
        ),
        ("location_abort", 512, &["cause", "diagnostic"]),
    ],
    corruptions: &[
        (r#""kind":"lon_dec""#, r#""kind":"lat_dec""#),
        (r#""deg":"-24""#, r#""deg":"-024""#),
        (r#""code":"8388610""#, r#""code":"-1""#),
        (r#""mm":"1000""#, r#""mm":"1e3""#),
        (
            r#""rc":"-22","error_type":"-1","log":"Error"#,
            r#""rc":"0","error_type":"-1","log":"Error"#,
        ),
        (
            r#""rc":"0","error_type":"-","log":"-""#,
            r#""rc":"-22","error_type":"-","log":"-""#,
        ),
        (r#""rc":"7","l3""#, r#""rc":"8","l3""#),
        (r#""rc":"-95","raw":"-""#, r#""rc":"-95","raw":"10""#),
        (r#""text":"Polygon""#, r#""text":"""#),
        (r#""diagnostic":"07""#, r#""diagnostic":"7""#),
        (r#""out":"00012d""#, r#""out":"00022d""#),
        (
            r#""l3":"0","l4":"-","out":"00042e470100""#,
            r#""l3":"-","l4":"-","out":"-""#,
        ),
    ],
};

/// A message C built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// Where the L3 header starts, from the start of the message.
    pub l3: Option<usize>,
    /// Where the L4 header starts.
    pub l4: Option<usize>,
    pub octets: Vec<u8>,
}

/// One call of a builder, or of an encoder or decoder of an element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub kind: &'static str,
    arguments: Vec<(&'static str, String)>,
    /// What C returned, or `None` for a null pointer. For an encoder, the element it appended,
    /// and `None` for a decoder and for functions without a message.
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
    let signed = |text: &str| {
        text.parse::<i32>()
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
        "extra" => {
            value == "-" || value.len() == 3 && value.bytes().all(|b| matches!(b, b'0' | b'1'))
        }
        "selected" | "last_eutran" | "eutran" => {
            value == "-" || value.split('.').count() == 3 && value.split('.').all(number)
        }
        "cause" | "csfb" | "class" | "extension" | "link_id" | "algorithm" | "config"
        | "control" | "status" | "break" | "channel" | "speech" | "info" => number(value),
        "emergency" | "transmitted" | "pools_present" | "present" | "method" | "code" | "mm"
        | "type" | "unc" => number(value),
        "deg" | "lat" | "lon" => signed(value),
        "error_type" => value == "-" || signed(value),
        "log" | "text" => !value.is_empty() && value.bytes().all(|b| matches!(b, b' '..=b'~')),
        "cic" | "call_id" | "tmsi" | "requirement" | "bits" => value == "-" || number(value),
        "fields" => value == "-" || value.split('.').all(number),
        "rc" => signed(value),
        "msisdn" => value.len() <= 21 && value.bytes().all(|b| b.is_ascii_graphic() || b == b' '),
        "mi" => {
            value == "-"
                || value.split_once('.').is_some_and(|(mi_type, digits)| {
                    number(mi_type) && digits.bytes().all(|byte| byte.is_ascii_alphanumeric())
                })
        }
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
    let rc = || record.number::<i32>("rc").expect("every result is there");
    if record.kind.ends_with("_encode") {
        return record.message.as_ref().is_some_and(|message| {
            (message.l3, message.l4) == (None, None) && rc() == message.octets.len() as i32
        });
    }
    if record.kind.ends_with("_decode") {
        let mut read = record
            .arguments
            .iter()
            .skip_while(|(key, _)| *key != "rc")
            .skip(1);
        return record.message.is_none() && read.all(|(_, value)| (value == "-") == (rc() < 0));
    }
    let failed = |key| record.get(key).is_none() == (rc() < 0);
    match record.kind {
        "lat_enc" | "lat_dec" | "lon_enc" | "lon_dec" | "unc_enc" | "unc_dec" | "gad_name"
        | "gad_text" | "location_type_dec" | "lcs_cause_dec" => return record.message.is_none(),
        "gad_read" | "gad_dec" => {
            return record.message.is_none() && !failed("error_type") && !failed("log");
        }
        "gad_enc" => return record.message.is_none() && failed("raw"),
        "gad_write" => {
            return record.message.as_ref().is_some_and(|message| {
                (message.l3, message.l4) == (None, None)
                    && rc().max(0) == message.octets.len() as i32
            });
        }
        _ => {}
    }
    let Some(Message { l3, l4, octets }) = &record.message else {
        return matches!(
            record.kind,
            "complete_layer3"
                | "lcls_control"
                | "assignment_request"
                | "assignment_complete"
                | "assignment_failure"
                | "common_id"
                | "handover_request"
                | "handover_request_ack"
                | "handover_complete"
                | "handover_failure"
                | "handover_performed"
                | "assign_req"
                | "assign_res"
                | "assign_fail"
                | "uplink_request"
                | "location_request"
                | "location_response"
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

impl Fixture {
    pub fn parse(&self, text: &str) -> Result<Vec<Record>, String> {
        let mut lines = text.lines();
        let schema = self.schema;
        let metadata = format!(r#"{{"schema":"{schema}","libosmocore_commit":"{COMMIT}"}}"#);
        if lines.next() != Some(metadata.as_str()) {
            return Err("metadata must name the schema and pinned revision".to_owned());
        }
        let mut records = Vec::new();
        for (kind, count, keys) in self.sections {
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

    pub fn validate(&self, text: &str) -> Vec<Record> {
        assert_eq!(
            fingerprint(text),
            self.fingerprint,
            "direct C observations changed"
        );
        self.parse(text)
            .expect("committed fixture must be well formed")
    }

    /// `parse` must report every edit that breaks a rule.
    pub fn check_corruptions(&self, text: &str) {
        let replace = |from: &str, to: &str| {
            assert!(text.contains(from), "corruption target {from} is missing");
            text.replacen(from, to, 1)
        };
        let lines = text.lines().collect::<Vec<_>>();
        let mut corrupt = vec![
            replace(self.schema, "gsm0808_message-v2"),
            replace(COMMIT, "0000000000000000000000000000000000000000"),
            lines[..lines.len() - 1].join("\n"),
            format!("{text}{}\n", lines[lines.len() - 1]),
        ];
        corrupt.extend(self.corruptions.iter().map(|(from, to)| replace(from, to)));
        for (index, corrupt) in corrupt.iter().enumerate() {
            assert!(
                self.parse(corrupt).is_err(),
                "corruption {index} was accepted"
            );
        }
    }
}

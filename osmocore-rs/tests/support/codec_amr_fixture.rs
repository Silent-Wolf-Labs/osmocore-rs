//! Shared reader for the AMR codec fixture. Checks the shape of the C observations; the
//! expected results come only from the recording.

pub const FINGERPRINT: u64 = 0x0004a5497583a010;
pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
/// Bytes or 16-bit words after each destination, which the harness fills with `FILL`
/// or `FILL16`.
pub const GUARD: usize = 4;
pub const FILL: u8 = 0xa5;
pub const FILL16: u16 = 0xa5a5;
/// Bits of the longest AMR frame, 12.2 kbit/s, and so of each bit buffer.
pub const MAX_BITS: usize = 244;
/// Parameters of 12.2 kbit/s, the most of any mode.
pub const MAX_PARAMS: usize = 57;
/// Bytes of each RTP payload buffer: the two header bytes, the longest frame and the
/// guard.
pub const PAYLOAD_LEN: usize = 2 + 31 + GUARD;
/// The decoder's outputs start as these, so the ones C leaves alone show.
pub const CMR_INIT: u8 = 0xee;
pub const CMI_INIT: i8 = -100;
pub const FT_INIT: i32 = -2;
pub const BFI_INIT: i32 = -3;
pub const STI_INIT: i8 = -101;

/// Record groups in file order, with their sizes.
pub const SECTIONS: &[(&str, usize)] = &[
    ("table", 19),
    ("type", 19),
    ("s_to_d", 79),
    ("d_to_s", 71),
    ("param_to_sbits", 30),
    ("sbits_to_param", 30),
    ("rtp_enc", 58),
    ("rtp_dec", 136),
    ("round_trip", 12),
];

/// The tables, in file order, with their lengths.
pub const TABLES: [(&str, usize); 19] = [
    ("gsm690_4_75_bitorder", 95),
    ("gsm690_5_15_bitorder", 103),
    ("gsm690_5_9_bitorder", 118),
    ("gsm690_6_7_bitorder", 134),
    ("gsm690_7_4_bitorder", 148),
    ("gsm690_7_95_bitorder", 159),
    ("gsm690_10_2_bitorder", 204),
    ("gsm690_12_2_bitorder", 244),
    ("gsm690_bitlength", 16),
    ("osmo_amr_sbits_per_mode", 16),
    ("osmo_amr_params_per_mode", 16),
    ("osmo_amr_dhf_4_75", 17),
    ("osmo_amr_dhf_5_15", 19),
    ("osmo_amr_dhf_5_90", 19),
    ("osmo_amr_dhf_6_70", 19),
    ("osmo_amr_dhf_7_40", 19),
    ("osmo_amr_dhf_7_95", 23),
    ("osmo_amr_dhf_10_2", 39),
    ("osmo_amr_dhf_12_2", 57),
];

/// The frame type values whose names and speech flags are recorded, in file order.
pub const TYPE_VALUES: [i32; 19] = [
    -1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 255,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    Table {
        name: String,
        values: Vec<u16>,
    },
    /// `osmo_amr_type_name()` and `osmo_amr_is_speech()`.
    Type {
        value: i32,
        name: String,
        is_speech: bool,
    },
    /// `osmo_amr_s_to_d()`, or without `to_d` `osmo_amr_d_to_s()`.
    Reorder {
        to_d: bool,
        case: String,
        mode: i32,
        n_bits: u32,
        /// All `MAX_BITS` input bits, whatever `n_bits` is.
        input: Vec<u8>,
        rc: i32,
        /// Includes the guard bytes.
        output: Vec<u8>,
    },
    /// `osmo_amr_param_to_sbits()`.
    ParamToSbits {
        case: String,
        mode: i32,
        /// All `MAX_PARAMS` parameters, whatever the mode uses.
        param: Vec<u16>,
        rc: i32,
        /// Includes the guard bytes.
        s_bits: Vec<u8>,
    },
    /// `osmo_amr_sbits_to_param()`.
    SbitsToParam {
        case: String,
        mode: i32,
        /// All `MAX_BITS` input bits.
        s_bits: Vec<u8>,
        rc: i32,
        /// Includes the guard words.
        param: Vec<u16>,
    },
    /// `osmo_amr_rtp_enc()` into a payload that starts as `FILL`.
    RtpEnc {
        case: String,
        cmr: i32,
        ft: i32,
        bfi: i32,
        rc: i32,
        payload: Vec<u8>,
    },
    /// `osmo_amr_rtp_dec()` with all outputs, or with `outputs` false with none.
    RtpDec {
        case: String,
        outputs: bool,
        payload_len: i32,
        /// `PAYLOAD_LEN` bytes, or `None` for a NULL payload.
        payload: Option<Vec<u8>>,
        rc: i32,
        cmr: u8,
        cmi: i8,
        ft: i32,
        bfi: i32,
        sti: i8,
    },
}

impl Record {
    fn section(&self) -> &'static str {
        match self {
            Record::Table { .. } => "table",
            Record::Type { .. } => "type",
            Record::Reorder { to_d: true, .. } => "s_to_d",
            Record::Reorder { to_d: false, .. } => "d_to_s",
            Record::ParamToSbits { .. } => "param_to_sbits",
            Record::SbitsToParam { .. } => "sbits_to_param",
            Record::RtpEnc { case, .. } | Record::RtpDec { case, .. }
                if case == "upstream_round_trip" =>
            {
                "round_trip"
            }
            Record::RtpEnc { .. } => "rtp_enc",
            Record::RtpDec { .. } => "rtp_dec",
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

/// Splits a flat JSON object into keys and raw values, keeping string quotes. Strings
/// may hold commas, but no quotes or escapes.
fn fields(line: &str) -> Result<Vec<(&str, &str)>, String> {
    let body = line
        .strip_prefix('{')
        .and_then(|line| line.strip_suffix('}'))
        .ok_or_else(|| format!("not an object: {line}"))?;
    let mut parts = Vec::new();
    let (mut start, mut quoted) = (0, false);
    for (index, byte) in body.bytes().enumerate() {
        match byte {
            b'"' => quoted = !quoted,
            b'\\' => return Err(format!("escapes aren't expected: {line}")),
            b',' if !quoted => {
                parts.push(&body[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    if quoted {
        return Err(format!("unterminated string: {line}"));
    }
    parts.push(&body[start..]);
    parts
        .into_iter()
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

fn words(value: &str) -> Result<Vec<u16>, String> {
    string(value)?.split(' ').map(parsed).collect()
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
                values: words(value(2))?,
            })
        }
        Some(r#""type""#) => {
            expect(&["kind", "value", "name", "is_speech"])?;
            Ok(Record::Type {
                value: parsed(value(1))?,
                name: text(2)?,
                is_speech: flag(value(3))?,
            })
        }
        Some(kind @ (r#""s_to_d""# | r#""d_to_s""#)) => {
            expect(&["kind", "case", "mode", "n_bits", "in", "rc", "out"])?;
            Ok(Record::Reorder {
                to_d: kind == r#""s_to_d""#,
                case: text(1)?,
                mode: parsed(value(2))?,
                n_bits: parsed(value(3))?,
                input: bytes(4)?,
                rc: parsed(value(5))?,
                output: bytes(6)?,
            })
        }
        Some(r#""param_to_sbits""#) => {
            expect(&["kind", "case", "mode", "param", "rc", "s_bits"])?;
            Ok(Record::ParamToSbits {
                case: text(1)?,
                mode: parsed(value(2))?,
                param: words(value(3))?,
                rc: parsed(value(4))?,
                s_bits: bytes(5)?,
            })
        }
        Some(r#""sbits_to_param""#) => {
            expect(&["kind", "case", "mode", "s_bits", "rc", "param"])?;
            Ok(Record::SbitsToParam {
                case: text(1)?,
                mode: parsed(value(2))?,
                s_bits: bytes(3)?,
                rc: parsed(value(4))?,
                param: words(value(5))?,
            })
        }
        Some(r#""rtp_enc""#) => {
            expect(&["kind", "case", "cmr", "ft", "bfi", "rc", "payload"])?;
            Ok(Record::RtpEnc {
                case: text(1)?,
                cmr: parsed(value(2))?,
                ft: parsed(value(3))?,
                bfi: parsed(value(4))?,
                rc: parsed(value(5))?,
                payload: bytes(6)?,
            })
        }
        Some(r#""rtp_dec""#) => {
            expect(&[
                "kind",
                "case",
                "outputs",
                "payload_len",
                "payload",
                "rc",
                "cmr",
                "cmi",
                "ft",
                "bfi",
                "sti",
            ])?;
            let payload = bytes(4)?;
            Ok(Record::RtpDec {
                case: text(1)?,
                outputs: flag(value(2))?,
                payload_len: parsed(value(3))?,
                payload: (!payload.is_empty()).then_some(payload),
                rc: parsed(value(5))?,
                cmr: parsed(value(6))?,
                cmi: parsed(value(7))?,
                ft: parsed(value(8))?,
                bfi: parsed(value(9))?,
                sti: parsed(value(10))?,
            })
        }
        other => Err(format!("unknown kind {other:?}")),
    }
}

fn permutation(values: &[u16]) -> bool {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted.iter().enumerate().all(|(i, v)| usize::from(*v) == i)
}

fn check_tables(records: &[Record]) -> Result<(), String> {
    let mut by_name = Vec::new();
    for (record, (expected, len)) in records.iter().zip(TABLES) {
        let Record::Table { name, values } = record else {
            return Err(format!("expected the {expected} table"));
        };
        if name != expected || values.len() != len {
            return Err(format!("{name}: unexpected table"));
        }
        if name.ends_with("_bitorder") && !permutation(values) {
            return Err(format!("{name}: not a permutation"));
        }
        by_name.push(values.as_slice());
    }
    // The frame lengths are the bit orders' lengths, and each mode's homing frame has
    // as many parameters as the mode.
    let (bitlength, params) = (by_name[8], by_name[10]);
    for mode in 0..8 {
        if usize::from(bitlength[mode]) != TABLES[mode].1
            || usize::from(params[mode]) != TABLES[11 + mode].1
        {
            return Err(format!("mode {mode}: tables disagree"));
        }
    }
    Ok(())
}

/// Checks a bit destination: written positions hold bits, the rest `FILL`, the guard
/// untouched.
fn bit_output(what: &str, output: &[u8]) -> Result<usize, String> {
    if output.len() != MAX_BITS + GUARD {
        return Err(format!("{what}: destination must include the guard"));
    }
    if output[MAX_BITS..].iter().any(|byte| *byte != FILL) {
        return Err(format!("{what}: wrote past the longest frame"));
    }
    if output.iter().any(|byte| *byte > 1 && *byte != FILL) {
        return Err(format!("{what}: output must be unpacked bits"));
    }
    Ok(output.iter().filter(|byte| **byte != FILL).count())
}

fn bit_input(what: &str, input: &[u8]) -> Result<(), String> {
    if input.len() != MAX_BITS || input.iter().any(|bit| *bit > 1) {
        return Err(format!("{what}: input must be {MAX_BITS} unpacked bits"));
    }
    Ok(())
}

fn check(record: &Record) -> Result<(), String> {
    match record {
        Record::Table { .. } => Ok(()),
        Record::Type {
            value,
            name,
            is_speech,
        } => {
            if name.is_empty() || *is_speech != (0..=7).contains(value) {
                return Err(format!("type {value}: inconsistent"));
            }
            Ok(())
        }
        Record::Reorder {
            case,
            n_bits,
            input,
            rc,
            output,
            ..
        } => {
            bit_input(case, input)?;
            let written = bit_output(case, output)?;
            let expected = if *rc < 0 { 0 } else { *n_bits as usize };
            if (*rc >= 0 && *rc != *n_bits as i32) || written != expected {
                return Err(format!("{case}: result and writes disagree"));
            }
            Ok(())
        }
        Record::ParamToSbits {
            case,
            param,
            rc,
            s_bits,
            ..
        } => {
            if param.len() != MAX_PARAMS {
                return Err(format!("{case}: expected {MAX_PARAMS} parameters"));
            }
            let written = bit_output(case, s_bits)?;
            let prefix = s_bits[..written].iter().all(|bit| *bit <= 1);
            if !matches!(rc, 0 | -22) || (*rc == 0) != (written > 0) || !prefix {
                return Err(format!("{case}: result and writes disagree"));
            }
            Ok(())
        }
        Record::SbitsToParam {
            case,
            s_bits,
            rc,
            param,
            ..
        } => {
            bit_input(case, s_bits)?;
            if param.len() != MAX_PARAMS + GUARD
                || param[MAX_PARAMS..].iter().any(|word| *word != FILL16)
            {
                return Err(format!("{case}: parameters must include the guard"));
            }
            let written = param.iter().filter(|word| **word != FILL16).count();
            let prefix = param[written..].iter().all(|word| *word == FILL16);
            if !matches!(rc, 0 | -22) || (*rc == 0) != (written > 0) || !prefix {
                return Err(format!("{case}: result and writes disagree"));
            }
            Ok(())
        }
        Record::RtpEnc {
            case, rc, payload, ..
        } => {
            if payload.len() != PAYLOAD_LEN {
                return Err(format!("{case}: unexpected payload buffer"));
            }
            let header = if *rc < 0 { 0 } else { 2 };
            if payload[header..].iter().any(|byte| *byte != FILL)
                || !(*rc < 0 || (2..=33).contains(rc))
            {
                return Err(format!(
                    "{case}: unexpected result or writes past the header"
                ));
            }
            Ok(())
        }
        Record::RtpDec {
            case,
            outputs,
            payload_len,
            payload,
            rc,
            cmr,
            cmi,
            ft,
            bfi,
            sti,
        } => {
            if payload.as_ref().is_some_and(|p| p.len() != PAYLOAD_LEN) {
                return Err(format!("{case}: unexpected payload buffer"));
            }
            let untouched =
                (*cmr, *cmi, *ft, *bfi, *sti) == (CMR_INIT, CMI_INIT, FT_INIT, BFI_INIT, STI_INIT);
            let consistent = if *rc < 0 || !*outputs {
                untouched && (*rc < 0 || (2..=33).contains(rc))
            } else {
                let sid = *ft == 8;
                (2..=33).contains(rc)
                    && (0..=15).contains(ft)
                    && *cmr <= 15
                    && (0..=1).contains(bfi)
                    && (*cmi == -1) != sid
                    && (*sti == -1) != sid
            };
            if !consistent || (payload.is_none() && *rc >= 0) || (*payload_len < 2 && *rc >= 0) {
                return Err(format!("{case}: inconsistent decode result"));
            }
            Ok(())
        }
    }
}

/// Check everything but the fingerprint, so corrupted copies reach these checks.
pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut lines = text.lines();
    let metadata = format!(r#"{{"schema":"codec-amr-v1","libosmocore_commit":"{COMMIT}"}}"#);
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
    let types: Vec<i32> = records
        .iter()
        .filter_map(|r| match r {
            Record::Type { value, .. } => Some(*value),
            _ => None,
        })
        .collect();
    if types != TYPE_VALUES {
        return Err(format!("unexpected frame types {types:?}"));
    }
    records.iter().try_for_each(check)?;
    check_upstream(&records)?;
    Ok(records)
}

/// Checks the replays of upstream's `codec_test.c` against `codec_test.ok`.
fn check_upstream(records: &[Record]) -> Result<(), String> {
    // test_sid_dec: "[7] decode RTP ... OK: FT AMR SID, CMR AMR 5,90 kbit/s, CMI is 2,
    // SID type FIRST" and "... UPDATE"; the NULL payload prints nothing.
    for (name, update) in [("upstream_sid_first", false), ("upstream_sid_update", true)] {
        let found = records.iter().any(|r| {
            matches!(r, Record::RtpDec { case, rc: 7, cmr: 2, cmi: 2, ft: 8, bfi: 1, sti, .. }
                if case == name && (*sti != 0) == update)
        });
        if !found {
            return Err(format!("{name} differs from codec_test.ok"));
        }
    }
    if !records.iter().any(|r| {
        matches!(r, Record::RtpDec { case, payload: None, rc, .. }
            if case == "upstream_null" && *rc < 0)
    }) {
        return Err("upstream_null differs from codec_test.ok".to_owned());
    }
    // test_amr_rt: "[2/2] No Data/NA, CMR: OK, FT: OK, BFI: OK, CMI: -1, STI: -1" and the
    // same for 12.2 (33/33) and 7.4 kbit/s (21/21).
    let round_trips = &records[records.len() - 12..];
    for (pair, expected) in round_trips.chunks(2).zip([2, 2, 33, 33, 21, 21]) {
        let [
            Record::RtpEnc {
                cmr,
                ft,
                bfi,
                rc: encoded,
                ..
            },
            Record::RtpDec {
                rc: decoded,
                cmr: d_cmr,
                cmi: -1,
                ft: d_ft,
                bfi: d_bfi,
                sti: -1,
                ..
            },
        ] = pair
        else {
            return Err("round trips must alternate encode and decode".to_owned());
        };
        if (*encoded, *decoded) != (expected, expected)
            || (i32::from(*d_cmr), *d_ft, *d_bfi) != (*cmr, *ft, *bfi)
        {
            return Err("a round trip differs from codec_test.ok".to_owned());
        }
    }
    Ok(())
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
    for (index, corrupt) in [
        replace("codec-amr-v1", "codec-amr-v2"),
        replace(COMMIT, "0000000000000000000000000000000000000000"),
        replace(
            r#""name":"gsm690_5_15_bitorder""#,
            r#""name":"gsm690_4_75_bitorder""#,
        ),
        replace(r#""values":"0 1 2 3 4"#, r#""values":"0 0 2 3 4"#),
        replace(
            r#""value":8,"name":"AMR SID","is_speech":0"#,
            r#""value":8,"name":"AMR SID","is_speech":1"#,
        ),
        replace(r#""value":16,"#, r#""value":17,"#),
        edit_line(r#""kind":"s_to_d""#, r#""rc":95"#, r#""rc":94"#),
        edit_line(r#""kind":"s_to_d""#, "a5a5a5a5\"}", "a5a5a500\"}"),
        edit_line(r#""kind":"d_to_s""#, r#""rc":-22"#, r#""rc":0"#),
        edit_line(r#""kind":"param_to_sbits""#, r#""rc":0"#, r#""rc":-22"#),
        edit_line(
            r#""kind":"sbits_to_param""#,
            "42405 42405 42405 42405\"",
            "42405 42405 42405 0\"",
        ),
        edit_line(r#""kind":"rtp_enc""#, r#""rc":33"#, r#""rc":34"#),
        edit_line(
            r#""kind":"rtp_enc""#,
            r#""payload":"003ca5"#,
            r#""payload":"003c00"#,
        ),
        edit_line(r#""kind":"rtp_dec""#, r#""bfi":1"#, r#""bfi":2"#),
        edit_line(r#""kind":"rtp_dec""#, r#""cmi":-1,"#, r#""cmi":3,"#),
        edit_line(
            r#""kind":"rtp_dec""#,
            r#""rc":-22,"cmr":238"#,
            r#""rc":-22,"cmr":7"#,
        ),
        edit_line(r#""kind":"rtp_dec""#, r#""outputs":1"#, r#""outputs":2"#),
        edit_line(r#""kind":"rtp_dec""#, r#""rc":14"#, r#""rc":14,"extra":1"#),
        replace(r#""case":"upstream_round_trip""#, r#""case":"round_trip""#),
        edit_line(
            r#""case":"upstream_sid_update""#,
            r#""sti":16"#,
            r#""sti":0"#,
        ),
        edit_line(
            r#""case":"upstream_round_trip""#,
            r#""rc":33"#,
            r#""rc":32"#,
        ),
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

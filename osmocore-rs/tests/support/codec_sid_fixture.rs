//! Shared reader for the FR, EFR and HR comfort noise (SID) fixture. Checks the shape of
//! the C observations; the expected results come only from the recording.

pub const FINGERPRINT: u64 = 0xd03933bcede8b2d4;
pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
/// Bytes after each changed frame, which the harness fills with `FILL`.
pub const GUARD: usize = 4;
pub const FILL: u8 = 0xa5;

/// Record groups in file order, with their sizes.
pub const SECTIONS: &[(&str, usize)] = &[
    ("frame", 4),
    ("fr_bit_offsets", 1),
    ("classify", 1219),
    ("bfi", 18),
    ("upstream_classify", 390),
    ("check", 116),
    ("upstream_check", 20),
    ("reset", 30),
    ("preen", 20),
];

/// The silence and homing frames, in file order.
pub const FRAMES: [(&str, Codec); 4] = [
    ("osmo_gsm611_silence_frame", Codec::Fr),
    ("osmo_gsm620_silence_frame", Codec::Hr),
    ("osmo_gsm620_homing_frame", Codec::Hr),
    ("osmo_gsm660_homing_frame", Codec::Efr),
];

/// Entries of `enum gsm610_rtp_bit_offsets`: the signature and the 260 bits.
pub const FR_BIT_OFFSETS: usize = 264;

/// Upstream's records per codec: `codec_{fr,efr,hr}_sid_test`, then `codec_test`'s SID
/// checks in the order of `codec_test.ok`.
pub const UPSTREAM_CLASSIFY: [(Codec, usize); 3] =
    [(Codec::Fr, 175), (Codec::Efr, 175), (Codec::Hr, 40)];
pub const UPSTREAM_CHECK: [(Codec, usize); 3] = [(Codec::Fr, 2), (Codec::Hr, 2), (Codec::Fr, 16)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Fr,
    Efr,
    Hr,
}

impl Codec {
    /// Bytes of a frame in RTP or TS 101 318 format.
    pub const fn bytes(self) -> usize {
        match self {
            Codec::Fr => 33,
            Codec::Efr => 31,
            Codec::Hr => 14,
        }
    }

    fn parse(value: &str) -> Result<Self, String> {
        match value {
            r#""fr""# => Ok(Codec::Fr),
            r#""efr""# => Ok(Codec::Efr),
            r#""hr""# => Ok(Codec::Hr),
            _ => Err(format!("bad codec {value}")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// A silence or homing frame.
    Frame { name: String, bytes: Vec<u8> },
    /// The names of `enum gsm610_rtp_bit_offsets` and their values.
    FrBitOffsets {
        names: Vec<String>,
        values: Vec<u16>,
    },
    /// `osmo_*_check_sid()` over the whole frame and `osmo_*_sid_classify()`. For HR,
    /// `class_bci` and `bfi` come from a second call with BCI set and `bfi_from_bci`
    /// starting false; for FR and EFR both are -1.
    Classify {
        codec: Codec,
        case: String,
        frame: Vec<u8>,
        check: bool,
        class: u8,
        class_bci: i8,
        bfi: i8,
    },
    /// `osmo_hr_sid_classify()` with `bfi_from_bci` NULL (`bfi_init` -1, `bfi` -1), or
    /// starting as `bfi_init`.
    Bfi {
        frame: Vec<u8>,
        bci: bool,
        bfi_init: i8,
        class: u8,
        bfi: i8,
    },
    /// `osmo_*_check_sid()` with `payload_len` `len`.
    Check {
        codec: Codec,
        case: String,
        payload: Vec<u8>,
        len: usize,
        result: bool,
    },
    /// `osmo_*_sid_reset()` (`rc` -1), or with `preen` `osmo_*_sid_preen()`, on a copy of
    /// `input` followed by `GUARD` bytes of `FILL`.
    Change {
        preen: bool,
        codec: Codec,
        case: String,
        input: Vec<u8>,
        rc: i8,
        /// Includes the guard bytes.
        output: Vec<u8>,
    },
}

impl Record {
    fn section(&self) -> &'static str {
        match self {
            Record::Frame { .. } => "frame",
            Record::FrBitOffsets { .. } => "fr_bit_offsets",
            Record::Classify { case, .. } if case == "upstream" => "upstream_classify",
            Record::Classify { .. } => "classify",
            Record::Bfi { .. } => "bfi",
            Record::Check { case, .. } if case == "upstream" => "upstream_check",
            Record::Check { .. } => "check",
            Record::Change { preen: false, .. } => "reset",
            Record::Change { preen: true, .. } => "preen",
        }
    }

    fn codec(&self) -> Option<Codec> {
        match self {
            Record::Classify { codec, .. }
            | Record::Check { codec, .. }
            | Record::Change { codec, .. } => Some(*codec),
            Record::Bfi { .. } => Some(Codec::Hr),
            _ => None,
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
/// hold no commas, quotes or escapes.
fn fields(line: &str) -> Result<Vec<(&str, &str)>, String> {
    let body = line
        .strip_prefix('{')
        .and_then(|line| line.strip_suffix('}'))
        .ok_or_else(|| format!("not an object: {line}"))?;
    if body.contains('\\') {
        return Err(format!("escapes aren't expected: {line}"));
    }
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

fn class(value: &str) -> Result<u8, String> {
    match parsed(value)? {
        class @ 0..=2 => Ok(class),
        class => Err(format!("bad SID class {class}")),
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
        Some(r#""frame""#) => {
            expect(&["kind", "name", "bytes"])?;
            Ok(Record::Frame {
                name: text(1)?,
                bytes: bytes(2)?,
            })
        }
        Some(r#""fr_bit_offsets""#) => {
            expect(&["kind", "names", "values"])?;
            Ok(Record::FrBitOffsets {
                names: string(value(1))?.split(' ').map(str::to_owned).collect(),
                values: string(value(2))?
                    .split(' ')
                    .map(parsed)
                    .collect::<Result<_, _>>()?,
            })
        }
        Some(r#""classify""#) => {
            expect(&[
                "kind",
                "codec",
                "case",
                "frame",
                "check",
                "class",
                "class_bci",
                "bfi",
            ])?;
            Ok(Record::Classify {
                codec: Codec::parse(value(1))?,
                case: text(2)?,
                frame: bytes(3)?,
                check: flag(value(4))?,
                class: class(value(5))?,
                class_bci: parsed(value(6))?,
                bfi: parsed(value(7))?,
            })
        }
        Some(r#""bfi""#) => {
            expect(&["kind", "frame", "bci", "bfi_init", "class", "bfi"])?;
            Ok(Record::Bfi {
                frame: bytes(1)?,
                bci: flag(value(2))?,
                bfi_init: parsed(value(3))?,
                class: class(value(4))?,
                bfi: parsed(value(5))?,
            })
        }
        Some(r#""check""#) => {
            expect(&["kind", "codec", "case", "payload", "len", "result"])?;
            Ok(Record::Check {
                codec: Codec::parse(value(1))?,
                case: text(2)?,
                payload: bytes(3)?,
                len: parsed(value(4))?,
                result: flag(value(5))?,
            })
        }
        Some(kind @ (r#""reset""# | r#""preen""#)) => {
            expect(&["kind", "codec", "case", "input", "rc", "output"])?;
            Ok(Record::Change {
                preen: kind == r#""preen""#,
                codec: Codec::parse(value(1))?,
                case: text(2)?,
                input: bytes(3)?,
                rc: parsed(value(4))?,
                output: bytes(5)?,
            })
        }
        _ => Err(format!("unknown record {line}")),
    }
}

/// Values only 0 or 1, or -1 where `absent`.
fn optional_flag(value: i8, absent: bool) -> bool {
    if absent {
        value == -1
    } else {
        value == 0 || value == 1
    }
}

fn check(record: &Record) -> Result<(), String> {
    let fail = |what: &str| Err(format!("{what}: {record:?}"));
    match record {
        Record::Frame { .. } | Record::FrBitOffsets { .. } => Ok(()),
        Record::Classify {
            codec,
            frame,
            check,
            class,
            class_bci,
            bfi,
            ..
        } => {
            let hr = *codec == Codec::Hr;
            if frame.len() != codec.bytes() {
                return fail("frame length");
            }
            if !optional_flag(*bfi, !hr)
                || (hr && !(0..=2).contains(class_bci))
                || (!hr && *class_bci != -1)
            {
                return fail("BCI results only for HR");
            }
            // A perfect SID frame, voiced for HR, classifies as valid.
            if *check && *class != 2 {
                return fail("a perfect SID frame must classify as valid");
            }
            Ok(())
        }
        Record::Bfi {
            frame,
            bci,
            bfi_init,
            bfi,
            ..
        } => {
            if frame.len() != Codec::Hr.bytes()
                || !(-1..=1).contains(bfi_init)
                || (*bfi_init == -1) != (*bfi == -1)
                || !optional_flag(*bfi, *bfi_init == -1)
            {
                return fail("bfi_from_bci output");
            }
            // bfi_from_bci is only ever set to true, and only with BCI.
            if (*bfi_init == 1 && *bfi != 1) || (!bci && *bfi != *bfi_init) {
                return fail("bfi_from_bci cleared or set without BCI");
            }
            Ok(())
        }
        Record::Check {
            codec,
            payload,
            len,
            ..
        } => {
            if payload.len() != *len || *len > codec.bytes() + 1 {
                return fail("payload length");
            }
            Ok(())
        }
        Record::Change {
            preen,
            codec,
            input,
            rc,
            output,
            ..
        } => {
            let bytes = codec.bytes();
            if input.len() != bytes || output.len() != bytes + GUARD {
                return fail("frame length");
            }
            if output[bytes..].iter().any(|&byte| byte != FILL) {
                return fail("writes past the frame");
            }
            if *preen && *codec == Codec::Hr || !optional_flag(*rc, !preen) {
                return fail("preen result");
            }
            if *preen && *rc == 0 && output[..bytes] != input[..] {
                return fail("a rejected frame must stay untouched");
            }
            Ok(())
        }
    }
}

fn check_constants(records: &[Record]) -> Result<(), String> {
    for (record, (name, codec)) in records.iter().zip(FRAMES) {
        match record {
            Record::Frame { name: found, bytes }
                if found == name && bytes.len() == codec.bytes() => {}
            _ => return Err(format!("{name}: unexpected frame")),
        }
    }
    match &records[FRAMES.len()] {
        Record::FrBitOffsets { names, values }
            if names.len() == FR_BIT_OFFSETS
                && values.iter().copied().eq(0..FR_BIT_OFFSETS as u16)
                && names.iter().all(|name| name.starts_with("GSM610_RTP_")) =>
        {
            Ok(())
        }
        _ => Err("gsm610_rtp_bit_offsets must name 264 consecutive offsets".to_owned()),
    }
}

/// Upstream's records come in its codecs' order and numbers.
fn check_upstream(
    records: &[Record],
    section: &str,
    expected: &[(Codec, usize)],
) -> Result<(), String> {
    let codecs = records
        .iter()
        .filter(|record| record.section() == section)
        .map(|record| record.codec());
    let expected = expected
        .iter()
        .flat_map(|&(codec, count)| std::iter::repeat_n(Some(codec), count));
    if codecs.eq(expected) {
        Ok(())
    } else {
        Err(format!("{section} records out of upstream's order"))
    }
}

pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut lines = text.lines();
    let expected = format!(r#"{{"schema":"codec-sid-v1","libosmocore_commit":"{COMMIT}"}}"#);
    if lines.next() != Some(expected.as_str()) {
        return Err("unexpected metadata".to_owned());
    }
    if !text.ends_with('\n') {
        return Err("missing final newline".to_owned());
    }
    let records = lines.map(record).collect::<Result<Vec<_>, _>>()?;
    let mut remaining = records.as_slice();
    for &(section, count) in SECTIONS {
        let found = remaining
            .iter()
            .take_while(|record| record.section() == section)
            .count();
        if found != count {
            return Err(format!(
                "expected {count} {section} records here, found {found}"
            ));
        }
        remaining = &remaining[count..];
    }
    if !remaining.is_empty() {
        return Err(format!(
            "{} records after the last section",
            remaining.len()
        ));
    }
    check_constants(&records)?;
    check_upstream(&records, "upstream_classify", &UPSTREAM_CLASSIFY)?;
    check_upstream(&records, "upstream_check", &UPSTREAM_CHECK)?;
    records.iter().try_for_each(check)?;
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
        assert!(text.contains(from), "corruption target {from} missing");
        text.replacen(from, to, 1)
    };
    // Changes the first line containing `marker`, replacing `from` there.
    let edit_line = |marker: &str, from: &str, to: &str| {
        let mut done = false;
        let lines: Vec<String> = text
            .lines()
            .map(|line| {
                if !done && line.contains(marker) && line.contains(from) {
                    done = true;
                    line.replacen(from, to, 1)
                } else {
                    line.to_owned()
                }
            })
            .collect();
        assert!(done, "corruption target {marker} / {from} missing");
        lines.join("\n") + "\n"
    };
    let truncated = text
        .lines()
        .take(text.lines().count() - 1)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let corruptions = [
        replace("codec-sid-v1", "codec-sid-v0"),
        replace(COMMIT, "0000000000000000000000000000000000000000"),
        text.trim_end_matches('\n').to_owned(),
        replace(
            r#""name":"osmo_gsm620_homing_frame""#,
            r#""name":"osmo_gsm620_dhf""#,
        ),
        replace("GSM610_RTP_SIGNATURE_0 ", ""),
        replace(r#""values":"0 1 2 "#, r#""values":"0 2 2 "#),
        edit_line(r#""case":"flip""#, r#""class_bci":-1"#, r#""class_bci":0"#),
        edit_line(r#""codec":"hr","case":"flip""#, r#""bfi":0"#, r#""bfi":-1"#),
        edit_line(r#""case":"sid""#, r#""class":2"#, r#""class":1"#),
        edit_line(r#""kind":"classify""#, r#""class":"#, r#""class":3,"x":"#),
        edit_line(r#""bfi_init":1"#, r#""bfi":1}"#, r#""bfi":0}"#),
        edit_line(r#""bci":0,"bfi_init":0"#, r#""bfi":0}"#, r#""bfi":1}"#),
        edit_line(r#""bfi_init":-1"#, r#""bfi":-1}"#, r#""bfi":0}"#),
        edit_line(r#""case":"length""#, r#""len":0"#, r#""len":1"#),
        edit_line(r#""kind":"reset""#, "a5a5a5a5\"", "a5a5a500\""),
        edit_line(r#""kind":"preen""#, r#""rc":1"#, r#""rc":-1"#),
        edit_line(r#""kind":"reset""#, r#""rc":-1"#, r#""rc":0"#),
        edit_line(
            r#""codec":"efr","case":"upstream""#,
            r#""codec":"efr""#,
            r#""codec":"fr""#,
        ),
        edit_line(
            r#""kind":"check","codec":"hr","case":"upstream""#,
            r#""case":"upstream""#,
            r#""case":"length""#,
        ),
        replace(r#""kind":"preen""#, r#""kind":"reset""#),
        replace(r#""kind":"bfi""#, r#""kind":"classify""#),
        truncated,
        text.to_owned() + &text.lines().last().unwrap().replace("preen", "reset") + "\n",
        edit_line(r#""kind":"frame""#, r#""bytes":"da"#, r#""bytes":"DA"#),
    ];
    for (index, corrupt) in corruptions.iter().enumerate() {
        assert!(parse(corrupt).is_err(), "corruption {index} was accepted");
    }
}

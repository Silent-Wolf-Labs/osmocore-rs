//! Shared reader for the full rate error concealment (ECU) fixture. Checks the shape of
//! the C observations; the expected results come only from the recording.

pub const FINGERPRINT: u64 = 0x44f19b356689d029;
pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
/// Bytes of a full rate frame in RTP format.
pub const FRAME: usize = 33;
/// Bytes after each output frame, which the harness fills with `FILL`.
pub const GUARD: usize = 4;
pub const FILL: u8 = 0xa5;

/// Whether `osmo_ecu_init()` created an ECU for each codec: HR, FR, EFR, AMR and
/// `_NUM_OSMO_ECU_CODECS`.
pub const CREATED: [bool; 5] = [false, true, false, false, false];

/// The sequences in file order, with their numbers of calls.
pub const SEQUENCES: &[(&str, usize)] = &[
    ("no_input", 2),
    ("speech_loss", 21),
    ("speech_loss", 21),
    ("speech_loss", 21),
    ("speech_loss", 21),
    ("speech_loss", 21),
    ("speech_loss", 21),
    ("speech_recovery", 21),
    ("sid_loss", 69),
    ("sid_loss", 53),
    ("sid_loss", 53),
    ("sid_loss", 53),
    ("sid_loss", 53),
    ("sid_loss", 53),
    ("sid_repair", 3),
    ("sid_updates", 148),
    ("speech_pause_speech", 40),
    ("invalid_sid_in_pause", 98),
    ("invalid_sid_first", 3),
    ("invalid_sid_in_muting", 108),
    ("invalid_sid_after_muting", 106),
    ("invalid_sid_after_speech", 60),
    ("invalid_sid_after_lost_speech", 15),
    ("invalid_sid_after_second_burst", 22),
    ("ignored", 79),
    ("upstream_simple", 42),
    ("upstream_realistic", 67),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    /// `osmo_ecu_frame_in()`, with `osmo_ecu_is_dtx_pause()` after it.
    In {
        bfi: bool,
        frame: Vec<u8>,
        rc: i32,
        dtx: bool,
    },
    /// `osmo_ecu_frame_out()` into a buffer of `FILL`, with `osmo_ecu_is_dtx_pause()`
    /// after it.
    Out {
        rc: i32,
        /// Includes the guard bytes.
        frame: Vec<u8>,
        dtx: bool,
    },
}

/// The calls made on one ECU, from its creation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sequence {
    pub case: String,
    /// `osmo_ecu_is_dtx_pause()` before the first call.
    pub dtx: bool,
    pub calls: Vec<Call>,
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

/// The raw values of a flat JSON object whose keys are exactly `keys`, in order. Strings
/// hold no commas or quotes.
fn values<'a, const N: usize>(line: &'a str, keys: [&str; N]) -> Result<[&'a str; N], String> {
    let body = line
        .strip_prefix('{')
        .and_then(|line| line.strip_suffix('}'))
        .ok_or_else(|| format!("not an object: {line}"))?;
    let fields: Vec<&str> = body.split(',').collect();
    if fields.len() != N {
        return Err(format!("unexpected fields: {line}"));
    }
    let mut values = [""; N];
    for ((value, field), key) in values.iter_mut().zip(fields).zip(keys) {
        *value = field
            .strip_prefix(&format!("\"{key}\":"))
            .ok_or_else(|| format!("expected {key}: {line}"))?;
    }
    Ok(values)
}

fn string(value: &str) -> Result<&str, String> {
    value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .filter(|value| !value.contains('"'))
        .ok_or_else(|| format!("not a string: {value}"))
}

fn number(value: &str) -> Result<i32, String> {
    let number: i32 = value.parse().map_err(|_| format!("bad number {value}"))?;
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

fn call(line: &str) -> Result<Call, String> {
    if line.starts_with(r#"{"kind":"in","#) {
        let [_, bfi, frame, rc, dtx] = values(line, ["kind", "bfi", "frame", "rc", "dtx"])?;
        let frame = hex(string(frame)?)?;
        if frame.len() > FRAME + 1 {
            return Err(format!("input frame length: {line}"));
        }
        let rc = number(rc)?;
        if rc != 0 {
            return Err(format!("frame_in always returns 0: {line}"));
        }
        Ok(Call::In {
            bfi: flag(bfi)?,
            frame,
            rc,
            dtx: flag(dtx)?,
        })
    } else if line.starts_with(r#"{"kind":"out","#) {
        let [_, rc, frame, dtx] = values(line, ["kind", "rc", "frame", "dtx"])?;
        let frame = hex(string(frame)?)?;
        let rc = number(rc)?;
        if rc != FRAME as i32 || frame.len() != FRAME + GUARD {
            return Err(format!("output frame length: {line}"));
        }
        if frame[FRAME..].iter().any(|&byte| byte != FILL) {
            return Err(format!("writes past the frame: {line}"));
        }
        if frame[0] >> 4 != 0xd {
            return Err(format!("output without the signature: {line}"));
        }
        Ok(Call::Out {
            rc,
            frame,
            dtx: flag(dtx)?,
        })
    } else {
        Err(format!("unknown record {line}"))
    }
}

/// Bad frames and `frame_out()` never change whether the ECU is in a DTX pause.
fn check_dtx(sequence: &Sequence) -> Result<(), String> {
    if sequence.dtx {
        return Err(format!("{}: a new ECU in a pause", sequence.case));
    }
    let mut pause = sequence.dtx;
    for call in &sequence.calls {
        let (good, dtx) = match call {
            Call::In {
                bfi, frame, dtx, ..
            } => (!bfi && frame.len() == FRAME, *dtx),
            Call::Out { dtx, .. } => (false, *dtx),
        };
        if !good && dtx != pause {
            return Err(format!("{}: pause changed by {call:?}", sequence.case));
        }
        pause = dtx;
    }
    Ok(())
}

pub fn parse(text: &str) -> Result<Vec<Sequence>, String> {
    let mut lines = text.lines();
    let expected = format!(r#"{{"schema":"codec-ecu-v1","libosmocore_commit":"{COMMIT}"}}"#);
    if lines.next() != Some(expected.as_str()) {
        return Err("unexpected metadata".to_owned());
    }
    if !text.ends_with('\n') {
        return Err("missing final newline".to_owned());
    }
    for (codec, created) in CREATED.into_iter().enumerate() {
        let line = lines.next().unwrap_or_default();
        let [kind, found, result] = values(line, ["kind", "codec", "created"])?;
        if kind != r#""init""# || number(found)? != codec as i32 || flag(result)? != created {
            return Err(format!("unexpected ECU creation {line}"));
        }
    }
    let mut sequences = Vec::new();
    for &(case, count) in SEQUENCES {
        let line = lines.next().unwrap_or_default();
        let [kind, found, dtx] = values(line, ["kind", "case", "dtx"])?;
        if kind != r#""sequence""# || string(found)? != case {
            return Err(format!("expected sequence {case}, found {line}"));
        }
        let sequence = Sequence {
            case: case.to_owned(),
            dtx: flag(dtx)?,
            calls: lines
                .by_ref()
                .take(count)
                .map(call)
                .collect::<Result<Vec<_>, _>>()?,
        };
        if sequence.calls.len() != count {
            return Err(format!("{case}: expected {count} calls"));
        }
        check_dtx(&sequence)?;
        sequences.push(sequence);
    }
    match lines.next() {
        None => Ok(sequences),
        Some(line) => Err(format!("record after the last sequence: {line}")),
    }
}

pub fn validate(text: &str) -> Vec<Sequence> {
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
    let last = text.lines().last().unwrap();
    let corruptions = [
        replace("codec-ecu-v1", "codec-ecu-v0"),
        replace(COMMIT, "0000000000000000000000000000000000000000"),
        text.trim_end_matches('\n').to_owned(),
        replace(r#""codec":0,"created":0"#, r#""codec":0,"created":1"#),
        replace(r#""codec":4"#, r#""codec":5"#),
        replace(
            r#""case":"no_input","dtx":0"#,
            r#""case":"no_input","dtx":1"#,
        ),
        replace(r#""case":"sid_loss""#, r#""case":"speech_loss""#),
        replace(r#""kind":"in","bfi":0"#, r#""kind":"in","bfi":2"#),
        replace(r#""rc":0"#, r#""rc":-22"#),
        replace(r#""rc":33"#, r#""rc":32"#),
        replace(r#""rc":33"#, r#""rc":033"#),
        replace(r#"a5a5a5a5","dtx""#, r#"a5a5a500","dtx""#),
        replace(r#"a5a5a5a5","dtx""#, r#"a5a5a5","dtx""#),
        replace(r#"a5a5a5a5","dtx":0"#, r#"a5a5a5a5","dtx":1"#),
        replace(
            r#""kind":"out","rc":33,"frame":"da"#,
            r#""kind":"out","rc":33,"frame":"ca"#,
        ),
        replace(
            r#""kind":"out","rc":33,"frame":"da"#,
            r#""kind":"out","rc":33,"frame":"DA"#,
        ),
        replace(r#""kind":"out","rc":33"#, r#""kind":"out","ret":33"#),
        replace(r#""kind":"out""#, r#""kind":"output""#),
        text.strip_suffix(&format!("{last}\n")).unwrap().to_owned(),
        format!("{text}{last}\n"),
    ];
    for (index, corrupt) in corruptions.iter().enumerate() {
        assert!(parse(corrupt).is_err(), "corruption {index} was accepted");
    }
}

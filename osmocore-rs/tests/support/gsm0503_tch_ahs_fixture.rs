//! Shared reader for the GSM 05.03 TCH/AHS (AMR half rate) and TCH/AHS DTX fixture.
//! Checks the shape of the C observations; the expected results come only from the
//! recording.

pub const FINGERPRINT: u64 = 0x3719d35de74848dc;
pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
/// Bytes after each destination, which the harness fills with `FILL`.
pub const GUARD: usize = 4;
pub const FILL: u8 = 0xa5;
/// Written before a decode into `cmr`, and into `ft` when the call doesn't read it.
pub const SENTINEL: u8 = 0xee;
/// Written into `mode_id` before a harness detection; upstream's replay writes -1.
pub const MODE_ID_SENTINEL: i32 = 99;
pub const BURST_BITS: usize = 116;
/// A decode reads a window of six bursts.
pub const BURSTS_LEN: usize = 6 * BURST_BITS;
/// The detector takes 456 soft bits: the 228-bit block, then zeros from the harness.
pub const CODED_LEN: usize = 456;
pub const BLOCK_LEN: usize = 228;
pub const MAX_FRAME: usize = 31;
/// Frame lengths of the AMR modes, 4.75 kbit/s first. TCH/AHS carries the first six.
pub const MODE_BYTES: [usize; 8] = [12, 13, 15, 17, 19, 20, 26, 31];
pub const AHS_MODES: usize = 6;
/// Convolutionally coded bits of each TCH/AHS mode, which a speech decode counts.
pub const CONV_BITS: [i32; AHS_MODES] = [212, 212, 208, 200, 196, 188];
/// The counts C writes when a codec number isn't a TCH/AHS mode.
pub const UNKNOWN_MODE_BITS: i32 = 159;
/// `gsm0503_amr_dtx_frames` values that a TCH/AHS call can return.
pub const AMR_OTHER: u8 = 0;
pub const AHS_SID_UPDATE: u8 = 5;
pub const AHS_SID_UPDATE_CN: u8 = 6;
pub const AHS_SID_FIRST_P1: u8 = 7;
pub const AHS_SID_FIRST_P2: u8 = 8;
pub const AHS_ONSET: u8 = 9;
pub const AHS_SID_FIRST_INH: u8 = 10;
pub const AHS_SID_UPDATE_INH: u8 = 11;

/// Record groups in file order, with their sizes.
pub const SECTIONS: &[(&str, usize)] = &[
    ("table", 2),
    ("upstream", 10),
    ("encode", 833),
    ("decode", 375),
    ("detect", 62),
    ("dtx", 134),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// `gsm0503_ahs_ic_ubit` and `_sbit`, four rows of four.
    Table { name: String, values: Vec<i16> },
    /// `gsm0503_tch_ahs_encode()` into bursts that start as `FILL`.
    Encode {
        case: String,
        len: i32,
        data: Vec<u8>,
        codec_mode_req: bool,
        codec: Vec<u8>,
        ft: u8,
        cmr: u8,
        rc: i32,
        /// Includes the guard bytes.
        bursts: Vec<u8>,
    },
    /// `gsm0503_tch_ahs_decode()`, or `gsm0503_tch_ahs_decode_dtx()` when `dtx_in` is
    /// set. `ft` starts as `ft_in` and `cmr` as `cmr_in`. `n_errors` and
    /// `n_bits_total` start as -1.
    Decode {
        case: String,
        odd: bool,
        codec_mode_req: bool,
        codec: Vec<u8>,
        ft_in: u8,
        cmr_in: u8,
        dtx_in: Option<u8>,
        input: Vec<i8>,
        rc: i32,
        ft: u8,
        cmr: u8,
        dtx: Option<u8>,
        n_errors: i32,
        n_bits_total: i32,
        /// Includes the guard bytes.
        data: Vec<u8>,
    },
    /// `gsm0503_detect_ahs_dtx_frame2()` on a deinterleaved block followed by zeros, or
    /// on one of upstream's 456-bit samples. `in_band` is the in-band data the harness
    /// built where its frame type carries one, an input.
    Detect {
        case: String,
        in_band: Option<u8>,
        input: Vec<i8>,
        frame: u8,
        n_errors: i32,
        n_bits_total: i32,
        mode_id: i32,
    },
    /// What the harness built into the DTX block that the next decodes read, an input:
    /// its frame type, the in-band data it carries (the CMI of a SID_UPDATE,
    /// SID_UPDATE_INH or ONSET), and for a SID_UPDATE its CMC or CMR and 35 comfort noise
    /// bits.
    DtxSource {
        frame: u8,
        id: u8,
        request_id: Option<u8>,
        comfort_noise: Vec<u8>,
    },
}

impl Record {
    fn section(&self) -> &'static str {
        match self {
            Record::Table { .. } => "table",
            Record::Encode { case, .. }
            | Record::Decode { case, .. }
            | Record::Detect { case, .. }
                if case.starts_with("upstream") =>
            {
                "upstream"
            }
            Record::Encode { case, .. } if !case.ends_with("_source") => "encode",
            Record::Detect { .. } => "detect",
            Record::DtxSource { .. } => "dtx",
            Record::Decode { case, .. }
                if case.starts_with("sid_") || case.starts_with("onset") =>
            {
                "dtx"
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

/// An in-band value, or -1 for none.
fn optional(value: &str) -> Result<Option<u8>, String> {
    match parsed::<i32>(value)? {
        -1 => Ok(None),
        id @ 0..=3 => Ok(Some(id as u8)),
        other => Err(format!("bad in-band value {other}")),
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
        Some(r#""encode""#) => {
            expect(&[
                "kind",
                "case",
                "len",
                "data",
                "codec_mode_req",
                "codec",
                "ft",
                "cmr",
                "rc",
                "bursts",
            ])?;
            let len: i32 = parsed(value(2))?;
            let data = bytes(3)?;
            if usize::try_from(len).unwrap_or(0) != data.len() {
                return Err("encode length differs from its data".to_owned());
            }
            Ok(Record::Encode {
                case: text(1)?,
                len,
                data,
                codec_mode_req: flag(value(4))?,
                codec: bytes(5)?,
                ft: parsed(value(6))?,
                cmr: parsed(value(7))?,
                rc: parsed(value(8))?,
                bursts: bytes(9)?,
            })
        }
        Some(r#""decode""#) => {
            expect(&[
                "kind",
                "case",
                "odd",
                "codec_mode_req",
                "codec",
                "ft_in",
                "cmr_in",
                "dtx_in",
                "input",
                "rc",
                "ft",
                "cmr",
                "dtx",
                "n_errors",
                "n_bits_total",
                "data",
            ])?;
            let dtx_in = match parsed::<i32>(value(7))? {
                -1 => None,
                value => Some(u8::try_from(value).map_err(|e| e.to_string())?),
            };
            let dtx = match value(12) {
                "null" => None,
                value => Some(parsed(value)?),
            };
            Ok(Record::Decode {
                case: text(1)?,
                odd: flag(value(2))?,
                codec_mode_req: flag(value(3))?,
                codec: bytes(4)?,
                ft_in: parsed(value(5))?,
                cmr_in: parsed(value(6))?,
                dtx_in,
                input: soft(bytes(8)?),
                rc: parsed(value(9))?,
                ft: parsed(value(10))?,
                cmr: parsed(value(11))?,
                dtx,
                n_errors: parsed(value(13))?,
                n_bits_total: parsed(value(14))?,
                data: bytes(15)?,
            })
        }
        Some(r#""detect""#) => {
            expect(&[
                "kind",
                "case",
                "in_band",
                "input",
                "frame",
                "n_errors",
                "n_bits_total",
                "mode_id",
            ])?;
            Ok(Record::Detect {
                case: text(1)?,
                in_band: optional(value(2))?,
                input: soft(bytes(3)?),
                frame: parsed(value(4))?,
                n_errors: parsed(value(5))?,
                n_bits_total: parsed(value(6))?,
                mode_id: parsed(value(7))?,
            })
        }
        Some(r#""dtx_source""#) => {
            expect(&["kind", "frame", "id", "request_id", "comfort_noise"])?;
            Ok(Record::DtxSource {
                frame: parsed(value(1))?,
                id: parsed(value(2))?,
                request_id: optional(value(3))?,
                comfort_noise: bytes(4)?,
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

fn soft_input(what: &str, input: &[i8], len: usize) -> Result<(), String> {
    if input.len() != len {
        return Err(format!("{what}: unexpected input length"));
    }
    if input.contains(&-128) {
        return Err(format!("{what}: -128 is outside the sbit_t range"));
    }
    Ok(())
}

/// Whether burst position `index` belongs to a TCH/H block that starts with burst 0. A
/// speech block has the even data bits and `hu` of bursts 0 and 1 and the odd data bits
/// and `hl` of bursts 2 and 3. A FACCH/H block has the even data bits and `hu` of bursts
/// 0 to 3 and the odd data bits and `hl` of bursts 2 to 5.
pub fn block_position(index: usize, facch: bool) -> bool {
    let (burst, bit) = (index / BURST_BITS, index % BURST_BITS);
    let (even, odd) = if facch {
        (burst < 4, (2..6).contains(&burst))
    } else {
        (burst < 2, (2..4).contains(&burst))
    };
    match bit {
        57 => odd,
        58 => even,
        _ => {
            let data = if bit < 57 { bit } else { bit - 2 };
            if data % 2 == 0 { even } else { odd }
        }
    }
}

fn check_tables(records: &[Record]) -> Result<(), String> {
    let [
        Record::Table {
            name: ubit_name,
            values: ubits,
        },
        Record::Table {
            name: sbit_name,
            values: sbits,
        },
        ..,
    ] = records
    else {
        return Err("expected the in-band tables first".to_owned());
    };
    if ubit_name != "gsm0503_ahs_ic_ubit"
        || sbit_name != "gsm0503_ahs_ic_sbit"
        || ubits.len() != 16
        || sbits.len() != 16
    {
        return Err("unexpected in-band tables".to_owned());
    }
    // A soft-bit table holds 127 for each 0 and -127 for each 1 of its bit table, and the
    // four code words differ.
    let consistent = ubits.iter().zip(sbits).all(|(u, s)| match u {
        0 => *s == 127,
        1 => *s == -127,
        _ => false,
    });
    let rows: Vec<&[i16]> = ubits.chunks(4).collect();
    let distinct = rows
        .iter()
        .enumerate()
        .all(|(i, row)| rows[..i].iter().all(|other| other != row));
    if !consistent || !distinct {
        return Err("in-band tables are inconsistent".to_owned());
    }
    Ok(())
}

fn check_encode(record: &Record) -> Result<(), String> {
    let Record::Encode {
        case,
        len,
        codec_mode_req,
        codec,
        ft,
        cmr,
        rc,
        bursts,
        ..
    } = record
    else {
        unreachable!("an encode record");
    };
    let (len, ft, cmr, rc) = (*len, *ft, *cmr, *rc);
    let codec_mode_req = *codec_mode_req;
    // FACCH comes first; then the in-band data must have four values, the frame type must
    // index the codec set, the codec must be a TCH/AHS mode and the length must be its
    // own or 0 for a bad frame.
    let id = if codec_mode_req { cmr } else { ft };
    let mode = codec.get(usize::from(ft)).copied();
    let facch = len == 23;
    let valid = facch
        || (id < 4
            && mode.is_some_and(|mode| {
                usize::from(mode) < AHS_MODES
                    && (len == 0 || usize::try_from(len) == Ok(MODE_BYTES[usize::from(mode)]))
            }));
    if rc != if valid { 0 } else { -1 } {
        return Err(format!("{case}: unexpected result {rc}"));
    }
    guard(case, bursts, BURSTS_LEN)?;
    // The block's positions, its stealing flags included, or on error none.
    let flag = u8::from(facch);
    let written = bursts[..BURSTS_LEN].iter().enumerate().all(|(index, bit)| {
        match (valid, block_position(index, facch)) {
            (true, true) if matches!(index % BURST_BITS, 57 | 58) => *bit == flag,
            (true, true) => *bit <= 1,
            _ => *bit == FILL,
        }
    });
    if !written {
        return Err(format!("{case}: unexpected bursts"));
    }
    Ok(())
}

fn check(record: &Record) -> Result<(), String> {
    match record {
        Record::Table { .. } => Ok(()),
        Record::DtxSource {
            frame,
            request_id,
            comfort_noise,
            ..
        } => {
            // Only a SID_UPDATE carries a request and comfort noise.
            let update = *frame == AHS_SID_UPDATE;
            let valid = (AHS_SID_UPDATE..=AHS_SID_UPDATE_INH).contains(frame)
                && *frame != AHS_SID_UPDATE_CN
                && request_id.is_some() == update
                && comfort_noise.len() == if update { 35 } else { 0 }
                && comfort_noise.iter().all(|bit| *bit <= 1);
            if valid {
                Ok(())
            } else {
                Err("unexpected DTX source".to_owned())
            }
        }
        Record::Encode { .. } => check_encode(record),
        Record::Decode {
            case,
            codec_mode_req,
            ft_in,
            cmr_in,
            dtx_in,
            input,
            rc,
            ft,
            cmr,
            dtx,
            n_errors,
            n_bits_total,
            data,
            ..
        } => {
            soft_input(case, input, BURSTS_LEN)?;
            // FACCH, a SID frame, speech, a DTX block without a frame, in-band data beyond
            // the codec set (with the counts untouched unless DTX detection cleared them),
            // a codec that isn't a TCH/AHS mode, or a failure.
            let speech = |bits: &i32| CONV_BITS.contains(bits);
            let consistent = match rc {
                23 => *n_bits_total == 456,
                5 => matches!(n_bits_total, 114 | 424),
                12 | 13 | 15 | 17 | 19 | 20 => {
                    let mode = MODE_BYTES
                        .iter()
                        .position(|len| *len as i32 == *rc)
                        .unwrap();
                    *n_bits_total == CONV_BITS[mode]
                }
                0 => matches!(n_bits_total, 114 | 212),
                1..=3 => {
                    (*n_errors, *n_bits_total) == if dtx.is_some() { (0, 0) } else { (-1, -1) }
                }
                -1 => {
                    speech(n_bits_total)
                        || matches!(n_bits_total, 424 | 456)
                        || (*n_errors, *n_bits_total) == (UNKNOWN_MODE_BITS, UNKNOWN_MODE_BITS)
                }
                _ => false,
            };
            let counted = (1..=3).contains(rc) || (0..=*n_bits_total).contains(n_errors);
            if !consistent || !counted {
                return Err(format!("{case}: inconsistent decode result"));
            }
            // The SID_UPDATE replay starts `cmr` as 0, as upstream does; the rest as `SENTINEL`.
            if *cmr_in != if case == "upstream" { 0 } else { SENTINEL } {
                return Err(format!("{case}: unexpected starting cmr"));
            }
            // `ft` and `cmr` change only to in-band data, and `ft` only when it isn't read.
            let in_band = |value: u8, before: u8| value == before || value < 4;
            if !in_band(*ft, *ft_in) || !in_band(*cmr, *cmr_in) || (*codec_mode_req && ft != ft_in)
            {
                return Err(format!("{case}: unexpected in-band result"));
            }
            // C never yields AHS_SID_UPDATE, which it turns into AHS_SID_UPDATE_CN, nor
            // the INH blocks, which its detector misses.
            let ahs = [
                AMR_OTHER,
                AHS_SID_UPDATE_CN,
                AHS_SID_FIRST_P1,
                AHS_SID_FIRST_P2,
                AHS_ONSET,
            ];
            if dtx_in.is_some() != dtx.is_some() || dtx.is_some_and(|dtx| !ahs.contains(&dtx)) {
                return Err(format!("{case}: unexpected DTX result"));
            }
            guard(case, data, MAX_FRAME)?;
            let written = if *rc >= 4 { *rc as usize } else { 0 };
            if data[written..].iter().any(|byte| *byte != FILL) {
                return Err(format!("{case}: wrote past the decoded frame"));
            }
            Ok(())
        }
        Record::Detect {
            case,
            in_band,
            input,
            frame,
            n_errors,
            n_bits_total,
            mode_id,
        } => {
            soft_input(case, input, CODED_LEN)?;
            // The harness passes a 228-bit block and zeros; upstream's samples are whole.
            if case != "upstream" && input[BLOCK_LEN..].iter().any(|soft| *soft != 0) {
                return Err(format!("{case}: expected zeros after the block"));
            }
            // Fewer than one in eight of the checked bits may be wrong.
            let unset = if case == "upstream" {
                -1
            } else {
                MODE_ID_SENTINEL
            };
            let consistent = match *frame {
                AMR_OTHER => (*n_errors, *n_bits_total, *mode_id) == (0, 0, -1),
                AHS_SID_UPDATE | AHS_SID_FIRST_P1 | AHS_SID_FIRST_INH | AHS_SID_UPDATE_INH => {
                    *n_bits_total == 212 && *n_errors < 212 / 8 && *mode_id == unset
                }
                AHS_SID_FIRST_P2 | AHS_ONSET => {
                    *n_bits_total == 114 && *n_errors < 114 / 8 && (0..4).contains(mode_id)
                }
                _ => false,
            };
            // A block the harness built is one that C detected, one it damaged, or an INH
            // block, which C misses.
            if !consistent
                || *n_errors < 0
                || (in_band.is_some()
                    && *frame == AMR_OTHER
                    && !case.contains("_errors_")
                    && !case.contains("_erasures_")
                    && !case.contains("_inh_"))
            {
                return Err(format!("{case}: inconsistent detection result"));
            }
            Ok(())
        }
    }
}

/// Check everything but the fingerprint, so corrupted copies reach these checks.
pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut lines = text.lines();
    let metadata = format!(r#"{{"schema":"gsm0503-tch-ahs-v1","libosmocore_commit":"{COMMIT}"}}"#);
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
    records.iter().try_for_each(check)?;
    let count = |matches: &dyn Fn(&Record) -> bool| records.iter().filter(|r| matches(r)).count();
    for frame in AHS_SID_UPDATE..=AHS_SID_UPDATE_INH {
        if frame != AHS_SID_UPDATE_CN
            && count(&|r| matches!(r, Record::Detect { frame: actual, .. } if *actual == frame))
                == 0
        {
            return Err(format!("must record a detection of {frame}"));
        }
    }
    for dtx in [
        AHS_SID_UPDATE_CN,
        AHS_SID_FIRST_P1,
        AHS_SID_FIRST_P2,
        AHS_ONSET,
    ] {
        if count(&|r| matches!(r, Record::Decode { dtx: Some(actual), .. } if *actual == dtx)) == 0
        {
            return Err(format!("must record a decode yielding {dtx}"));
        }
    }
    if count(&|r| matches!(r, Record::DtxSource { .. })) != 51 {
        return Err("unexpected number of DTX sources".to_owned());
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
        swapped.swap(2, 3);
        swapped.join("\n") + "\n"
    };
    for (index, corrupt) in [
        replace("gsm0503-tch-ahs-v1", "gsm0503-tch-ahs-v2"),
        replace(COMMIT, "0000000000000000000000000000000000000000"),
        replace(r#""values":"0 0 0 0"#, r#""values":"1 0 0 0"#),
        replace(r#""values":"127 127"#, r#""values":"-127 127"#),
        replace(r#""case":"upstream""#, r#""case":"replayed""#),
        replace(
            r#""case":"walking_bit_0""#,
            r#""case":"walking_bit_0_source""#,
        ),
        edit_line(r#""kind":"encode""#, r#""rc":0"#, r#""rc":-1"#),
        edit_line(r#""kind":"encode""#, r#""len":12"#, r#""len":13"#),
        edit_line(r#""kind":"encode""#, r#""rc":-1"#, r#""rc":0"#),
        edit_line(r#""kind":"encode""#, "a5a5a5a5\"}", "a5a5a500\"}"),
        edit_line(r#""kind":"encode""#, r#""bursts":"00"#, r#""bursts":"a5"#),
        edit_line(r#""kind":"decode""#, r#""rc":12"#, r#""rc":14"#),
        edit_line(r#""kind":"decode""#, r#""rc":20,"#, r#""rc":19,"#),
        edit_line(r#""kind":"decode""#, r#""dtx":6"#, r#""dtx":5"#),
        edit_line(r#""kind":"decode""#, r#""odd":0"#, r#""odd":2"#),
        edit_line(r#""kind":"decode""#, r#""n_errors":0"#, r#""n_errors":-1"#),
        edit_line(
            r#""kind":"decode""#,
            r#""cmr":238,"dtx":null"#,
            r#""cmr":7,"dtx":null"#,
        ),
        edit_line(r#""kind":"decode""#, r#""dtx":null"#, r#""dtx":0"#),
        edit_line(r#""kind":"decode""#, "a5a5a5a5\"}", "a5a5a500\"}"),
        edit_line(r#""kind":"decode""#, r#""input":"7f"#, r#""input":"80"#),
        edit_line(
            r#""kind":"detect""#,
            r#""n_bits_total":212"#,
            r#""n_bits_total":228"#,
        ),
        edit_line(
            r#""kind":"detect","case":"sid_"#,
            "000000\",\"frame",
            "000001\",\"frame",
        ),
        edit_line(r#""kind":"detect""#, r#""mode_id":99"#, r#""mode_id":-1"#),
        edit_line(r#""kind":"detect""#, r#""in_band":0"#, r#""in_band":7"#),
        replace(
            r#""kind":"dtx_source","frame":5"#,
            r#""kind":"dtx_source","frame":6"#,
        ),
        edit_line(r#""kind":"encode""#, r#""rc":0"#, r#""rc":0,"extra":1"#),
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

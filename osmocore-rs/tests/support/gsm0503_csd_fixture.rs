//! Shared reader for the GSM 05.03 circuit switched data fixture. Checks the shape of the
//! C observations; the expected results come only from the recording.

pub const FINGERPRINT: u64 = 0xc8b6765fe73fb88d;
pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
/// Bytes after each destination, which the harness fills with `FILL`.
pub const GUARD: usize = 4;
pub const FILL: u8 = 0xa5;
pub const BURST_BITS: usize = 116;
pub const BURST_DATA_BITS: usize = 114;
pub const CODED_LEN: usize = 456;
/// The data bits of the 22 bursts a TCH/F9.6-interleaved block spans.
pub const INTERLEAVED_LEN: usize = 22 * BURST_DATA_BITS;
pub const FACCH_BYTES: usize = 23;
/// Blocks in a stream record, block n starting at burst 4n.
pub const STREAM_BLOCKS: usize = 11;
pub const STREAM_LEN: usize = (4 * (STREAM_BLOCKS - 1) + 22) * BURST_BITS;
/// Upstream's `test_csd` encodes three blocks into 30 bursts.
pub const UPSTREAM_LEN: usize = 30 * BURST_BITS;

/// The channels, in file order: C's name, data bits, bursts per block and whether a
/// FACCH on it is FACCH/H.
pub const CHANNELS: [(&str, usize, usize, bool); 6] = [
    ("tch_f144", 290, 22, false),
    ("tch_f96", 240, 22, false),
    ("tch_f48", 120, 22, false),
    ("tch_h48", 240, 22, true),
    ("tch_f24", 72, 8, false),
    ("tch_h24", 144, 22, true),
];

/// Record groups in file order, with their sizes.
pub const SECTIONS: &[(&str, usize)] = &[
    ("interleave", 6),
    ("upstream", 54),
    ("encode_bit", 1106),
    ("encode", 84),
    ("decode", 303),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    pub name: &'static str,
    pub bits: usize,
    pub bursts: usize,
    pub half_rate: bool,
}

impl Channel {
    pub fn window(&self) -> usize {
        self.bursts * BURST_BITS
    }

    fn named(name: &str) -> Result<Self, String> {
        CHANNELS
            .iter()
            .find(|channel| channel.0 == name)
            .map(|&(name, bits, bursts, half_rate)| Self {
                name,
                bits,
                bursts,
                half_rate,
            })
            .ok_or_else(|| format!("unknown channel {name}"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// `gsm0503_tch_f96_interleave()`, or with `inverse` `_deinterleave()`.
    Interleave {
        inverse: bool,
        case: String,
        input: Vec<u8>,
        /// Includes the guard bytes.
        output: Vec<u8>,
    },
    /// Upstream's `test_csd`: three blocks four bursts apart, and with `facch` a FACCH
    /// block of 0x2b at burst 4 after the second.
    UpstreamStream {
        channel: Channel,
        facch: bool,
        bursts: Vec<u8>,
    },
    /// One data bit set, encoded into cleared bursts: the positions that became 1.
    EncodeBit {
        channel: Channel,
        bit: usize,
        rc: i32,
        ones: Vec<usize>,
    },
    /// An encode into bursts that held `before`.
    Encode {
        channel: Channel,
        case: String,
        data: Vec<u8>,
        before: Vec<u8>,
        rc: i32,
        /// Includes the guard bytes.
        bursts: Vec<u8>,
    },
    /// `blocks` blocks of `data`, block n encoded at burst 4n into cleared bursts, with
    /// a FACCH block of `l2` at block `facch_block`, encoded before that data block if
    /// `facch_first` and after it otherwise.
    Stream {
        channel: Channel,
        case: String,
        facch_block: Option<usize>,
        facch_first: bool,
        l2: Vec<u8>,
        data: Vec<u8>,
        bursts: Vec<u8>,
    },
    /// A decode. `n_errors` and `n_bits_total` start as -1.
    Decode {
        channel: Channel,
        case: String,
        input: Vec<i8>,
        rc: i32,
        n_errors: i32,
        n_bits_total: i32,
        /// Includes the guard bytes.
        data: Vec<u8>,
    },
    /// `gsm0503_tch_fr_facch_decode()`, or `_hr_` for a half-rate channel.
    FacchDecode {
        channel: Channel,
        case: String,
        input: Vec<i8>,
        rc: i32,
        n_errors: i32,
        n_bits_total: i32,
        /// Includes the guard bytes.
        l2: Vec<u8>,
    },
}

impl Record {
    fn section(&self) -> &'static str {
        match self {
            Record::Interleave { .. } => "interleave",
            Record::UpstreamStream { .. } => "upstream",
            Record::Decode { case, .. } | Record::FacchDecode { case, .. }
                if case.starts_with("upstream") =>
            {
                "upstream"
            }
            Record::EncodeBit { .. } => "encode_bit",
            Record::Encode { .. } => "encode",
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

/// Splits a flat JSON object into keys and raw values, keeping string quotes and
/// arrays whole.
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
        let end = if value.starts_with('[') {
            value.find(']').ok_or("unterminated array")? + 1
        } else {
            value.find(',').unwrap_or(value.len())
        };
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
        } else if !rest.is_empty() {
            return Err(format!("bad separator {rest}"));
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

fn flag(value: &str) -> Result<bool, String> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(format!("bad flag {value}")),
    }
}

fn list(value: &str) -> Result<Vec<usize>, String> {
    let body = value
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .ok_or_else(|| format!("not a list: {value}"))?;
    if body.is_empty() {
        return Ok(Vec::new());
    }
    body.split(',').map(parsed).collect()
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
    let channel = |index: usize| string(fields[index].1).and_then(Channel::named);
    match fields.first().map(|(_, kind)| *kind) {
        Some(kind @ (r#""interleave""# | r#""deinterleave""#)) => {
            expect(&["kind", "case", "in", "out"])?;
            Ok(Record::Interleave {
                inverse: kind == r#""deinterleave""#,
                case: text(1)?,
                input: bytes(2)?,
                output: bytes(3)?,
            })
        }
        Some(r#""upstream_stream""#) => {
            expect(&["kind", "channel", "facch", "bursts"])?;
            Ok(Record::UpstreamStream {
                channel: channel(1)?,
                facch: flag(value(2))?,
                bursts: bytes(3)?,
            })
        }
        Some(r#""encode_bit""#) => {
            expect(&["kind", "channel", "bit", "rc", "ones"])?;
            Ok(Record::EncodeBit {
                channel: channel(1)?,
                bit: parsed(value(2))?,
                rc: parsed(value(3))?,
                ones: list(value(4))?,
            })
        }
        Some(r#""encode""#) => {
            expect(&["kind", "channel", "case", "data", "before", "rc", "bursts"])?;
            Ok(Record::Encode {
                channel: channel(1)?,
                case: text(2)?,
                data: bytes(3)?,
                before: bytes(4)?,
                rc: parsed(value(5))?,
                bursts: bytes(6)?,
            })
        }
        Some(r#""stream""#) => {
            expect(&[
                "kind",
                "channel",
                "case",
                "blocks",
                "facch_block",
                "facch_first",
                "l2",
                "data",
                "bursts",
            ])?;
            if parsed::<usize>(value(3))? != STREAM_BLOCKS {
                return Err("unexpected stream length".to_owned());
            }
            let facch_block = match parsed::<i32>(value(4))? {
                -1 => None,
                block => Some(usize::try_from(block).map_err(|e| e.to_string())?),
            };
            Ok(Record::Stream {
                channel: channel(1)?,
                case: text(2)?,
                facch_block,
                facch_first: flag(value(5))?,
                l2: bytes(6)?,
                data: bytes(7)?,
                bursts: bytes(8)?,
            })
        }
        Some(kind @ (r#""decode""# | r#""facch_decode""#)) => {
            let last = if kind == r#""decode""# { "data" } else { "l2" };
            expect(&[
                "kind",
                "channel",
                "case",
                "input",
                "rc",
                "n_errors",
                "n_bits_total",
                last,
            ])?;
            let (channel, case, input) = (channel(1)?, text(2)?, soft(bytes(3)?));
            let (rc, n_errors, n_bits_total) =
                (parsed(value(4))?, parsed(value(5))?, parsed(value(6))?);
            Ok(if kind == r#""decode""# {
                Record::Decode {
                    channel,
                    case,
                    input,
                    rc,
                    n_errors,
                    n_bits_total,
                    data: bytes(7)?,
                }
            } else {
                Record::FacchDecode {
                    channel,
                    case,
                    input,
                    rc,
                    n_errors,
                    n_bits_total,
                    l2: bytes(7)?,
                }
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

fn bits(what: &str, bits: &[u8], len: usize) -> Result<(), String> {
    if bits.len() != len || bits.iter().any(|bit| *bit > 1) {
        return Err(format!("{what}: expected {len} unpacked bits"));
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

/// Burst positions a block's coded bits may take: data bits, not stealing flags.
fn data_position(position: usize) -> bool {
    !matches!(position % BURST_BITS, 57 | 58)
}

fn check(record: &Record) -> Result<(), String> {
    match record {
        Record::Interleave {
            inverse,
            case,
            input,
            output,
        } => {
            let (input_len, output_len) = if *inverse {
                (INTERLEAVED_LEN, CODED_LEN)
            } else {
                (CODED_LEN, INTERLEAVED_LEN)
            };
            if input.len() != input_len {
                return Err(format!("{case}: unexpected interleaver input"));
            }
            guard(case, output, output_len)?;
            // Each input byte lands in its own position, the others left as they were.
            let unfilled = |bytes: &[u8]| bytes.iter().filter(|byte| **byte != FILL).count();
            if !*inverse && unfilled(&output[..output_len]) != unfilled(input) {
                return Err(format!("{case}: interleaver wrote other positions"));
            }
            Ok(())
        }
        Record::UpstreamStream {
            channel, bursts, ..
        } => bits(channel.name, bursts, UPSTREAM_LEN).map_err(|e| format!("upstream {e}")),
        Record::EncodeBit {
            channel,
            bit,
            rc,
            ones,
        } => {
            let sorted = ones.windows(2).all(|pair| pair[0] < pair[1]);
            let inside = ones
                .iter()
                .all(|position| *position < channel.window() && data_position(*position));
            if *bit >= channel.bits || *rc != 0 || ones.is_empty() || !sorted || !inside {
                return Err(format!("{}: bad encode_bit {bit}", channel.name));
            }
            Ok(())
        }
        Record::Encode {
            channel,
            case,
            data,
            before,
            rc,
            bursts,
        } => {
            let what = format!("{} {case}", channel.name);
            bits(&what, data, channel.bits)?;
            guard(&what, bursts, channel.window())?;
            if before.len() != channel.window() || *rc != 0 {
                return Err(format!("{what}: unexpected encode"));
            }
            // Writes only data positions, and C's 22-burst encoders only set bits.
            let changed = before
                .iter()
                .zip(bursts)
                .enumerate()
                .filter(|(_, (b, a))| b != a);
            for (position, (before, after)) in changed {
                let flag_write = channel.bursts == 8 && !data_position(position);
                let or = channel.bursts == 22 && *before == 0 && *after == 1;
                let assigned = channel.bursts == 8 && *after <= 1;
                if !(flag_write && *after == 0 || data_position(position) && (or || assigned)) {
                    return Err(format!("{what}: unexpected write at {position}"));
                }
            }
            Ok(())
        }
        Record::Stream {
            channel,
            case,
            facch_block,
            l2,
            data,
            bursts,
            ..
        } => {
            let what = format!("{} {case}", channel.name);
            bits(&what, data, STREAM_BLOCKS * channel.bits)?;
            bits(&what, bursts, STREAM_LEN)?;
            if l2.len() != FACCH_BYTES || facch_block.is_some_and(|block| block >= STREAM_BLOCKS) {
                return Err(format!("{what}: unexpected stream"));
            }
            Ok(())
        }
        Record::Decode {
            channel,
            case,
            input,
            rc,
            n_errors,
            n_bits_total,
            data,
        } => {
            let what = format!("{} {case}", channel.name);
            soft_input(&what, input, channel.window())?;
            if usize::try_from(*rc) != Ok(channel.bits)
                || *n_bits_total != CODED_LEN as i32
                || !(0..=*n_bits_total).contains(n_errors)
            {
                return Err(format!("{what}: inconsistent decode result"));
            }
            guard(&what, data, channel.bits)?;
            bits(&what, &data[..channel.bits], channel.bits)
        }
        Record::FacchDecode {
            channel,
            case,
            input,
            rc,
            n_errors,
            n_bits_total,
            l2,
        } => {
            let what = format!("{} {case}", channel.name);
            let bursts = if channel.half_rate { 6 } else { 8 };
            soft_input(&what, input, bursts * BURST_BITS)?;
            let consistent = match (rc, n_bits_total) {
                (-1, -1) => *n_errors == -1,
                (-1 | 23, 456) => (0..=456).contains(n_errors),
                _ => false,
            };
            if !consistent {
                return Err(format!("{what}: inconsistent FACCH decode result"));
            }
            guard(&what, l2, FACCH_BYTES)?;
            if *rc == -1 && l2[..FACCH_BYTES].iter().any(|byte| *byte != FILL) {
                return Err(format!("{what}: a failed FACCH decode wrote its block"));
            }
            Ok(())
        }
    }
}

/// Check everything but the fingerprint, so corrupted copies reach these checks.
pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut lines = text.lines();
    let metadata = format!(r#"{{"schema":"gsm0503-csd-v1","libosmocore_commit":"{COMMIT}"}}"#);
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
    // Every bit of every channel, in order.
    let mut expected = CHANNELS
        .iter()
        .flat_map(|&(name, bits, ..)| (0..bits).map(move |bit| (name, bit)));
    for record in &records {
        if let Record::EncodeBit { channel, bit, .. } = record
            && expected.next() != Some((channel.name, *bit))
        {
            return Err(format!("{}: encode_bit {bit} out of order", channel.name));
        }
    }
    if expected.next().is_some() {
        return Err("missing encode_bit records".to_owned());
    }
    let count = |matches: &dyn Fn(&Record) -> bool| records.iter().filter(|r| matches(r)).count();
    if count(&|r| matches!(r, Record::UpstreamStream { .. })) != 2 * CHANNELS.len()
        || count(
            &|r| matches!(r, Record::FacchDecode { case, rc: 23, .. } if case == "upstream_facch"),
        ) != CHANNELS.len()
    {
        return Err("unexpected upstream replays".to_owned());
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
        swapped.swap(100, 101);
        swapped.join("\n") + "\n"
    };
    for (index, corrupt) in [
        replace("gsm0503-csd-v1", "gsm0503-csd-v2"),
        replace(COMMIT, "0000000000000000000000000000000000000000"),
        replace(r#""channel":"tch_f144""#, r#""channel":"tch_f145""#),
        replace(
            r#""case":"upstream_block_0""#,
            r#""case":"replayed_block_0""#,
        ),
        edit_line(r#""kind":"interleave""#, "a5a5a5a5\"}", "a5a5a5\"}"),
        edit_line(r#""kind":"encode_bit""#, r#""rc":0"#, r#""rc":-1"#),
        edit_line(r#""kind":"encode_bit""#, r#""ones":["#, r#""ones":[57,"#),
        edit_line(r#""kind":"encode_bit""#, r#""bit":1,"#, r#""bit":2,"#),
        edit_line(r#""kind":"encode_bit""#, r#""ones":["#, r#""ones":[9999,"#),
        edit_line(r#""kind":"encode""#, r#""rc":0"#, r#""rc":1"#),
        edit_line(r#""kind":"encode""#, "a5a5a5a5\"}", "a5a5a500\"}"),
        edit_line(r#""kind":"encode""#, r#""data":"0"#, r#""data":"02"#),
        edit_line(r#""case":"ones""#, r#""bursts":"01"#, r#""bursts":"00"#),
        edit_line(r#""kind":"stream""#, r#""blocks":11"#, r#""blocks":12"#),
        edit_line(
            r#""kind":"stream""#,
            r#""facch_block":5"#,
            r#""facch_block":11"#,
        ),
        edit_line(r#""kind":"stream""#, r#""bursts":"0"#, r#""bursts":"02"#),
        edit_line(
            r#""kind":"upstream_stream""#,
            r#""facch":0"#,
            r#""facch":2"#,
        ),
        edit_line(
            r#""kind":"decode""#,
            r#""n_bits_total":456"#,
            r#""n_bits_total":455"#,
        ),
        edit_line(r#""kind":"decode""#, r#""rc":290"#, r#""rc":289"#),
        edit_line(r#""kind":"decode""#, r#""n_errors":0"#, r#""n_errors":-1"#),
        edit_line(r#""kind":"decode""#, "a5a5a5a5\"}", "a5a5a500\"}"),
        edit_line(r#""kind":"decode""#, r#""input":"7f"#, r#""input":"80"#),
        edit_line(r#""kind":"facch_decode""#, r#""rc":23"#, r#""rc":14"#),
        edit_line(
            r#""kind":"facch_decode""#,
            r#""n_bits_total":456"#,
            r#""n_bits_total":-1"#,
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

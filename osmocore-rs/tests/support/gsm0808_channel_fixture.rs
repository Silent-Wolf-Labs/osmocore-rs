//! Shared fixture reader for the BSSMAP elements that describe a channel: addresses, speech
//! codecs, the Channel Type, AMR configurations, encryption, the Call Identifier and LCLS.
//! Checks the shape of the C observations; the expected results come only from the recording.

pub const FINGERPRINT: u64 = 0x5cc195f7d1f0f62b;
pub const COMMIT: &str = "d2886bf3e648284ec798947b87f70022cf64d643";
/// Record counts in file order. Each kind has one contiguous section.
pub const SECTIONS: &[(&str, usize)] = &[
    ("rate_code", 21),
    ("addr_encode", 30),
    ("addr_decode", 25),
    ("osmux_decode", 4),
    ("codec_encode", 516),
    ("codec_decode", 1537),
    ("codec_list_encode", 63),
    ("codec_list_decode", 24),
    ("channel_encode", 537),
    ("channel_decode", 2682),
    ("channel_name", 40),
    ("speech_map", 256),
    ("amr_modes", 32),
    ("amr_mode_name", 256),
    ("amr_to_cfg", 512),
    ("amr_from_cfg", 519),
    ("encrypt_encode", 517),
    ("encrypt_decode", 268),
    ("kc128_encode", 1),
    ("kc128_decode", 19),
    ("call_id_decode", 7),
    ("lcls_encode", 568),
    ("lcls_decode", 530),
    ("lcls_dump", 18),
    ("gcr_dump", 18),
];
/// Records of upstream's own inputs.
pub const UPSTREAM_COUNT: usize = 14;
/// The byte outputs and message buffers hold before a call.
pub const GUARD: u8 = 0x55;

/// `struct gsm0808_speech_codec`, with its FI, PI, PT and TF flags in that order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Codec {
    pub flags: [bool; 4],
    pub codec_type: u8,
    pub cfg: u16,
}

/// `struct gsm0808_channel_type`. `speech_len` can be one more than `speech` has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channel {
    pub indicator: u8,
    pub rate_type: u8,
    pub speech: Vec<u8>,
    pub speech_len: usize,
    pub transparent: bool,
    pub data_rate: u8,
    pub allowed: Option<u8>,
    /// Without allowed rates, C's encoder ignores it.
    pub asymmetry: Option<u32>,
}

/// `struct osmo_lcls`, with the five octets of the network ID's array.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lcls {
    pub config: u32,
    pub control: u32,
    pub correlation_needed: bool,
    pub gcr_available: bool,
    pub net_len: u8,
    pub net: [u8; 5],
    pub node: u16,
    pub call_reference: [u8; 5],
}

/// An address of 4 or 16 octets, or none, and a port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub octets: Vec<u8>,
    pub port: u16,
}

/// What an encoder returned and appended. Octets it left unset are `GUARD`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Encoded {
    pub rc: i32,
    pub out: Vec<u8>,
}

/// `kept` means that a decoder left its output alone, rather than clearing it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// A `GSM0808_DATA_RATE_*` constant.
    RateCode {
        table: String,
        rate: String,
        code: u8,
    },
    /// `gsm0808_enc_aoip_trasp_addr` with room for this many octets.
    AddrEncode {
        addr: Address,
        room: usize,
        encoded: Encoded,
    },
    /// `gsm0808_dec_aoip_trasp_addr`.
    AddrDecode {
        input: Vec<u8>,
        rc: i32,
        kept: bool,
        addr: Address,
    },
    /// `gsm0808_dec_osmux_cid`.
    OsmuxDecode { input: Vec<u8>, rc: i32, cid: u8 },
    /// `gsm0808_enc_speech_codec2`.
    CodecEncode { codec: Codec, encoded: Encoded },
    /// `gsm0808_dec_speech_codec`. The codec is missing if it was kept.
    CodecDecode {
        input: Vec<u8>,
        rc: i32,
        codec: Option<Codec>,
    },
    /// `gsm0808_enc_speech_codec_list2`.
    CodecListEncode {
        codecs: Vec<Codec>,
        encoded: Encoded,
    },
    /// `gsm0808_dec_speech_codec_list`.
    CodecListDecode {
        input: Vec<u8>,
        rc: i32,
        codecs: Vec<Codec>,
    },
    /// `gsm0808_enc_channel_type`.
    ChannelEncode { channel: Channel, encoded: Encoded },
    /// `gsm0808_dec_channel_type`.
    ChannelDecode {
        input: Vec<u8>,
        rc: i32,
        kept: bool,
        channel: Channel,
    },
    /// `gsm0808_channel_type_name`.
    ChannelName { channel: Channel, text: String },
    /// `gsm0808_chan_type_to_speech_codec` and `gsm0808_speech_codec_from_chan_type`.
    SpeechMap {
        value: u8,
        codec_type: i32,
        rc: i32,
        codec: Codec,
    },
    /// An entry of `gsm0808_amr_modes_from_cfg`.
    AmrModes {
        full_rate: bool,
        number: u8,
        modes: u8,
    },
    /// `gsm0808_amr_mode_name`.
    AmrModeName { value: u8, text: String },
    /// `gsm0808_sc_cfg_from_gsm48_mr_cfg`.
    AmrToCfg {
        modes: u8,
        full_rate: bool,
        cfg: u16,
    },
    /// `gsm48_mr_cfg_from_gsm0808_sc_cfg`, with the octets of its struct.
    AmrFromCfg { cfg: u16, rc: i32, octets: [u8; 2] },
    /// `gsm0808_enc_encrypt_info`.
    EncryptEncode {
        algorithms: Vec<u8>,
        key: Vec<u8>,
        encoded: Encoded,
    },
    /// `gsm0808_dec_encrypt_info`, with the first 8 octets of the key.
    EncryptDecode {
        input: Vec<u8>,
        rc: i32,
        kept: bool,
        algorithms: Vec<u8>,
        key_len: usize,
        key: [u8; 8],
    },
    /// `gsm0808_enc_kc128`.
    Kc128Encode { key: [u8; 16], encoded: Encoded },
    /// `gsm0808_dec_kc128`.
    Kc128Decode {
        input: Vec<u8>,
        rc: i32,
        key: [u8; 16],
    },
    /// `gsm0808_dec_call_id`.
    CallIdDecode {
        input: Vec<u8>,
        rc: i32,
        call_id: u32,
    },
    /// `gsm0808_enc_lcls`.
    LclsEncode { lcls: Lcls, encoded: Encoded },
    /// `gsm0808_dec_lcls`, with the values of the elements present.
    LclsDecode {
        gcr: Option<Vec<u8>>,
        config: Option<Vec<u8>>,
        control: Option<Vec<u8>>,
        not_needed: Option<Vec<u8>>,
        rc: i32,
        lcls: Lcls,
    },
    /// `osmo_lcls_dump`, what `osmo_lcls_dump_buf` wrote and returned, and what
    /// `osmo_lcls_dump_c` returned. The static buffer held another dump before each.
    LclsDump {
        lcls: Lcls,
        text: String,
        buf: String,
        buf_returned: String,
        c_returned: String,
    },
    /// `osmo_gcr_dump`, and what `osmo_gcr_dump_buf` wrote and returned.
    GcrDump {
        lcls: Lcls,
        text: String,
        buf: String,
        buf_returned: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// Whether the input is one of upstream's tests, rather than of the harness's sweeps.
    pub upstream: bool,
    pub body: Body,
}

impl Record {
    fn kind(&self) -> &'static str {
        match self.body {
            Body::RateCode { .. } => "rate_code",
            Body::AddrEncode { .. } => "addr_encode",
            Body::AddrDecode { .. } => "addr_decode",
            Body::OsmuxDecode { .. } => "osmux_decode",
            Body::CodecEncode { .. } => "codec_encode",
            Body::CodecDecode { .. } => "codec_decode",
            Body::CodecListEncode { .. } => "codec_list_encode",
            Body::CodecListDecode { .. } => "codec_list_decode",
            Body::ChannelEncode { .. } => "channel_encode",
            Body::ChannelDecode { .. } => "channel_decode",
            Body::ChannelName { .. } => "channel_name",
            Body::SpeechMap { .. } => "speech_map",
            Body::AmrModes { .. } => "amr_modes",
            Body::AmrModeName { .. } => "amr_mode_name",
            Body::AmrToCfg { .. } => "amr_to_cfg",
            Body::AmrFromCfg { .. } => "amr_from_cfg",
            Body::EncryptEncode { .. } => "encrypt_encode",
            Body::EncryptDecode { .. } => "encrypt_decode",
            Body::Kc128Encode { .. } => "kc128_encode",
            Body::Kc128Decode { .. } => "kc128_decode",
            Body::CallIdDecode { .. } => "call_id_decode",
            Body::LclsEncode { .. } => "lcls_encode",
            Body::LclsDecode { .. } => "lcls_decode",
            Body::LclsDump { .. } => "lcls_dump",
            Body::GcrDump { .. } => "gcr_dump",
        }
    }
}

fn fingerprint(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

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

fn parsed<T: std::str::FromStr + ToString>(value: &str) -> Result<T, String> {
    let number: T = value.parse().map_err(|_| format!("bad number {value}"))?;
    if number.to_string() == value {
        Ok(number)
    } else {
        Err(format!("non-canonical number {value}"))
    }
}

fn quoted(value: &str) -> Result<&str, String> {
    value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .ok_or_else(|| format!("not a string {value}"))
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

/// Takes fields in order, each of which must have the expected key.
struct Cursor<'a, 'b> {
    fields: &'b [(&'a str, &'a str)],
}

impl<'a> Cursor<'a, '_> {
    fn raw(&mut self, key: &str) -> Result<&'a str, String> {
        match self.fields.split_first() {
            Some(((actual, value), rest)) if *actual == key => {
                self.fields = rest;
                Ok(value)
            }
            Some(((actual, _), _)) => Err(format!("expected key {key}, got {actual}")),
            None => Err(format!("missing key {key}")),
        }
    }

    fn number<T: std::str::FromStr + ToString>(&mut self, key: &str) -> Result<T, String> {
        parsed(self.raw(key)?)
    }

    fn flag(&mut self, key: &str) -> Result<bool, String> {
        match self.raw(key)? {
            "0" => Ok(false),
            "1" => Ok(true),
            other => Err(format!("bad flag {other}")),
        }
    }

    fn string(&mut self, key: &str) -> Result<&'a str, String> {
        quoted(self.raw(key)?)
    }

    fn hex(&mut self, key: &str) -> Result<Vec<u8>, String> {
        hex_digits(self.string(key)?)
    }

    fn text(&mut self, key: &str) -> Result<String, String> {
        String::from_utf8(self.hex(key)?).map_err(|_| format!("{key} isn't text"))
    }

    fn array<const N: usize>(&mut self, key: &str) -> Result<[u8; N], String> {
        <[u8; N]>::try_from(self.hex(key)?).map_err(|_| format!("{key} isn't {N} octets"))
    }

    /// An element's value, or `-` without the element.
    fn value(&mut self, key: &str) -> Result<Option<Vec<u8>>, String> {
        match self.string(key)? {
            "-" => Ok(None),
            hex => hex_digits(hex).map(Some),
        }
    }

    fn encoded(&mut self) -> Result<Encoded, String> {
        Ok(Encoded {
            rc: self.number("rc")?,
            out: self.hex("out")?,
        })
    }

    fn address(&mut self) -> Result<Address, String> {
        Ok(Address {
            octets: self.hex("addr")?,
            port: self.number("port")?,
        })
    }

    fn codecs(&mut self) -> Result<Vec<Codec>, String> {
        let codec = |text: &str| {
            let values: Vec<u16> = text.split('.').map(parsed).collect::<Result<_, _>>()?;
            let &[fi, pi, pt, tf, codec_type, cfg] = values.as_slice() else {
                return Err(format!("bad codec {text}"));
            };
            if [fi, pi, pt, tf].iter().any(|flag| *flag > 1) || codec_type > 0xff {
                return Err(format!("bad codec {text}"));
            }
            Ok(Codec {
                flags: [fi, pi, pt, tf].map(|flag| flag == 1),
                codec_type: codec_type as u8,
                cfg,
            })
        };
        self.string("codecs")?
            .split_terminator(' ')
            .map(codec)
            .collect()
    }

    fn codec(&mut self) -> Result<Codec, String> {
        match self.codecs()?.as_slice() {
            [codec] => Ok(*codec),
            codecs => Err(format!("{} codecs, not one", codecs.len())),
        }
    }

    fn channel(&mut self) -> Result<Channel, String> {
        Ok(Channel {
            indicator: self.number("indicator")?,
            rate_type: self.number("rate_type")?,
            speech: self.hex("speech")?,
            speech_len: self.number("speech_len")?,
            transparent: self.flag("transparent")?,
            data_rate: self.number("data_rate")?,
            allowed: {
                let set = self.flag("allowed_set")?;
                set.then_some(self.number("allowed")?)
            },
            asymmetry: {
                let set = self.flag("asym_set")?;
                set.then_some(self.number("asym")?)
            },
        })
    }

    fn lcls(&mut self) -> Result<Lcls, String> {
        Ok(Lcls {
            config: self.number("config")?,
            control: self.number("control")?,
            correlation_needed: self.flag("needed")?,
            gcr_available: self.flag("gcr")?,
            net_len: self.number("net_len")?,
            net: self.array("net")?,
            node: self.number("node")?,
            call_reference: self.array("cr")?,
        })
    }

    fn end(&self) -> Result<(), String> {
        match self.fields.first() {
            None => Ok(()),
            Some((key, _)) => Err(format!("unexpected key {key}")),
        }
    }
}

fn record(line: &str) -> Result<Record, String> {
    let fields = fields(line)?;
    let mut c = Cursor { fields: &fields };
    let kind = c.string("kind")?;
    let upstream = match c.string("source")? {
        "sweep" => false,
        "upstream" => true,
        other => return Err(format!("bad source {other}")),
    };
    let body = match kind {
        "rate_code" => Body::RateCode {
            table: c.string("table")?.to_owned(),
            rate: c.string("rate")?.to_owned(),
            code: c.number("code")?,
        },
        "addr_encode" => Body::AddrEncode {
            addr: c.address()?,
            room: c.number("room")?,
            encoded: c.encoded()?,
        },
        "addr_decode" => Body::AddrDecode {
            input: c.hex("input")?,
            rc: c.number("rc")?,
            kept: c.flag("kept")?,
            addr: c.address()?,
        },
        "osmux_decode" => Body::OsmuxDecode {
            input: c.hex("input")?,
            rc: c.number("rc")?,
            cid: c.number("cid")?,
        },
        "codec_encode" => Body::CodecEncode {
            codec: c.codec()?,
            encoded: c.encoded()?,
        },
        "codec_decode" => {
            let input = c.hex("input")?;
            let rc = c.number("rc")?;
            let kept = c.flag("kept")?;
            let codecs = c.codecs()?;
            if codecs.len() != usize::from(!kept) {
                return Err("a codec is either kept or written".to_owned());
            }
            Body::CodecDecode {
                input,
                rc,
                codec: codecs.first().copied(),
            }
        }
        "codec_list_encode" => Body::CodecListEncode {
            codecs: c.codecs()?,
            encoded: c.encoded()?,
        },
        "codec_list_decode" => Body::CodecListDecode {
            input: c.hex("input")?,
            rc: c.number("rc")?,
            codecs: c.codecs()?,
        },
        "channel_encode" => Body::ChannelEncode {
            channel: c.channel()?,
            encoded: c.encoded()?,
        },
        "channel_decode" => Body::ChannelDecode {
            input: c.hex("input")?,
            rc: c.number("rc")?,
            kept: c.flag("kept")?,
            channel: c.channel()?,
        },
        "channel_name" => Body::ChannelName {
            channel: c.channel()?,
            text: c.text("text")?,
        },
        "speech_map" => Body::SpeechMap {
            value: c.number("value")?,
            codec_type: c.number("type")?,
            rc: c.number("rc")?,
            codec: c.codec()?,
        },
        "amr_modes" => Body::AmrModes {
            full_rate: c.flag("full_rate")?,
            number: c.number("number")?,
            modes: c.number("modes")?,
        },
        "amr_mode_name" => Body::AmrModeName {
            value: c.number("value")?,
            text: c.text("text")?,
        },
        "amr_to_cfg" => Body::AmrToCfg {
            modes: c.number("modes")?,
            full_rate: c.flag("full_rate")?,
            cfg: c.number("cfg")?,
        },
        "amr_from_cfg" => Body::AmrFromCfg {
            cfg: c.number("cfg")?,
            rc: c.number("rc")?,
            octets: c.array("octets")?,
        },
        "encrypt_encode" => Body::EncryptEncode {
            algorithms: c.hex("algorithms")?,
            key: c.hex("key")?,
            encoded: c.encoded()?,
        },
        "encrypt_decode" => Body::EncryptDecode {
            input: c.hex("input")?,
            rc: c.number("rc")?,
            kept: c.flag("kept")?,
            algorithms: c.hex("algorithms")?,
            key_len: c.number("key_len")?,
            key: c.array("key")?,
        },
        "kc128_encode" => Body::Kc128Encode {
            key: c.array("key")?,
            encoded: c.encoded()?,
        },
        "kc128_decode" => Body::Kc128Decode {
            input: c.hex("input")?,
            rc: c.number("rc")?,
            key: c.array("key")?,
        },
        "call_id_decode" => Body::CallIdDecode {
            input: c.hex("input")?,
            rc: c.number("rc")?,
            call_id: c.number("call_id")?,
        },
        "lcls_encode" => Body::LclsEncode {
            lcls: c.lcls()?,
            encoded: c.encoded()?,
        },
        "lcls_decode" => Body::LclsDecode {
            gcr: c.value("in_gcr")?,
            config: c.value("in_config")?,
            control: c.value("in_control")?,
            not_needed: c.value("in_not_needed")?,
            rc: c.number("rc")?,
            lcls: c.lcls()?,
        },
        "lcls_dump" => Body::LclsDump {
            lcls: c.lcls()?,
            text: c.text("text")?,
            buf: c.text("buf")?,
            buf_returned: c.text("buf_returned")?,
            c_returned: c.text("c_returned")?,
        },
        "gcr_dump" => Body::GcrDump {
            lcls: c.lcls()?,
            text: c.text("text")?,
            buf: c.text("buf")?,
            buf_returned: c.text("buf_returned")?,
        },
        other => return Err(format!("unknown kind {other}")),
    };
    c.end()?;
    Ok(Record { upstream, body })
}

/// Whether an encoder appended what it returned, one element with its length, or failed.
fn element(tag: u8, encoded: &Encoded) -> bool {
    let Encoded { rc, out } = encoded;
    match rc {
        -75 | -22 => out.len() >= 2 && out[0] == tag && out[1] == GUARD,
        rc => {
            *rc >= 2
                && out.len() == *rc as usize
                && out[0] == tag
                && usize::from(out[1]) == out.len() - 2
        }
    }
}

/// Whether a decoder read no more than its input, or failed with one of these.
fn decoded(input: &[u8], rc: i32, failures: &[i32]) -> bool {
    failures.contains(&rc) || usize::try_from(rc).is_ok_and(|rc| rc <= input.len())
}

fn check(record: &Record) -> Result<(), String> {
    let consistent = match &record.body {
        Body::RateCode { table, code, .. } => {
            ["transparent", "non_transparent", "allowed"].contains(&table.as_str()) && *code < 0x80
        }
        Body::AddrEncode {
            addr,
            room,
            encoded,
        } => {
            let len = addr.octets.len() + 4;
            if *room < len {
                *encoded
                    == Encoded {
                        rc: 0,
                        out: Vec::new(),
                    }
            } else {
                element(0x7c, encoded) && encoded.out.len() == len
            }
        }
        Body::AddrDecode {
            input,
            rc,
            kept,
            addr,
        } => {
            decoded(input, *rc, &[-22])
                && *kept == input.is_empty()
                && addr.octets.len() == usize::try_from(*rc).map_or(0, |rc| rc - 2)
        }
        Body::OsmuxDecode { input, rc, cid } => {
            decoded(input, *rc, &[-22]) && (*rc == 1 || *cid == GUARD)
        }
        Body::CodecEncode { encoded, .. } => element(0x7e, encoded),
        Body::CodecDecode { input, rc, codec } => {
            decoded(input, *rc, &[-22]) && *rc != 0 && (codec.is_some() || *rc == -22)
        }
        Body::CodecListEncode { encoded, .. } => element(0x7d, encoded),
        Body::CodecListDecode { input, rc, codecs } => {
            decoded(input, *rc, &[-22]) && (*rc > 0) != codecs.is_empty()
        }
        Body::ChannelEncode { channel, encoded } => {
            element(0x0b, encoded) && channel.speech_len == channel.speech.len()
        }
        Body::ChannelDecode {
            input,
            rc,
            kept,
            channel,
        } => {
            decoded(input, *rc, &[-22, -75, -95])
                && (!kept || *rc == -22)
                && channel.speech.len() == channel.speech_len.min(9)
                && channel.speech_len <= 10
        }
        Body::ChannelName { text, .. } | Body::AmrModeName { text, .. } => !text.is_empty(),
        Body::SpeechMap {
            codec_type,
            rc,
            codec,
            ..
        } => match rc {
            0 => *codec_type == i32::from(codec.codec_type),
            rc => *rc == -22 && *codec_type == -22,
        },
        Body::AmrModes { number, .. } => *number < 16,
        Body::AmrToCfg { .. } => true,
        Body::AmrFromCfg { rc, octets, .. } => [-22, 0].contains(rc) && octets[0] == 0x28,
        Body::EncryptEncode { encoded, .. } => element(0x0a, encoded),
        Body::EncryptDecode {
            input,
            rc,
            kept,
            key_len,
            ..
        } => decoded(input, *rc, &[-22]) && (!kept || *rc == -22) && *key_len < 255,
        Body::Kc128Encode { key, encoded } => {
            encoded.rc == 17 && encoded.out[0] == 0x83 && encoded.out[1..] == *key
        }
        Body::Kc128Decode { input, rc, key } => {
            decoded(input, *rc, &[-22]) && (*rc == 16 || *key == [GUARD; 16])
        }
        Body::CallIdDecode { input, rc, call_id } => {
            decoded(input, *rc, &[-22]) && (*rc == 4 || *call_id == 0x5555_5555)
        }
        Body::LclsEncode { encoded, .. } => {
            encoded.rc >= 0 && encoded.out.len() >= encoded.rc as usize
        }
        Body::LclsDecode { rc, lcls, .. } => {
            ([-22, -2].contains(rc) || *rc >= 15) && lcls.gcr_available == (*rc > 0)
        }
        Body::LclsDump {
            text,
            buf,
            buf_returned,
            c_returned,
            ..
        } => text == buf && buf_returned == c_returned,
        Body::GcrDump {
            lcls, text, buf, ..
        } => buf == if lcls.gcr_available { text } else { "" },
    };
    if consistent {
        Ok(())
    } else {
        Err(format!("inconsistent record {record:?}"))
    }
}

pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let mut lines = text.lines();
    let metadata = format!(r#"{{"schema":"gsm0808_channel-v1","libosmocore_commit":"{COMMIT}"}}"#);
    if lines.next() != Some(metadata.as_str()) {
        return Err("metadata must name the schema and pinned revision".to_owned());
    }
    let records = lines.map(record).collect::<Result<Vec<_>, _>>()?;
    let mut remaining = records.as_slice();
    for (kind, count) in SECTIONS {
        if remaining.len() < *count || remaining[..*count].iter().any(|r| r.kind() != *kind) {
            return Err(format!("expected {count} {kind} records here"));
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
    let upstream = records.iter().filter(|record| record.upstream).count();
    if upstream != UPSTREAM_COUNT {
        return Err(format!(
            "expected {UPSTREAM_COUNT} upstream records, found {upstream}"
        ));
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
    for corrupt in [
        replace("gsm0808_channel-v1", "gsm0808_channel-v2"),
        replace(COMMIT, "0000000000000000000000000000000000000000"),
        replace(r#""kind":"rate_code""#, r#""kind":"addr_encode""#),
        replace(r#""kind":"amr_modes""#, r#""kind":"other""#),
        replace(r#""source":"upstream""#, r#""source":"sweep""#),
        replace(r#""table":"allowed""#, r#""table":"other""#),
        replace(r#""code":20}"#, r#""code":020}"#),
        replace(r#""room":7,"rc":0"#, r#""room":8,"rc":0"#),
        replace(r#""rc":-22,"kept":1,"addr""#, r#""rc":-22,"kept":0,"addr""#),
        replace(r#""rc":-22,"cid":85"#, r#""rc":-22,"cid":84"#),
        replace(r#""codecs":"1.0.0.0.0.0""#, r#""codecs":"2.0.0.0.0.0""#),
        replace(r#""codecs":"1.0.0.0.0.0""#, r#""codecs":"1.0.0.0.0""#),
        replace(r#""rc":3,"out":"7e0180""#, r#""rc":3,"out":"7e0280""#),
        replace(r#""rc":-22,"out":"7e55"#, r#""rc":-22,"out":"7e00"#),
        replace(r#""rc":-75,"out":"#, r#""rc":-74,"out":"#),
        replace(r#""speech_len":10"#, r#""speech_len":11"#),
        replace(r#""type":0,"rc":0"#, r#""type":1,"rc":0"#),
        replace(r#""number":15"#, r#""number":16"#),
        replace(r#""octets":"28"#, r#""octets":"29"#),
        replace(
            r#""rc":-22,"call_id":1431655765"#,
            r#""rc":-22,"call_id":0"#,
        ),
        replace(r#""gcr":0"#, r#""gcr":2"#),
        replace(r#""net":"f1f2f3f4f5""#, r#""net":"f1f2f3f4""#),
        replace(r#""buf":"4c43"#, r#""buf":"4c44"#),
        truncated,
        extended,
    ] {
        assert!(parse(&corrupt).is_err(), "corruption was accepted");
    }
}

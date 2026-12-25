// SPDX-License-Identifier: GPL-3.0-or-later

//! The octet-aligned RTP payload of RFC 4867 for one AMR frame: a payload header with the
//! codec mode request, one table of contents entry, then the frame.

use super::{AmrFrame, AmrFrameType, AmrMode, AmrSidFrame};

/// Bytes before the frame: the payload header and the table of contents entry.
pub const AMR_RTP_HEADER_BYTES: usize = 2;

/// A codec mode request (CMR), the 4-bit field of RFC 4867 4.3.1: a mode for the far end
/// to encode with, 15 for no request, or a value reserved for future use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AmrCmr(u8);

impl AmrCmr {
    /// No mode request.
    pub const NONE: Self = Self(15);

    /// The CMR `value`, or `None` above 15.
    pub const fn new(value: u8) -> Option<Self> {
        if value <= 15 { Some(Self(value)) } else { None }
    }

    /// A request for `mode`.
    pub const fn request(mode: AmrMode) -> Self {
        Self(mode.index())
    }

    /// The field's value, 0 to 15.
    pub const fn get(self) -> u8 {
        self.0
    }

    /// The requested mode, or `None` for no request or a reserved value.
    pub const fn mode(self) -> Option<AmrMode> {
        AmrMode::from_index(self.0)
    }
}

/// The frame an RTP payload carries. RFC 4867 4.3.2 leaves out the EFR comfort noise
/// frame types, so they have no variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmrRtpPayload {
    /// A speech frame.
    Speech(AmrFrame),
    /// A comfort noise frame.
    Sid(AmrSidFrame),
    /// No data, frame type 15.
    NoData,
}

impl AmrRtpPayload {
    /// The frame type.
    pub fn frame_type(&self) -> AmrFrameType {
        match self {
            Self::Speech(frame) => AmrFrameType::Speech(frame.mode()),
            Self::Sid(_) => AmrFrameType::Sid,
            Self::NoData => AmrFrameType::NoData,
        }
    }

    /// The frame's bytes, none for no data.
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Speech(frame) => frame.as_bytes(),
            Self::Sid(frame) => frame.as_bytes(),
            Self::NoData => &[],
        }
    }
}

/// One AMR frame in an octet-aligned RTP payload, without interleaving or frame CRCs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AmrRtpFrame {
    /// The codec mode request.
    pub cmr: AmrCmr,
    /// The Q bit: `false` marks a severely damaged frame.
    pub good: bool,
    /// The frame.
    pub payload: AmrRtpPayload,
}

impl AmrRtpFrame {
    /// The payload's length in bytes.
    pub fn len(&self) -> usize {
        AMR_RTP_HEADER_BYTES + self.payload.as_bytes().len()
    }

    /// Whether the payload is empty, which it never is: the header is always there.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// The RTP payload: the CMR with its four reserved bits clear, a table of contents
    /// entry with F and the padding bits clear, then the frame.
    pub fn encode(&self) -> Vec<u8> {
        let toc = self.payload.frame_type().index() << 3 | u8::from(self.good) << 2;
        let mut payload = vec![self.cmr.get() << 4, toc];
        payload.extend_from_slice(self.payload.as_bytes());
        payload
    }
}

/// Why an RTP payload can't be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AmrRtpError {
    /// The payload is shorter than its header and frame.
    TooShort {
        /// The bytes the header and frame need.
        needed: usize,
        /// The bytes given.
        actual: usize,
    },
    /// The F bit announces more frames; only single-frame payloads are supported.
    Compound,
    /// A frame type that RFC 4867 4.3.2 says to discard the packet for: 9 to 14.
    FrameType(u8),
}

impl std::fmt::Display for AmrRtpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooShort { needed, actual } => {
                write!(f, "AMR RTP payload of {actual} bytes needs {needed}")
            }
            Self::Compound => write!(f, "compound AMR RTP payloads aren't supported"),
            Self::FrameType(ft) => write!(f, "AMR RTP payload with frame type {ft}"),
        }
    }
}

impl std::error::Error for AmrRtpError {}

/// Decodes an octet-aligned RTP payload with one frame (RFC 4867 4.4). The reserved
/// bits of the header and the frame's padding bits are ignored, and so are bytes after
/// the frame.
pub fn amr_rtp_decode(payload: &[u8]) -> Result<AmrRtpFrame, AmrRtpError> {
    let too_short = |needed| AmrRtpError::TooShort {
        needed,
        actual: payload.len(),
    };
    let [cmr, toc, data @ ..] = payload else {
        return Err(too_short(AMR_RTP_HEADER_BYTES));
    };
    if toc & 0x80 != 0 {
        return Err(AmrRtpError::Compound);
    }
    let ft = (toc >> 3) & 0x0f;
    let frame_type = match AmrFrameType::from_index(ft) {
        Some(frame_type @ (AmrFrameType::Speech(_) | AmrFrameType::Sid | AmrFrameType::NoData)) => {
            frame_type
        }
        _ => return Err(AmrRtpError::FrameType(ft)),
    };
    let bytes = frame_type.core_bits().unwrap_or(0).div_ceil(8);
    let data = data
        .get(..bytes)
        .ok_or_else(|| too_short(AMR_RTP_HEADER_BYTES + bytes))?;
    let payload = match frame_type {
        AmrFrameType::Speech(mode) => {
            AmrRtpPayload::Speech(AmrFrame::new(mode, data).expect("the mode's length"))
        }
        AmrFrameType::Sid => AmrRtpPayload::Sid(AmrSidFrame::from_bytes(
            data.try_into().expect("AMR_SID_BYTES"),
        )),
        _ => AmrRtpPayload::NoData,
    };
    Ok(AmrRtpFrame {
        cmr: AmrCmr(cmr >> 4),
        good: toc & 0x04 != 0,
        payload,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_and_unsupported_payloads_are_rejected() {
        assert_eq!(
            amr_rtp_decode(&[0x70]),
            Err(AmrRtpError::TooShort {
                needed: 2,
                actual: 1
            })
        );
        assert_eq!(amr_rtp_decode(&[0x70, 0xbc]), Err(AmrRtpError::Compound));
        for ft in 9..=14 {
            assert_eq!(
                amr_rtp_decode(&[0xf0, ft << 3]),
                Err(AmrRtpError::FrameType(ft))
            );
        }
        assert_eq!(
            amr_rtp_decode(&[0x70, 0x3c, 0, 0]),
            Err(AmrRtpError::TooShort {
                needed: 33,
                actual: 4
            })
        );
    }

    #[test]
    fn no_data_round_trips() {
        let frame = AmrRtpFrame {
            cmr: AmrCmr::NONE,
            good: true,
            payload: AmrRtpPayload::NoData,
        };
        assert_eq!(frame.encode(), [0xf0, 0x7c]);
        assert_eq!(amr_rtp_decode(&frame.encode()), Ok(frame));
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later

//! AMR frames, codec sets and in-band data shared by TCH/AFS and TCH/AHS.

pub(super) use crate::codec::AMR_SID_PARAMETER_BITS;
pub use crate::codec::{AMR_MAX_BYTES, AMR_SID_BYTES, AmrFrame, AmrMode, AmrSidFrame};

/// AMR in-band data: an index into the active codec set, CODEC_MODE_1 to CODEC_MODE_4 of
/// 3GPP TS 45.009. It is sent as a codec mode indication (CMI) of the mode in use, or as
/// a codec mode command or request (CMC or CMR) for the other direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AmrCodecId(u8);

impl AmrCodecId {
    /// Every id, CODEC_MODE_1 first.
    pub const ALL: [Self; 4] = [Self(0), Self(1), Self(2), Self(3)];

    /// The id `index`, or `None` above 3.
    pub const fn new(index: u8) -> Option<Self> {
        if index < 4 { Some(Self(index)) } else { None }
    }

    /// The index, 0 to 3.
    pub const fn get(self) -> u8 {
        self.0
    }
}

/// The active codec set (ACS): one to four AMR modes, indexed by [`AmrCodecId`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AmrCodecSet {
    modes: [AmrMode; 4],
    len: u8,
}

impl AmrCodecSet {
    /// A codec set of `modes`, or `None` unless there are one to four. 3GPP TS 45.009
    /// lists them slowest first, but the order isn't checked.
    pub fn new(modes: &[AmrMode]) -> Option<Self> {
        if modes.is_empty() || modes.len() > 4 {
            return None;
        }
        let mut set = [AmrMode::Mr475; 4];
        set[..modes.len()].copy_from_slice(modes);
        Some(Self {
            modes: set,
            len: modes.len() as u8,
        })
    }

    /// The mode that `id` selects, or `None` if the set has fewer modes.
    pub fn get(&self, id: AmrCodecId) -> Option<AmrMode> {
        self.modes().get(usize::from(id.get())).copied()
    }

    /// The modes, in order.
    pub fn modes(&self) -> &[AmrMode] {
        &self.modes[..usize::from(self.len)]
    }
}

/// Which in-band data a speech or SID_FIRST block carries. They alternate from block to
/// block, in a phase fixed to the 26-multiframe (3GPP TS 45.009 clause 3.2.1.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmrInBandPhase {
    /// The block carries a codec mode indication, which gives its own mode.
    Indication,
    /// The block carries a codec mode command or request; its mode is the last one
    /// indicated.
    Request,
}

/// The 16-bit in-band code words of SID, RATSCCH and ONSET frames, ic(0) first: 3GPP TS
/// 45.003 clauses 3.9 and 3.10, whose tables list ic(15) first.
pub(super) const IN_BAND_16: [[u8; 16]; 4] = [
    [1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 0, 0, 1, 0, 1, 0],
    [0, 0, 0, 1, 1, 1, 0, 1, 0, 1, 1, 1, 1, 1, 0, 0],
    [1, 1, 0, 0, 0, 1, 1, 0, 0, 0, 0, 1, 0, 0, 0, 1],
    [0, 0, 1, 0, 1, 0, 1, 1, 1, 0, 1, 0, 0, 1, 1, 1],
];

/// The id whose code word is nearest to `soft`: the largest correlation, the first on a
/// tie. Unknown soft bits of 0 count for nothing.
pub(super) fn nearest_id<const N: usize>(
    codes: &[[u8; N]; 4],
    soft: impl Fn(usize) -> i8,
) -> AmrCodecId {
    let correlation = |code: &[u8; N]| -> i32 {
        code.iter()
            .enumerate()
            .map(|(index, bit)| {
                let value = i32::from(soft(index));
                if *bit == 0 { value } else { -value }
            })
            .sum()
    };
    let mut best = 0;
    for id in 1..4 {
        if correlation(&codes[id]) > correlation(&codes[best]) {
            best = id;
        }
    }
    AmrCodecId::ALL[best]
}

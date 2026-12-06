// SPDX-License-Identifier: GPL-3.0-or-later

//! AMR DTX frame types and their detection in TCH/AFS blocks.

use super::amr::{AmrCodecId, IN_BAND_16, nearest_id};
use super::tch_fr::TCH_FR_CODED_BITS;

/// The kind of an AMR block during discontinuous transmission (DTX), C's
/// `enum gsm0503_amr_dtx_frames`. The values match C's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum AmrDtxFrame {
    /// Speech or anything else that isn't a DTX block.
    Other = 0,
    /// TCH/AFS SID_FIRST: speech ends and comfort noise starts.
    AfsSidFirst = 1,
    /// The window of a TCH/AFS SID_UPDATE that holds its identification marker.
    AfsSidUpdate = 2,
    /// The window of a TCH/AFS SID_UPDATE that holds its comfort noise, the one after
    /// [`Self::AfsSidUpdate`].
    AfsSidUpdateCn = 3,
    /// TCH/AFS ONSET: speech starts again in the next block.
    AfsOnset = 4,
    /// The window of a TCH/AHS SID_UPDATE that holds its identification marker.
    AhsSidUpdate = 5,
    /// The window of a TCH/AHS SID_UPDATE that holds its comfort noise.
    AhsSidUpdateCn = 6,
    /// TCH/AHS SID_FIRST_P1, the first part of a SID_FIRST.
    AhsSidFirstP1 = 7,
    /// TCH/AHS SID_FIRST_P2, the second part of a SID_FIRST.
    AhsSidFirstP2 = 8,
    /// TCH/AHS ONSET.
    AhsOnset = 9,
    /// TCH/AHS SID_FIRST_INH, which cancels a SID_FIRST_P1 when speech resumes.
    AhsSidFirstInh = 10,
    /// TCH/AHS SID_UPDATE_INH, which cancels a SID_UPDATE when speech resumes.
    AhsSidUpdateInh = 11,
}

impl AmrDtxFrame {
    /// Every frame type, in C's order.
    pub const ALL: [Self; 12] = [
        Self::Other,
        Self::AfsSidFirst,
        Self::AfsSidUpdate,
        Self::AfsSidUpdateCn,
        Self::AfsOnset,
        Self::AhsSidUpdate,
        Self::AhsSidUpdateCn,
        Self::AhsSidFirstP1,
        Self::AhsSidFirstP2,
        Self::AhsOnset,
        Self::AhsSidFirstInh,
        Self::AhsSidUpdateInh,
    ];

    /// The frame type with C's value `value`, or `None` above 11.
    pub const fn from_value(value: u8) -> Option<Self> {
        if (value as usize) < Self::ALL.len() {
            Some(Self::ALL[value as usize])
        } else {
            None
        }
    }

    /// C's value.
    pub const fn value(self) -> u8 {
        self as u8
    }

    /// The name C's `gsm0503_amr_dtx_frame_name()` gives the frame type.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Other => "AMR_OTHER (audio)",
            Self::AfsSidFirst => "AFS_SID_FIRST",
            Self::AfsSidUpdate => "AFS_SID_UPDATE (marker)",
            Self::AfsSidUpdateCn => "AFS_SID_UPDATE_CN (audio)",
            Self::AfsOnset => "AFS_ONSET",
            Self::AhsSidUpdate => "AHS_SID_UPDATE (marker)",
            Self::AhsSidUpdateCn => "AHS_SID_UPDATE_CN (audio)",
            Self::AhsSidFirstP1 => "AHS_SID_FIRST_P1",
            Self::AhsSidFirstP2 => "AHS_SID_FIRST_P2",
            Self::AhsOnset => "AHS_ONSET",
            Self::AhsSidFirstInh => "AHS_SID_FIRST_INH",
            Self::AhsSidUpdateInh => "AHS_SID_UPDATE_INH",
        }
    }
}

impl std::fmt::Display for AmrDtxFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// The result of [`detect_afs_dtx_frame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmrDtxDetection {
    /// The frame type, [`AmrDtxFrame::Other`] if no DTX block matched.
    pub frame: AmrDtxFrame,
    /// The in-band data the block carries: for a SID_FIRST its CMI or CMC/CMR, for the
    /// marker window of a SID_UPDATE and for an ONSET its CMI. `None` for
    /// [`AmrDtxFrame::Other`].
    pub in_band: Option<AmrCodecId>,
    /// Marker or in-band bits that disagree with the frame type's pattern. An unknown
    /// soft bit of 0 counts as an error. 0 for [`AmrDtxFrame::Other`].
    pub bit_errors: u32,
    /// Bits compared: 212 for a SID frame's identification marker, 228 for an ONSET's
    /// repeated in-band data, 0 for [`AmrDtxFrame::Other`].
    pub total_bits: u32,
}

/// The identification marker of TCH/AFS SID frames, repeated (3GPP TS 45.003 clauses
/// 3.9.1.3 and 3.9.2.2).
const MARKER: [u8; 9] = [0, 1, 0, 0, 1, 1, 1, 1, 0];

/// Fewer than one in eight of the compared bits may be wrong.
const fn tolerated(errors: u32, total: u32) -> bool {
    errors < total / 8
}

/// Compares `pattern`, repeated, with the bits at `start + 8 * i + 0..4` for `i` below
/// `groups`, and returns the errors and the bits compared.
fn compare_groups(
    coded: &[i8; TCH_FR_CODED_BITS],
    start: usize,
    groups: usize,
    pattern: &[u8],
) -> (u32, u32) {
    let total = 4 * groups;
    let errors = (0..total)
        .filter(|&index| {
            let soft = coded[start + 8 * (index / 4) + index % 4];
            soft == 0 || pattern[index % pattern.len()] != u8::from(soft < 0)
        })
        .count();
    (errors as u32, total as u32)
}

/// The 16-bit in-band data at `start + 8 * i + 0..4` for `i` below 4.
fn in_band_at(coded: &[i8; TCH_FR_CODED_BITS], start: usize) -> AmrCodecId {
    nearest_id(&IN_BAND_16, |index| {
        coded[start + 8 * (index / 4) + index % 4]
    })
}

/// Detects a TCH/AFS DTX block in a deinterleaved TCH/F block of 456 soft bits, C's
/// `gsm0503_detect_afs_dtx_frame2`.
///
/// A SID_FIRST and the marker window of a SID_UPDATE are recognised by their
/// identification markers, an ONSET by its repeated in-band data, each with fewer than
/// one in eight bits wrong. The comfort noise window of a SID_UPDATE has no marker; the
/// decoder knows it from the window before.
///
/// C leaves `mode_id` alone for SID frames; this also decodes their in-band data.
pub fn detect_afs_dtx_frame(coded: &[i8; TCH_FR_CODED_BITS]) -> AmrDtxDetection {
    let found = |frame, in_band, (bit_errors, total_bits)| AmrDtxDetection {
        frame,
        in_band: Some(in_band),
        bit_errors,
        total_bits,
    };
    // SID_FIRST: in-band data at 0..4, 8..12, 16..20 and 24..28, the marker from 32.
    let marker = compare_groups(coded, 32, 53, &MARKER);
    if tolerated(marker.0, marker.1) {
        return found(AmrDtxFrame::AfsSidFirst, in_band_at(coded, 0), marker);
    }
    // SID_UPDATE: its CMI at 4..8 and so on, and the marker from 36. The window before
    // also held the CMC or CMR and the comfort noise, in the positions SID_FIRST uses.
    let marker = compare_groups(coded, 36, 53, &MARKER);
    if tolerated(marker.0, marker.1) {
        return found(AmrDtxFrame::AfsSidUpdate, in_band_at(coded, 4), marker);
    }
    // ONSET: its CMI repeated from 4, in the odd half of every eight bits.
    for id in AmrCodecId::ALL {
        let repeated = compare_groups(coded, 4, 57, &IN_BAND_16[usize::from(id.get())]);
        if tolerated(repeated.0, repeated.1) {
            return found(AmrDtxFrame::AfsOnset, id, repeated);
        }
    }
    AmrDtxDetection {
        frame: AmrDtxFrame::Other,
        in_band: None,
        bit_errors: 0,
        total_bits: 0,
    }
}

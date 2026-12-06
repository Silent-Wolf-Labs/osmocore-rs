// SPDX-License-Identifier: GPL-3.0-or-later

//! AMR DTX frame types and their detection in TCH/AFS and TCH/AHS blocks.

use super::amr::{AmrCodecId, IN_BAND_16, nearest_id};
use super::tch_fr::TCH_FR_CODED_BITS;
use super::tch_hr::TCH_HR_CODED_BITS;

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

/// The result of [`detect_afs_dtx_frame`] and [`detect_ahs_dtx_frame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmrDtxDetection {
    /// The frame type, [`AmrDtxFrame::Other`] if no DTX block matched.
    pub frame: AmrDtxFrame,
    /// The in-band data the block carries. A SID_FIRST, SID_FIRST_P1, SID_FIRST_P2 and
    /// SID_FIRST_INH carry the CMI or the CMC/CMR, as the block's phase says. The marker
    /// window of a TCH/AFS SID_UPDATE, a TCH/AHS SID_UPDATE, a SID_UPDATE_INH and an
    /// ONSET carry the CMI. `None` for [`AmrDtxFrame::Other`].
    pub in_band: Option<AmrCodecId>,
    /// Marker or in-band bits that disagree with the frame type's pattern. An unknown
    /// soft bit of 0 counts as an error. 0 for [`AmrDtxFrame::Other`].
    pub bit_errors: u32,
    /// Bits compared: 212 for a SID frame's identification marker, 228 for a TCH/AFS
    /// ONSET's repeated in-band data and 114 for that of a TCH/AHS SID_FIRST_P2 or
    /// ONSET, 0 for [`AmrDtxFrame::Other`].
    pub total_bits: u32,
}

impl AmrDtxDetection {
    const NONE: Self = Self {
        frame: AmrDtxFrame::Other,
        in_band: None,
        bit_errors: 0,
        total_bits: 0,
    };
}

/// The identification marker of TCH/AFS SID frames and of the TCH/AHS SID_FIRST_P1 and
/// SID_UPDATE_INH, repeated (3GPP TS 45.003 clauses 3.9.1.3, 3.9.2.2, 3.10.2.2 and
/// 3.10.3.2).
const MARKER: [u8; 9] = [0, 1, 0, 0, 1, 1, 1, 1, 0];
/// The inverse marker of the TCH/AHS SID_UPDATE and SID_FIRST_INH (clauses 3.10.1.3 and
/// 3.10.5.2).
const MARKER_INVERSE: [u8; 9] = [1, 0, 1, 1, 0, 0, 0, 0, 1];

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
    AmrDtxDetection::NONE
}

/// Where a TCH/AHS block's identification marker starts: after 16 in-band bits.
const AHS_MARKER_START: usize = 16;

/// Whether the soft bit `soft` disagrees with `bit`; an unknown soft bit of 0 always does.
fn wrong(soft: i8, bit: u8) -> bool {
    soft == 0 || bit != u8::from(soft < 0)
}

/// Compares the 212-bit identification marker of a TCH/AHS block, c(16) to c(227), with
/// `even` at the even positions and `odd` at the odd ones; c(k) holds the marker's bit
/// k - 16. Returns the errors and the bits compared.
fn compare_ahs_marker(
    coded: &[i8; TCH_HR_CODED_BITS],
    even: &[u8; 9],
    odd: &[u8; 9],
) -> (u32, u32) {
    let errors = (AHS_MARKER_START..TCH_HR_CODED_BITS)
        .filter(|&k| {
            let marker = if k % 2 == 0 { even } else { odd };
            wrong(coded[k], marker[(k - AHS_MARKER_START) % 9])
        })
        .count();
    (errors as u32, (TCH_HR_CODED_BITS - AHS_MARKER_START) as u32)
}

/// Compares `code`, repeated, with every other bit of a TCH/AHS block from `start`: 114
/// bits. Returns the errors and the bits compared.
fn compare_ahs_repeated(
    coded: &[i8; TCH_HR_CODED_BITS],
    start: usize,
    code: &[u8; 16],
) -> (u32, u32) {
    let errors = (0..TCH_HR_CODED_BITS / 2)
        .filter(|&k| wrong(coded[start + 2 * k], code[k % 16]))
        .count();
    (errors as u32, (TCH_HR_CODED_BITS / 2) as u32)
}

/// Detects a TCH/AHS DTX block in a deinterleaved TCH/H block of 228 soft bits, C's
/// `gsm0503_detect_ahs_dtx_frame2` (3GPP TS 45.003 clause 3.10).
///
/// A SID_UPDATE and a SID_FIRST_P1 are recognised by their identification markers. A
/// block whose first two bursts were sent before speech resumed is inhibited: the odd
/// bits of its last two bursts carry the inverse marker instead, so a SID_FIRST_INH shows
/// the SID_FIRST_P1 marker at the even positions and the inverse at the odd ones, and a
/// SID_UPDATE_INH the other way round. A SID_FIRST_P2 is recognised by its in-band data
/// repeated in the even bits, an ONSET by its CMI repeated in the odd ones. Each needs
/// fewer than one in eight compared bits wrong.
///
/// C's inhibit detectors compare the odd bits from c(33) rather than c(17), against the
/// marker restarted there, and run on past the 228-bit block, so they miss correctly sent
/// INH frames (LB-046). C leaves `mode_id` alone for SID frames; this also decodes their
/// in-band data.
pub fn detect_ahs_dtx_frame(coded: &[i8; TCH_HR_CODED_BITS]) -> AmrDtxDetection {
    let in_band = || nearest_id(&IN_BAND_16, |index| coded[index]);
    let markers = [
        (AmrDtxFrame::AhsSidUpdate, &MARKER_INVERSE, &MARKER_INVERSE),
        (AmrDtxFrame::AhsSidFirstInh, &MARKER, &MARKER_INVERSE),
        (AmrDtxFrame::AhsSidUpdateInh, &MARKER_INVERSE, &MARKER),
        (AmrDtxFrame::AhsSidFirstP1, &MARKER, &MARKER),
    ];
    for (frame, even, odd) in markers {
        let (bit_errors, total_bits) = compare_ahs_marker(coded, even, odd);
        if tolerated(bit_errors, total_bits) {
            return AmrDtxDetection {
                frame,
                in_band: Some(in_band()),
                bit_errors,
                total_bits,
            };
        }
    }
    // SID_FIRST_P2 in the even bits, ONSET in the odd ones.
    for (frame, start) in [(AmrDtxFrame::AhsSidFirstP2, 0), (AmrDtxFrame::AhsOnset, 1)] {
        for id in AmrCodecId::ALL {
            let (bit_errors, total_bits) =
                compare_ahs_repeated(coded, start, &IN_BAND_16[usize::from(id.get())]);
            if tolerated(bit_errors, total_bits) {
                return AmrDtxDetection {
                    frame,
                    in_band: Some(id),
                    bit_errors,
                    total_bits,
                };
            }
        }
    }
    AmrDtxDetection::NONE
}

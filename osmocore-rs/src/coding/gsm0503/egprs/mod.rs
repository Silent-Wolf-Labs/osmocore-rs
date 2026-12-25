// SPDX-License-Identifier: GPL-3.0-or-later

//! EGPRS PDTCH MCS-1 to MCS-9: downlink encoding and uplink decoding, 3GPP TS 45.003
//! 5.1.5 to 5.1.13.

mod puncture;
mod tables;
#[cfg(test)]
mod tests;

use std::fmt;

use super::codes::Gsm0503Code;
use super::interleaving::{xcch_deinterleave, xcch_interleave};
use super::mapping::{xcch_burst_map, xcch_burst_unmap};
use super::parity::{MCS_CRC8_HDR, MCS_CRC12};
use super::pdtch::{CodingScheme, PDTCH_BURSTS_BITS, usf_twelve};
use super::xcch::{XCCH_BURST_BITS, XCCH_BURST_DATA_BITS, XCCH_CODED_BITS};
use crate::base::conv;
use tables::{MCS5_INTERLEAVING, Q_TYPE1, swap, usf_36};

/// Bits in the four 8PSK bursts of an MCS-5 to MCS-9 block: 348 each.
pub const EGPRS_BURSTS_BITS: usize = 4 * PSK_BURST_BITS;

const PSK_BURST_BITS: usize = 348;
/// Header parity bits.
const HEADER_PARITY: usize = 8;
/// Data parity bits.
const DATA_PARITY: usize = 12;
/// The longest header with its parity: MCS-7 to MCS-9 uplink.
const MAX_HEADER: usize = 46 + HEADER_PARITY;
/// The longest coded header: MCS-7 to MCS-9 uplink.
const MAX_HEADER_CODED: usize = 3 * MAX_HEADER;
/// The longest data block with its parity and tail: MCS-6 and MCS-9.
const MAX_DATA: usize = 594 + DATA_PARITY + 6;
const MAX_DATA_CODED: usize = 3 * MAX_DATA;
/// Coded data bits sent in an MCS-5 or MCS-6 block, or in the two halves of an MCS-7
/// to MCS-9 block.
const PSK_DATA_BITS: usize = 1248;
/// Coded data bits sent in an MCS-1 to MCS-4 block.
const GMSK_DATA_BITS: usize = 372;

/// An EGPRS modulation and coding scheme. MCS-1 to MCS-4 are GMSK, sent in four
/// 116-bit bursts like GPRS; MCS-5 to MCS-9 are 8PSK, sent in four 348-bit bursts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mcs {
    Mcs1,
    Mcs2,
    Mcs3,
    Mcs4,
    Mcs5,
    Mcs6,
    Mcs7,
    Mcs8,
    Mcs9,
}

impl Mcs {
    /// All nine, in order.
    pub const ALL: [Self; 9] = [
        Self::Mcs1,
        Self::Mcs2,
        Self::Mcs3,
        Self::Mcs4,
        Self::Mcs5,
        Self::Mcs6,
        Self::Mcs7,
        Self::Mcs8,
        Self::Mcs9,
    ];

    /// 1 to 9.
    pub const fn number(self) -> u8 {
        self as u8 + 1
    }

    /// Bytes in a downlink block, the last of which holds spare bits: the USF, the
    /// header, then the data.
    pub const fn downlink_bytes(self) -> usize {
        [27, 33, 42, 49, 60, 78, 118, 142, 154][self as usize]
    }

    /// Bytes in an uplink block, the last of which holds spare bits: the header, then
    /// the data.
    pub const fn uplink_bytes(self) -> usize {
        [27, 33, 42, 49, 61, 79, 119, 143, 155][self as usize]
    }

    /// Unpacked bits in the four bursts of a block: [`PDTCH_BURSTS_BITS`] or
    /// [`EGPRS_BURSTS_BITS`].
    pub const fn bursts_bits(self) -> usize {
        match self.header_type() {
            HeaderType::Type3 => PDTCH_BURSTS_BITS,
            _ => EGPRS_BURSTS_BITS,
        }
    }

    const fn header_type(self) -> HeaderType {
        match self {
            Self::Mcs1 | Self::Mcs2 | Self::Mcs3 | Self::Mcs4 => HeaderType::Type3,
            Self::Mcs5 | Self::Mcs6 => HeaderType::Type2,
            Self::Mcs7 | Self::Mcs8 | Self::Mcs9 => HeaderType::Type1,
        }
    }

    /// Data bits in one data block, without parity. MCS-7 to MCS-9 carry two.
    const fn data_bits(self) -> usize {
        [178, 226, 298, 354, 450, 594, 450, 546, 594][self as usize]
    }

    const fn data_blocks(self) -> usize {
        match self.header_type() {
            HeaderType::Type1 => 2,
            _ => 1,
        }
    }

    const fn data_code(self) -> Gsm0503Code {
        match self {
            Self::Mcs1 => Gsm0503Code::Mcs1,
            Self::Mcs2 => Gsm0503Code::Mcs2,
            Self::Mcs3 => Gsm0503Code::Mcs3,
            Self::Mcs4 => Gsm0503Code::Mcs4,
            Self::Mcs5 => Gsm0503Code::Mcs5,
            Self::Mcs6 => Gsm0503Code::Mcs6,
            Self::Mcs7 => Gsm0503Code::Mcs7,
            Self::Mcs8 => Gsm0503Code::Mcs8,
            Self::Mcs9 => Gsm0503Code::Mcs9,
        }
    }

    /// The coded bits a puncturing scheme leaves out: true where `C(k)` isn't sent.
    fn puncturing(self, scheme: Puncturing) -> &'static [bool] {
        use Puncturing::{P1, P2, P3};
        match (self, scheme) {
            (Self::Mcs1, P1) => &puncture::MCS1_P1,
            (Self::Mcs1, _) => &puncture::MCS1_P2,
            (Self::Mcs2, P1) => &puncture::MCS2_P1,
            (Self::Mcs2, _) => &puncture::MCS2_P2,
            (Self::Mcs3, P1) => &puncture::MCS3_P1,
            (Self::Mcs3, P2) => &puncture::MCS3_P2,
            (Self::Mcs3, P3) => &puncture::MCS3_P3,
            (Self::Mcs4, P1) => &puncture::MCS4_P1,
            (Self::Mcs4, P2) => &puncture::MCS4_P2,
            (Self::Mcs4, P3) => &puncture::MCS4_P3,
            (Self::Mcs5, P1) => &puncture::MCS5_P1,
            (Self::Mcs5, _) => &puncture::MCS5_P2,
            (Self::Mcs6, P1) => &puncture::MCS6_P1,
            (Self::Mcs6, _) => &puncture::MCS6_P2,
            (Self::Mcs7, P1) => &puncture::MCS7_P1,
            (Self::Mcs7, P2) => &puncture::MCS7_P2,
            (Self::Mcs7, P3) => &puncture::MCS7_P3,
            (Self::Mcs8, P1) => &puncture::MCS8_P1,
            (Self::Mcs8, P2) => &puncture::MCS8_P2,
            (Self::Mcs8, P3) => &puncture::MCS8_P3,
            (Self::Mcs9, P1) => &puncture::MCS9_P1,
            (Self::Mcs9, P2) => &puncture::MCS9_P2,
            (Self::Mcs9, P3) => &puncture::MCS9_P3,
        }
    }

    /// Coded bits sent for one data block.
    const fn data_coded_bits(self) -> usize {
        match self.header_type() {
            HeaderType::Type3 => GMSK_DATA_BITS,
            HeaderType::Type2 => PSK_DATA_BITS,
            HeaderType::Type1 => 612,
        }
    }
}

impl fmt::Display for Mcs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MCS-{}", self.number())
    }
}

/// The puncturing schemes of 3GPP TS 45.003, which the CPS field picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Puncturing {
    P1,
    P2,
    P3,
}

/// The EGPRS header types of 3GPP TS 44.060 10.0a.2: type 3 for MCS-1 to MCS-4, type 2
/// for MCS-5 and MCS-6, type 1 for MCS-7 to MCS-9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeaderType {
    Type1,
    Type2,
    Type3,
}

impl HeaderType {
    /// Downlink header bits after the USF, without parity.
    const fn downlink_bits(self) -> usize {
        match self {
            Self::Type1 => 37,
            Self::Type2 => 25,
            Self::Type3 => 28,
        }
    }

    /// Uplink header bits, without parity.
    const fn uplink_bits(self) -> usize {
        match self {
            Self::Type1 => 46,
            Self::Type2 => 37,
            Self::Type3 => 31,
        }
    }

    /// Where the CPS field starts in a downlink block: 3GPP TS 44.060 10.3a.3.
    const fn downlink_cps(self) -> usize {
        match self {
            Self::Type1 => 35,
            Self::Type2 | Self::Type3 => 25,
        }
    }

    /// Where the CPS field starts in an uplink block: 3GPP TS 44.060 10.3a.4.
    const fn uplink_cps(self) -> usize {
        match self {
            Self::Type1 => 32,
            Self::Type2 | Self::Type3 => 22,
        }
    }

    const fn cps_width(self) -> usize {
        match self {
            Self::Type1 => 5,
            Self::Type2 => 3,
            Self::Type3 => 4,
        }
    }

    /// The MCS and puncturing a CPS value names: 3GPP TS 44.060 tables 10.4.8a.1.1,
    /// 10.4.8a.2.1 and 10.4.8a.3.1. The "with padding" values code like the others;
    /// MCS-0 and reserved values give `None`.
    fn cps(self, cps: u8) -> Option<(Mcs, [Puncturing; 2])> {
        use Puncturing::{P1, P2, P3};
        const SCHEMES: [Puncturing; 3] = [P1, P2, P3];
        let single = |mcs, scheme| Some((mcs, [scheme, scheme]));
        match self {
            Self::Type3 => match cps {
                0..=2 => single(Mcs::Mcs4, SCHEMES[cps as usize]),
                3..=8 => single(Mcs::Mcs3, SCHEMES[(cps as usize - 3) % 3]),
                9 | 13 => single(Mcs::Mcs2, P1),
                10 | 14 => single(Mcs::Mcs2, P2),
                11 => single(Mcs::Mcs1, P1),
                12 => single(Mcs::Mcs1, P2),
                _ => None,
            },
            Self::Type2 => match cps {
                4 => single(Mcs::Mcs5, P1),
                5 => single(Mcs::Mcs5, P2),
                0..=7 => single(Mcs::Mcs6, SCHEMES[cps as usize % 2]),
                _ => None,
            },
            Self::Type1 => {
                let (mcs, index) = match cps {
                    3 | 7 => return None,
                    0..=10 => (Mcs::Mcs9, (cps / 4, cps % 4)),
                    11..=19 => (Mcs::Mcs8, ((cps - 11) / 3, (cps - 11) % 3)),
                    20..=28 => (Mcs::Mcs7, ((cps - 20) / 3, (cps - 20) % 3)),
                    _ => return None,
                };
                Some((mcs, [SCHEMES[index.0 as usize], SCHEMES[index.1 as usize]]))
            }
        }
    }

    /// The header code: tail-biting, rate 1/3.
    const fn code(self, downlink: bool) -> Gsm0503Code {
        match (self, downlink) {
            (Self::Type1, true) => Gsm0503Code::Mcs7DlHdr,
            (Self::Type1, false) => Gsm0503Code::Mcs7UlHdr,
            (Self::Type2, true) => Gsm0503Code::Mcs5DlHdr,
            (Self::Type2, false) => Gsm0503Code::Mcs5UlHdr,
            (Self::Type3, true) => Gsm0503Code::Mcs1DlHdr,
            (Self::Type3, false) => Gsm0503Code::Mcs1UlHdr,
        }
    }

    /// The coded header bits left out, or `None` for type 2, which sends every coded
    /// bit and its last one again.
    fn puncturing(self, downlink: bool) -> Option<&'static [bool]> {
        match (self, downlink) {
            (Self::Type1, true) => Some(&puncture::MCS7_DL_HDR),
            (Self::Type1, false) => Some(&puncture::MCS7_UL_HDR),
            (Self::Type2, _) => None,
            (Self::Type3, true) => Some(&puncture::MCS1_DL_HDR),
            (Self::Type3, false) => Some(&puncture::MCS1_UL_HDR),
        }
    }
}

/// Bit `index` of a block, bit 1 of octet 1 first.
fn block_bit(block: &[u8], index: usize) -> u8 {
    block[index / 8] >> (index % 8) & 1
}

fn block_bits(block: &[u8], start: usize, bits: &mut [u8]) {
    for (offset, bit) in bits.iter_mut().enumerate() {
        *bit = block_bit(block, start + offset);
    }
}

fn set_block_bits(block: &mut [u8], start: usize, bits: &[u8]) {
    for (offset, bit) in bits.iter().enumerate() {
        let index = start + offset;
        block[index / 8] |= bit << (index % 8);
    }
}

/// The value of a field, its least significant bit first: 3GPP TS 44.060 10.0b.3.2.
fn field(block: &[u8], start: usize, width: usize) -> u8 {
    (0..width).fold(0, |value, offset| {
        value | block_bit(block, start + offset) << offset
    })
}

/// Keeps the coded bits a puncturing doesn't leave out.
fn punctured(coded: &[u8], puncturing: &[bool], output: &mut [u8]) {
    let sent = coded
        .iter()
        .zip(puncturing)
        .filter(|(_, punctured)| !**punctured);
    for (output, (bit, _)) in output.iter_mut().zip(sent) {
        *output = *bit;
    }
}

/// Puts received bits where a puncturing sent them and 0 where it didn't.
fn depunctured(received: &[i8], puncturing: &[bool], output: &mut [i8]) {
    let mut received = received.iter();
    for (output, punctured) in output.iter_mut().zip(puncturing) {
        *output = if *punctured {
            0
        } else {
            *received.next().expect("puncturing sends the received bits")
        };
    }
}

/// The reason [`EgprsDownlinkBlock::from_bytes`] refuses a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EgprsBlockError {
    /// No MCS has a downlink block of this many bytes.
    Length { actual: usize },
    /// The header's Coding and Puncturing Scheme field names another MCS, MCS-0 or a
    /// reserved value.
    Cps { mcs: Mcs, cps: u8 },
}

impl fmt::Display for EgprsBlockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length { actual } => write!(f, "no EGPRS downlink block has {actual} bytes"),
            Self::Cps { mcs, cps } => write!(f, "CPS value {cps} doesn't name {mcs}"),
        }
    }
}

impl std::error::Error for EgprsBlockError {}

/// A downlink EGPRS RLC/MAC block, bit 1 of octet 1 first: the USF, the header, then
/// one data block, or two for MCS-7 to MCS-9. Its length gives the MCS and its CPS
/// field the puncturing.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EgprsDownlinkBlock {
    mcs: Mcs,
    data: Vec<u8>,
}

impl EgprsDownlinkBlock {
    /// Takes the MCS from the length, as C's `gsm0503_pdtch_egprs_encode` does, and
    /// checks that the header's CPS field names it.
    pub fn from_bytes(data: &[u8]) -> Result<Self, EgprsBlockError> {
        let mcs = Mcs::ALL
            .into_iter()
            .find(|mcs| mcs.downlink_bytes() == data.len())
            .ok_or(EgprsBlockError::Length { actual: data.len() })?;
        let header = mcs.header_type();
        let cps = field(data, header.downlink_cps(), header.cps_width());
        match header.cps(cps) {
            Some((named, _)) if named == mcs => Ok(Self {
                mcs,
                data: data.to_vec(),
            }),
            _ => Err(EgprsBlockError::Cps { mcs, cps }),
        }
    }

    pub fn mcs(&self) -> Mcs {
        self.mcs
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The Uplink State Flag: the first three bits.
    pub fn usf(&self) -> u8 {
        self.data[0] & 7
    }

    fn puncturing(&self) -> [Puncturing; 2] {
        let header = self.mcs.header_type();
        let cps = field(&self.data, header.downlink_cps(), header.cps_width());
        header.cps(cps).expect("checked when made").1
    }
}

/// The four bursts of an EGPRS block, unpacked bits: [`Mcs::bursts_bits`] of them.
/// MCS-1 to MCS-4 send four GMSK bursts of 116 bits, the stealing flags included;
/// MCS-5 to MCS-9 send four 8PSK bursts of 348 bits, three to a symbol.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EgprsBursts {
    mcs: Mcs,
    bits: [u8; EGPRS_BURSTS_BITS],
}

impl EgprsBursts {
    pub fn mcs(&self) -> Mcs {
        self.mcs
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bits[..self.mcs.bursts_bits()]
    }
}

/// The coded downlink header: 68, 100 or 124 bits.
fn downlink_header(block: &EgprsDownlinkBlock) -> ([u8; MAX_HEADER_CODED], usize) {
    let header = block.mcs.header_type();
    let bits = header.downlink_bits();
    let mut uncoded = [0u8; MAX_HEADER];
    block_bits(&block.data, 3, &mut uncoded[..bits]);
    let (data, parity) = uncoded.split_at_mut(bits);
    MCS_CRC8_HDR
        .set_bits(data, &mut parity[..HEADER_PARITY])
        .expect("the sizes are fixed");
    let mut coded = [0u8; MAX_HEADER_CODED];
    let len = conv::encode(
        header.code(true).code(),
        &uncoded[..bits + HEADER_PARITY],
        &mut coded,
    )
    .expect("the sizes are fixed");
    let mut output = [0u8; MAX_HEADER_CODED];
    match header.puncturing(true) {
        Some(puncturing) => {
            punctured(&coded[..len], puncturing, &mut output);
            let sent = puncturing.iter().filter(|punctured| !**punctured).count();
            (output, sent)
        }
        None => {
            output[..len].copy_from_slice(&coded[..len]);
            output[len] = coded[len - 1];
            (output, len + 1)
        }
    }
}

/// One coded data block, punctured: 372, 1248 or 612 bits.
fn coded_data(block: &[u8], start: usize, mcs: Mcs, puncturing: Puncturing, output: &mut [u8]) {
    let bits = mcs.data_bits();
    let mut uncoded = [0u8; MAX_DATA];
    block_bits(block, start, &mut uncoded[..bits]);
    let (data, parity) = uncoded.split_at_mut(bits);
    MCS_CRC12
        .set_bits(data, &mut parity[..DATA_PARITY])
        .expect("the sizes are fixed");
    let mut coded = [0u8; MAX_DATA_CODED];
    let len = conv::encode(
        mcs.data_code().code(),
        &uncoded[..bits + DATA_PARITY],
        &mut coded,
    )
    .expect("the sizes are fixed");
    punctured(&coded[..len], mcs.puncturing(puncturing), output);
}

/// The header interleaving of 3GPP TS 45.003: where coded header bit `k` goes.
fn header_position(header: HeaderType, downlink: bool, k: usize) -> usize {
    match (header, downlink) {
        (HeaderType::Type1, true) => 31 * (k % 4) + 17 * k % 31,
        (HeaderType::Type1, false) => 40 * (k % 4) + 2 * (13 * (k / 8) % 20) + k % 8 / 4,
        (HeaderType::Type2, true) => 25 * (k % 4) + 17 * k % 25,
        (HeaderType::Type2, false) => 34 * (k % 4) + 2 * (11 * k % 17) + k % 8 / 4,
        (HeaderType::Type3, _) => unreachable!("type 3 headers interleave with the data"),
    }
}

/// The data interleaving of 3GPP TS 45.003: where coded data bit `k` goes.
fn data_position(mcs: Mcs, k: usize) -> usize {
    match mcs {
        Mcs::Mcs5 | Mcs::Mcs6 => usize::from(MCS5_INTERLEAVING[k]),
        Mcs::Mcs7 => 306 * (k % 4) + 3 * (44 * k % 102 + k / 4 % 2) + (k + 2 - k / 408) % 3,
        Mcs::Mcs8 | Mcs::Mcs9 => {
            306 * (2 * (k / 612) + k % 2) + 3 * (74 * k % 102 + k / 2 % 2) + (k + 2 - k / 204) % 3
        }
        _ => unreachable!("MCS-1 to MCS-4 interleave like xCCH"),
    }
}

/// MCS-1 to MCS-4: 3GPP TS 45.003 5.1.5.1.5. The USF, header and data, four extra
/// stealing bits of 0 put in, interleave like xCCH.
fn gmsk_interleaved<T: Copy + Default>(
    usf: &[T],
    header: &[T],
    data: &[T],
) -> [T; XCCH_CODED_BITS] {
    let mut coded = [T::default(); XCCH_CODED_BITS];
    let mut bits = usf.iter().chain(header).chain(data);
    for (index, bit) in coded.iter_mut().enumerate() {
        if !matches!(index, 25 | 82 | 139 | 424) {
            *bit = *bits.next().expect("452 coded bits");
        }
    }
    xcch_interleave(&coded)
}

/// The inverse of [`gmsk_interleaved`]: the 452 coded bits, the extra stealing bits
/// dropped.
fn gmsk_deinterleaved(interleaved: &[i8; XCCH_CODED_BITS]) -> [i8; XCCH_CODED_BITS - 4] {
    let coded = xcch_deinterleave(interleaved);
    let mut output = [0i8; XCCH_CODED_BITS - 4];
    let kept = coded
        .iter()
        .enumerate()
        .filter(|(index, _)| !matches!(index, 25 | 82 | 139 | 424));
    for (output, (_, bit)) in output.iter_mut().zip(kept) {
        *output = *bit;
    }
    output
}

/// Where the parts of an 8PSK burst go, in burst order: header and USF bits from
/// `header_start` to the stealing bits at 174 and 175 and on to `header_end`, data
/// around them. 3GPP TS 45.003 5.1.9.1.6, 5.1.9.2.5, 5.1.11.1.6 and 5.1.11.2.5.
#[derive(Clone, Copy)]
enum PskPart {
    Data(usize),
    Header(usize),
    Usf(usize),
    Q(usize),
}

/// The part of burst `b` that position `j` carries, before swapping.
fn psk_part(header: HeaderType, downlink: bool, b: usize, j: usize) -> PskPart {
    // Data bits per burst, and where the middle block of header bits starts and ends.
    let (data, start, end) = match header {
        HeaderType::Type2 => (312, 156, 192),
        _ => (306, 153, 195),
    };
    if j < start {
        return PskPart::Data(data * b + j);
    }
    if j >= end {
        return PskPart::Data(data * b + j - (348 - data));
    }
    if (174..176).contains(&j) {
        return PskPart::Q(2 * b + j - 174);
    }
    let header_bits = match (header, downlink) {
        (HeaderType::Type2, true) => 25,
        (HeaderType::Type2, false) => 34,
        (_, true) => 31,
        (_, false) => 40,
    };
    if downlink {
        // Header bits, six USF bits, the stealing bits, three USF bits, header bits.
        let before = 168 - start;
        match j {
            _ if j < 168 => PskPart::Header(header_bits * b + j - start),
            168..174 => PskPart::Usf(9 * b + j - 168),
            176..179 => PskPart::Usf(9 * b + j - 170),
            _ => PskPart::Header(header_bits * b + before + j - 179),
        }
    } else {
        match j {
            _ if j < 174 => PskPart::Header(header_bits * b + j - start),
            _ => PskPart::Header(header_bits * b + j - start - 2),
        }
    }
}

/// Encodes a downlink EGPRS block into four bursts: GMSK for MCS-1 to MCS-4, 8PSK for
/// MCS-5 to MCS-9, every position written.
///
/// ```
/// use osmocore_rs::coding::gsm0503::{
///     EgprsDownlinkBlock, Mcs, PDTCH_BURSTS_BITS, pdtch_egprs_encode,
/// };
/// let mut data = [0x2b; 27];
/// data[3] = 11 << 1; // CPS: MCS-1 with puncturing P1
/// let block = EgprsDownlinkBlock::from_bytes(&data).unwrap();
/// assert_eq!(block.mcs(), Mcs::Mcs1);
/// assert_eq!(pdtch_egprs_encode(&block).as_slice().len(), PDTCH_BURSTS_BITS);
/// ```
pub fn pdtch_egprs_encode(block: &EgprsDownlinkBlock) -> EgprsBursts {
    let mcs = block.mcs;
    let header = mcs.header_type();
    let puncturing = block.puncturing();
    let (header_coded, header_len) = downlink_header(block);
    let start = 3 + header.downlink_bits();
    let mut data = [0u8; PSK_DATA_BITS];
    let coded_bits = mcs.data_coded_bits();
    for (index, output) in data[..coded_bits * mcs.data_blocks()]
        .chunks_mut(coded_bits)
        .enumerate()
    {
        let start = start + index * mcs.data_bits();
        coded_data(&block.data, start, mcs, puncturing[index], output);
    }
    if header == HeaderType::Type3 {
        let usf = usf_twelve(block.usf());
        let interleaved =
            gmsk_interleaved(&usf, &header_coded[..header_len], &data[..GMSK_DATA_BITS]);
        let flags = CodingScheme::Cs4.stealing_flags();
        let mut output = EgprsBursts {
            mcs,
            bits: [0; EGPRS_BURSTS_BITS],
        };
        let (bursts, _) = output.bits[..PDTCH_BURSTS_BITS].as_chunks_mut::<XCCH_BURST_BITS>();
        let (data, _) = interleaved.as_chunks::<XCCH_BURST_DATA_BITS>();
        for (index, (burst, data)) in bursts.iter_mut().zip(data).enumerate() {
            xcch_burst_map(
                data,
                burst,
                Some(flags[2 * index]),
                Some(flags[2 * index + 1]),
            );
        }
        return output;
    }
    let mut header_interleaved = [0u8; MAX_HEADER_CODED];
    for (k, bit) in header_coded[..header_len].iter().enumerate() {
        header_interleaved[header_position(header, true, k)] = *bit;
    }
    let mut data_interleaved = [0u8; PSK_DATA_BITS];
    for (k, bit) in data[..coded_bits * mcs.data_blocks()].iter().enumerate() {
        data_interleaved[data_position(mcs, k)] = *bit;
    }
    let usf = usf_36(block.usf());
    let mut output = EgprsBursts {
        mcs,
        bits: [0; EGPRS_BURSTS_BITS],
    };
    let (bursts, _) = output.bits.as_chunks_mut::<PSK_BURST_BITS>();
    for (b, burst) in bursts.iter_mut().enumerate() {
        for (j, bit) in burst.iter_mut().enumerate() {
            *bit = match psk_part(header, true, b, j) {
                PskPart::Data(index) => data_interleaved[index],
                PskPart::Header(index) => header_interleaved[index],
                PskPart::Usf(index) => usf[index],
                PskPart::Q(index) if header == HeaderType::Type1 => Q_TYPE1[index],
                PskPart::Q(_) => 0,
            };
        }
        swap(&mut burst[..]);
    }
    output
}

/// The reason [`pdtch_egprs_decode`] decodes no block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EgprsDecodeError {
    /// Neither [`PDTCH_BURSTS_BITS`] nor [`EGPRS_BURSTS_BITS`] soft bits.
    Length { actual: usize },
    /// No header type's parity check passed.
    Header,
    /// The header's Coding and Puncturing Scheme field names MCS-0 or a reserved
    /// value.
    Cps { cps: u8 },
}

impl fmt::Display for EgprsDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length { actual } => write!(f, "{actual} soft bits are no EGPRS block"),
            Self::Header => write!(f, "no EGPRS header passed its parity check"),
            Self::Cps { cps } => write!(f, "CPS value {cps} names no MCS-1 to MCS-9 coding"),
        }
    }
}

impl std::error::Error for EgprsDecodeError {}

/// The result of [`pdtch_egprs_decode`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EgprsDecoded {
    /// The MCS the header names.
    pub mcs: Mcs,
    /// The uplink block, [`Mcs::uplink_bytes`] long, or `None` if a data block's parity
    /// check failed. Spare bits of the last byte are 0.
    pub block: Option<Vec<u8>>,
    /// Sent data bits that disagree with the decoder's best path; an unknown soft bit
    /// of 0 counts as an error. When the first data block of MCS-7 to MCS-9 fails its
    /// parity check, the second isn't decoded and isn't counted.
    pub bit_errors: u32,
    /// Sent data bits compared: 372, 1248, or 612 for each MCS-7 to MCS-9 data block
    /// decoded. The header isn't counted.
    pub total_bits: u32,
}

/// Header and data soft bits, unmapped from the bursts.
struct Received {
    header: [i8; MAX_HEADER_CODED],
    data: [i8; PSK_DATA_BITS],
}

fn unmap_gmsk(bursts: &[i8]) -> Received {
    let bursts: &[i8; PDTCH_BURSTS_BITS] = bursts.try_into().expect("checked length");
    let mut interleaved = [0i8; XCCH_CODED_BITS];
    let (data, _) = interleaved.as_chunks_mut::<XCCH_BURST_DATA_BITS>();
    let (bursts, _) = bursts.as_chunks::<XCCH_BURST_BITS>();
    for (data, burst) in data.iter_mut().zip(bursts) {
        // The stealing flags q(0) to q(7) aren't read.
        *data = xcch_burst_unmap(burst).0;
    }
    let coded = gmsk_deinterleaved(&interleaved);
    let header_len = 80;
    let mut received = Received {
        header: [0; MAX_HEADER_CODED],
        data: [0; PSK_DATA_BITS],
    };
    received.header[..header_len].copy_from_slice(&coded[..header_len]);
    received.data[..GMSK_DATA_BITS].copy_from_slice(&coded[header_len..]);
    received
}

/// Header bits, and data bits as `mcs` interleaves them. The stealing bits aren't read.
fn unmap_psk(bursts: &[i8], header: HeaderType, mcs: Mcs) -> Received {
    let mut header_interleaved = [0i8; MAX_HEADER_CODED];
    let mut data_interleaved = [0i8; PSK_DATA_BITS];
    let (bursts, _) = bursts.as_chunks::<PSK_BURST_BITS>();
    for (b, burst) in bursts.iter().enumerate() {
        let mut burst = *burst;
        swap(&mut burst[..]);
        for (j, soft) in burst.iter().enumerate() {
            match psk_part(header, false, b, j) {
                PskPart::Data(index) => data_interleaved[index] = *soft,
                PskPart::Header(index) => header_interleaved[index] = *soft,
                PskPart::Usf(_) | PskPart::Q(_) => {}
            }
        }
    }
    let header_len = if header == HeaderType::Type2 {
        136
    } else {
        160
    };
    let mut received = Received {
        header: [0; MAX_HEADER_CODED],
        data: [0; PSK_DATA_BITS],
    };
    for k in 0..header_len {
        received.header[k] = header_interleaved[header_position(header, false, k)];
    }
    let data_len = mcs.data_coded_bits() * mcs.data_blocks();
    for (k, soft) in received.data[..data_len].iter_mut().enumerate() {
        *soft = data_interleaved[data_position(mcs, k)];
    }
    received
}

/// Decodes an uplink header, or returns `None` if its parity check fails.
fn uplink_header(header: HeaderType, coded: &[i8]) -> Option<[u8; MAX_HEADER]> {
    let code = header.code(false).code();
    let bits = header.uplink_bits() + HEADER_PARITY;
    let mut full = [0i8; MAX_HEADER_CODED];
    let full = &mut full[..3 * bits];
    match header.puncturing(false) {
        Some(puncturing) => depunctured(coded, puncturing, full),
        // The last coded bit is sent twice; the second copy isn't read.
        None => full.copy_from_slice(&coded[..full.len()]),
    }
    let mut uncoded = [0u8; MAX_HEADER];
    conv::decode(code, full, &mut uncoded[..bits]).expect("the sizes are fixed");
    let (data, parity) = uncoded[..bits].split_at(header.uplink_bits());
    MCS_CRC8_HDR
        .check_bits(data, parity)
        .expect("the sizes are fixed")
        .then_some(uncoded)
}

/// Decodes one data block: its bits, if the parity check passes, and the bit errors.
fn uplink_data(mcs: Mcs, puncturing: Puncturing, received: &[i8]) -> (Option<[u8; MAX_DATA]>, u32) {
    let code = mcs.data_code().code();
    let puncturing = mcs.puncturing(puncturing);
    let mut full = [0i8; MAX_DATA_CODED];
    let full = &mut full[..puncturing.len()];
    depunctured(received, puncturing, full);
    let bits = mcs.data_bits() + DATA_PARITY;
    let mut uncoded = [0u8; MAX_DATA];
    conv::decode(code, full, &mut uncoded[..bits]).expect("the sizes are fixed");
    let mut recoded = [0u8; MAX_DATA_CODED];
    let len = conv::encode(code, &uncoded[..bits], &mut recoded).expect("the sizes are fixed");
    // Bits that weren't sent aren't errors.
    let errors = recoded[..len]
        .iter()
        .zip(full.iter())
        .zip(puncturing)
        .filter(|((bit, soft), punctured)| {
            !**punctured && !matches!((**bit, **soft), (1, ..0) | (0, 1..))
        })
        .count() as u32;
    let (data, parity) = uncoded[..bits].split_at(mcs.data_bits());
    let passed = MCS_CRC12
        .check_bits(data, parity)
        .expect("the sizes are fixed");
    (passed.then_some(uncoded), errors)
}

/// Decodes four uplink bursts of soft bits: [`PDTCH_BURSTS_BITS`] for MCS-1 to MCS-4,
/// [`EGPRS_BURSTS_BITS`] for MCS-5 to MCS-9.
///
/// The header type comes from the parity check, not the stealing bits: for 8PSK
/// bursts, as C does, the MCS-5 and MCS-6 header is tried first, then the MCS-7 to
/// MCS-9 one. The header's CPS field then gives the MCS and puncturing.
pub fn pdtch_egprs_decode(bursts: &[i8]) -> Result<EgprsDecoded, EgprsDecodeError> {
    let (header, header_bits, received) = match bursts.len() {
        PDTCH_BURSTS_BITS => {
            let received = unmap_gmsk(bursts);
            let bits = uplink_header(HeaderType::Type3, &received.header[..80])
                .ok_or(EgprsDecodeError::Header)?;
            (HeaderType::Type3, bits, Some(received))
        }
        EGPRS_BURSTS_BITS => {
            let type2 = unmap_psk(bursts, HeaderType::Type2, Mcs::Mcs5);
            if let Some(bits) = uplink_header(HeaderType::Type2, &type2.header[..136]) {
                (HeaderType::Type2, bits, Some(type2))
            } else {
                let type1 = unmap_psk(bursts, HeaderType::Type1, Mcs::Mcs7);
                let bits = uplink_header(HeaderType::Type1, &type1.header[..160])
                    .ok_or(EgprsDecodeError::Header)?;
                // Data interleaving differs between MCS-7 and MCS-8 or MCS-9.
                (HeaderType::Type1, bits, None)
            }
        }
        actual => return Err(EgprsDecodeError::Length { actual }),
    };
    let header_len = header.uplink_bits();
    let mut block = vec![0u8; 160];
    set_block_bits(&mut block, 0, &header_bits[..header_len]);
    let cps = field(&block, header.uplink_cps(), header.cps_width());
    let (mcs, puncturing) = header.cps(cps).ok_or(EgprsDecodeError::Cps { cps })?;
    let received = match received {
        Some(received) => received,
        None => unmap_psk(bursts, header, mcs),
    };
    block.truncate(mcs.uplink_bytes());
    let coded_bits = mcs.data_coded_bits();
    let (mut bit_errors, mut total_bits) = (0, 0);
    for index in 0..mcs.data_blocks() {
        let coded = &received.data[index * coded_bits..(index + 1) * coded_bits];
        let (data, errors) = uplink_data(mcs, puncturing[index], coded);
        bit_errors += errors;
        total_bits += coded_bits as u32;
        let Some(data) = data else {
            return Ok(EgprsDecoded {
                mcs,
                block: None,
                bit_errors,
                total_bits,
            });
        };
        let start = header_len + index * mcs.data_bits();
        set_block_bits(&mut block, start, &data[..mcs.data_bits()]);
    }
    Ok(EgprsDecoded {
        mcs,
        block: Some(block),
        bit_errors,
        total_bits,
    })
}

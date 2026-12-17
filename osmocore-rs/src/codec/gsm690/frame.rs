// SPDX-License-Identifier: GPL-3.0-or-later

//! AMR codec modes and the AMR core frames of 3GPP TS 26.101: speech and comfort noise.

/// An AMR codec mode: frame types 0 to 7 of 3GPP TS 26.101 table 1a. C passes these as
/// the numbers in its `codec` arrays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum AmrMode {
    /// AMR 4.75 kbit/s.
    Mr475 = 0,
    /// AMR 5.15 kbit/s.
    Mr515 = 1,
    /// AMR 5.90 kbit/s.
    Mr59 = 2,
    /// AMR 6.70 kbit/s.
    Mr67 = 3,
    /// AMR 7.40 kbit/s.
    Mr74 = 4,
    /// AMR 7.95 kbit/s.
    Mr795 = 5,
    /// AMR 10.2 kbit/s.
    Mr102 = 6,
    /// AMR 12.2 kbit/s.
    Mr122 = 7,
}

impl AmrMode {
    /// Every mode, slowest first.
    pub const ALL: [Self; 8] = [
        Self::Mr475,
        Self::Mr515,
        Self::Mr59,
        Self::Mr67,
        Self::Mr74,
        Self::Mr795,
        Self::Mr102,
        Self::Mr122,
    ];

    /// The mode with frame type `index`, or `None` above 7.
    pub const fn from_index(index: u8) -> Option<Self> {
        if index < 8 {
            Some(Self::ALL[index as usize])
        } else {
            None
        }
    }

    /// The frame type, 0 to 7.
    pub const fn index(self) -> u8 {
        self as u8
    }

    /// Speech bits in a frame of this mode: 95 for 4.75 kbit/s up to 244 for 12.2.
    pub const fn bits(self) -> usize {
        [95, 103, 118, 134, 148, 159, 204, 244][self as usize]
    }

    /// Bytes of a frame of this mode, with the last one padded with zero bits.
    pub const fn bytes(self) -> usize {
        self.bits().div_ceil(8)
    }
}

/// An AMR speech frame: the AMR core frame bits d(0) to d(Kd - 1) of 3GPP TS 26.101,
/// most important first, packed most significant bit first. This is the octet-aligned
/// payload of RFC 4867 without its header, and C's `tch_data`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AmrFrame {
    mode: AmrMode,
    data: [u8; AMR_MAX_BYTES],
}

/// Bytes of the largest AMR frame, 12.2 kbit/s.
pub const AMR_MAX_BYTES: usize = 31;

impl AmrFrame {
    /// A frame of `mode`, or `None` unless `data` is [`AmrMode::bytes`] long. The padding
    /// bits of the last byte are cleared: the channel doesn't carry them.
    pub fn new(mode: AmrMode, data: &[u8]) -> Option<Self> {
        if data.len() != mode.bytes() {
            return None;
        }
        let mut frame = [0u8; AMR_MAX_BYTES];
        frame[..data.len()].copy_from_slice(data);
        let padding = 8 * mode.bytes() - mode.bits();
        frame[mode.bytes() - 1] &= 0xffu8 << padding;
        Some(Self { mode, data: frame })
    }

    /// Packs `bits`, one bit per byte, into a frame of `mode`.
    pub(crate) fn from_bits(mode: AmrMode, bits: &[u8]) -> Self {
        debug_assert_eq!(bits.len(), mode.bits());
        let mut data = [0u8; AMR_MAX_BYTES];
        for (index, bit) in bits.iter().enumerate() {
            data[index / 8] |= bit << (7 - index % 8);
        }
        Self { mode, data }
    }

    /// The frame's bits, one per byte.
    pub(crate) fn bits(&self) -> impl Iterator<Item = u8> + '_ {
        (0..self.mode.bits()).map(|index| (self.data[index / 8] >> (7 - index % 8)) & 1)
    }

    /// The codec mode.
    pub fn mode(&self) -> AmrMode {
        self.mode
    }

    /// The frame's bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.data[..self.mode.bytes()]
    }
}

/// Bytes of an AMR comfort noise (SID) frame.
pub const AMR_SID_BYTES: usize = 5;
/// Comfort noise parameter bits s(1) to s(35) in a SID frame.
pub const AMR_SID_PARAMETER_BITS: usize = 35;

/// An AMR comfort noise frame, frame type 8 of 3GPP TS 26.101 clause 4.2.3: 35 comfort
/// noise bits, the SID type indicator (STI) and the 3-bit mode indication, least
/// significant bit first, packed into five bytes like an [`AmrFrame`]. A SID_FIRST has
/// STI 0 and no comfort noise; a SID_UPDATE has STI 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AmrSidFrame([u8; AMR_SID_BYTES]);

impl AmrSidFrame {
    /// A SID_FIRST frame for a channel in `mode`.
    pub fn first(mode: AmrMode) -> Self {
        Self::new(&[0; AMR_SID_PARAMETER_BITS], false, mode)
    }

    /// A SID_UPDATE frame carrying `comfort_noise`, one bit per byte, for a channel in
    /// `mode`. Returns `None` unless every byte is 0 or 1.
    pub fn update(comfort_noise: &[u8; AMR_SID_PARAMETER_BITS], mode: AmrMode) -> Option<Self> {
        comfort_noise
            .iter()
            .all(|bit| *bit <= 1)
            .then(|| Self::new(comfort_noise, true, mode))
    }

    fn new(parameters: &[u8; AMR_SID_PARAMETER_BITS], update: bool, mode: AmrMode) -> Self {
        let mode = mode.index();
        let tail = [u8::from(update), mode & 1, (mode >> 1) & 1, (mode >> 2) & 1];
        let mut data = [0u8; AMR_SID_BYTES];
        for (index, bit) in parameters.iter().chain(&tail).enumerate() {
            data[index / 8] |= bit << (7 - index % 8);
        }
        Self(data)
    }

    /// The frame in `data`, as RFC 4867's octet-aligned payload carries it. The padding
    /// bit after the mode indication is cleared.
    pub fn from_bytes(data: &[u8; AMR_SID_BYTES]) -> Self {
        let mut data = *data;
        data[AMR_SID_BYTES - 1] &= 0xfe;
        Self(data)
    }

    fn bit(&self, index: usize) -> u8 {
        (self.0[index / 8] >> (7 - index % 8)) & 1
    }

    /// Whether this is a SID_UPDATE, from the STI.
    pub fn is_update(&self) -> bool {
        self.bit(AMR_SID_PARAMETER_BITS) == 1
    }

    /// The mode indication: the codec mode of the speech the comfort noise replaces.
    pub fn mode_indication(&self) -> AmrMode {
        let mode = (0..3).fold(0, |mode, bit| {
            mode | self.bit(AMR_SID_PARAMETER_BITS + 1 + bit) << bit
        });
        AmrMode::ALL[usize::from(mode)]
    }

    /// The frame's bytes.
    pub fn as_bytes(&self) -> &[u8; AMR_SID_BYTES] {
        &self.0
    }
}

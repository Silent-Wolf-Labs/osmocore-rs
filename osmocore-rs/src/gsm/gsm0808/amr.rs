// SPDX-License-Identifier: GPL-3.0-or-later

//! AMR modes and the preferred configurations of 3GPP TS 28.062.

codes! {
    /// A mode of the narrowband AMR codec, by its bit rate in kbit/s. The codes number the
    /// bits of a mode set in the Multi-Rate Configuration of 3GPP TS 44.018.
    pub enum AmrMode {
        0x00 Mr475 = "4.75",
        0x01 Mr515 = "5.15",
        0x02 Mr590 = "5.90",
        0x03 Mr670 = "6.70",
        0x04 Mr740 = "7.40",
        0x05 Mr795 = "7.95",
        0x06 Mr102 = "10.2",
        0x07 Mr122 = "12.2",
    }
}

/// A codec type of narrowband AMR. They differ in the configurations they can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmrCodec {
    /// FR_AMR, full rate speech version 3.
    Fr,
    /// HR_AMR, half rate speech version 3. It has no 10.2 or 12.2 kbit/s mode.
    Hr,
    /// OHR_AMR, half rate speech version 6.
    Ohr,
}

impl AmrCodec {
    /// The configurations that aren't reserved (3GPP TS 48.008 3.2.2.103).
    pub const fn configurations(self) -> AmrConfigurations {
        AmrConfigurations(match self {
            Self::Fr | Self::Ohr => 0x57ff,
            Self::Hr => 0x073f,
        })
    }
}

/// A set of AMR modes, with bit 0 for [`AmrMode::Mr475`] up to bit 7 for
/// [`AmrMode::Mr122`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AmrModes(pub u8);

impl AmrModes {
    /// Whether the set has this mode.
    pub const fn contains(self, mode: AmrMode) -> bool {
        self.0 >> mode.code() & 1 == 1
    }

    /// How many modes the set has.
    pub const fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    /// Whether the set has no mode.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The modes, from the lowest rate.
    pub fn iter(self) -> impl Iterator<Item = AmrMode> {
        AmrMode::ALL
            .iter()
            .copied()
            .filter(move |mode| self.contains(*mode))
    }

    const fn is_subset(self, other: Self) -> bool {
        self.0 & !other.0 == 0
    }
}

impl FromIterator<AmrMode> for AmrModes {
    fn from_iter<I: IntoIterator<Item = AmrMode>>(modes: I) -> Self {
        Self(
            modes
                .into_iter()
                .fold(0, |set, mode| set | 1 << mode.code()),
        )
    }
}

/// A set of preferred AMR configurations, S0 to S15 in bits 0 to 15. Each configuration is
/// an active set of one to four modes (3GPP TS 28.062 table 7.11.3.1.3-2).
///
/// ```
/// use osmocore_rs::gsm::gsm0808::{AmrCodec, AmrConfigurations, AmrMode, AmrModes};
///
/// // A BSS that has these three modes enabled can offer four configurations.
/// let modes = [AmrMode::Mr475, AmrMode::Mr590, AmrMode::Mr740];
/// let offered = AmrConfigurations::within(modes.into_iter().collect(), AmrCodec::Hr);
/// assert_eq!(offered.numbers().collect::<Vec<_>>(), [0, 1, 2, 4, 8]);
///
/// // An MSC that picks configuration 8 gets 4.75 and 5.90 kbit/s.
/// let active = AmrConfigurations(1 << 8).active_set(AmrCodec::Hr).unwrap();
/// assert_eq!(active, AmrModes::from_iter([AmrMode::Mr475, AmrMode::Mr590]));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AmrConfigurations(pub u16);

impl AmrConfigurations {
    /// The modes of configuration `number`, or `None` if it's reserved for this codec type.
    pub const fn modes_of(number: u8, codec: AmrCodec) -> Option<AmrModes> {
        if number > 15 || codec.configurations().0 >> number & 1 == 0 {
            return None;
        }
        Some(AmrModes(match (number, codec) {
            (0, _) => 0b0000_0001,
            // HR_AMR leaves out the 12.2 kbit/s mode here.
            (1, AmrCodec::Hr) => 0b0001_0101,
            (1, _) => 0b1001_0101,
            (2, _) => 0b0000_0100,
            (3, _) => 0b0000_1000,
            (4, _) => 0b0001_0000,
            (5, _) => 0b0010_0000,
            (6, _) => 0b0100_0000,
            (7, _) => 0b1000_0000,
            (8, _) => 0b0000_0101,
            (9, _) => 0b0000_1101,
            (10, _) => 0b0001_1101,
            (12, _) => 0b0100_1101,
            (14, _) => 0b1010_0101,
            _ => return None,
        }))
    }

    /// Every configuration of this codec type that has only modes in `modes`.
    pub fn within(modes: AmrModes, codec: AmrCodec) -> Self {
        Self(
            (0..16).fold(0, |set, number| match Self::modes_of(number, codec) {
                Some(needed) if needed.is_subset(modes) => set | 1 << number,
                _ => set,
            }),
        )
    }

    /// The numbers of the configurations in the set.
    pub fn numbers(self) -> impl Iterator<Item = u8> {
        (0..16).filter(move |number| self.0 >> number & 1 == 1)
    }

    /// The configurations of the set that aren't reserved for this codec type.
    pub const fn valid(self, codec: AmrCodec) -> Self {
        Self(self.0 & codec.configurations().0)
    }

    /// The active set of modes these configurations select, ignoring reserved ones. `None`
    /// if they select no mode, or more than the four an active set can have.
    ///
    /// One configuration selects its modes. Several select the modes of all of them, but S8
    /// to S15 don't count next to S0 to S7, as in libosmocore.
    pub fn active_set(self, codec: AmrCodec) -> Option<AmrModes> {
        Some(self.all_modes(codec)).filter(|modes| (1..=4).contains(&modes.len()))
    }

    /// What [`active_set`](Self::active_set) selects, however many modes that is.
    pub(crate) fn all_modes(self, codec: AmrCodec) -> AmrModes {
        let valid = self.valid(codec);
        let deciding = match valid.0 & 0xff {
            0 => valid,
            low => Self(low),
        };
        AmrModes(
            deciding
                .numbers()
                .filter_map(|number| Self::modes_of(number, codec))
                .fold(0, |set, modes| set | modes.0),
        )
    }
}

use osmocore_rs::base::{
    bcd::BcdError, bits::BitError, bitvec::BitVecError, conv::ConvError, crc::CrcError,
    hexparse::HexParseError, msgb::MsgbError,
};
use osmocore_rs::coding::gsm0503::BlockLengthError;
use osmocore_rs::gsm::gsm0808::ElementLengthError;
use std::error::Error;

#[test]
fn errors_convert_to_a_boxed_error() {
    let errors: [Box<dyn Error + Send + Sync>; 9] = [
        BcdError::NoSpace.into(),
        BitError::InputTooShort.into(),
        BitVecError::TooManyBits.into(),
        ConvError::NoSurvivor.into(),
        CrcError::InvalidWidth.into(),
        HexParseError.into(),
        MsgbError::NotEnoughTailroom.into(),
        BlockLengthError(24).into(),
        ElementLengthError(5).into(),
    ];
    let texts = errors.map(|error| error.to_string());
    assert_eq!(
        texts,
        [
            "output is too short for the digits",
            "input is too short for the bits",
            "too many bits for one operation",
            "no path survived decoding",
            "CRC width is not supported",
            "invalid hexadecimal text, or too long for the output",
            "not enough tailroom in the message buffer",
            "no block of this channel has 24 bytes",
            "the element can't have 5 octets",
        ]
    );
}

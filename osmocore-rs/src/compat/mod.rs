// SPDX-License-Identifier: GPL-3.0-or-later

//! Safe Rust adapters for selected C contracts and conformance inspection.
//!
//! See the [compatibility guide](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/osmocore-rs/src/compat/README.md)
//! for adapter families, preferred APIs, feature availability and safety boundaries.

/// Recorded A5 cipher compatibility contracts.
pub mod a5;

/// Recorded authentication compatibility contracts.
pub mod auth;

/// Recorded base64 compatibility contracts.
pub mod base64;

/// Recorded BCD compatibility contracts.
pub mod bcd;

/// Recorded bitvec compatibility contracts.
pub mod bitvec;

/// Recorded BSSLAP (3GPP TS 48.071) compatibility contracts.
pub mod bsslap;

/// Recorded BSSMAP-LE compatibility contracts, of the elements that BSSMAP has, too.
pub mod bssmap_le;

/// Recorded AMR codec compatibility contracts.
pub mod codec;

/// Recorded convolutional coding compatibility contracts.
pub mod conv;

/// Recorded CRC compatibility contracts.
pub mod crc;

/// Recorded FSM compatibility contracts.
pub mod fsm;

/// Recorded 3GPP TS 23.032 geographical area compatibility contracts.
pub mod gad;

/// Recorded GEA cipher compatibility contracts.
pub mod gea;

/// Recorded GSM 05.02 compatibility contracts.
pub mod gsm0502;

/// Recorded GSM 05.03 compatibility contracts.
pub mod gsm0503;

/// Recorded BSSMAP (GSM 08.08) compatibility contracts.
pub mod gsm0808;

/// Recorded 3GPP TS 23.003 identity compatibility contracts.
pub mod gsm23003;

/// Recorded 3GPP TS 23.236 NRI compatibility contracts.
pub mod gsm23236;

/// Recorded 3GPP TS 29.205 Global Call Reference compatibility contracts.
pub mod gsm29205;

/// Recorded 3GPP TS 24.008 identity encoding compatibility contracts.
pub mod gsm48;

/// Recorded 3GPP TS 24.008 BCD number compatibility contracts.
pub mod gsm48_ie;

/// Recorded gsm_utils compatibility contracts.
pub mod gsm_utils;

/// Recorded GSMTAP compatibility contracts.
pub mod gsmtap;

/// Recorded KASUMI compatibility contracts.
pub mod kasumi;

/// Recorded key derivation compatibility contracts.
#[cfg(feature = "auth")]
pub mod kdf;

/// Recorded msgb compatibility contracts.
pub mod msgb;

/// Recorded prim compatibility contracts.
pub mod prim;

/// Recorded sockaddr_str compatibility contracts.
pub mod sockaddr_str;

/// Recorded strrb compatibility contracts.
pub mod strrb;

/// Recorded tdef compatibility contracts.
pub mod tdef;

/// Recorded timer compatibility contracts.
pub mod timer;

/// Recorded TLV compatibility contracts.
pub mod tlv;

/// Recorded use_count compatibility contracts.
pub mod use_count;

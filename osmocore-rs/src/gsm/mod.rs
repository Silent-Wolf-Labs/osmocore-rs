// SPDX-License-Identifier: GPL-3.0-or-later

//! GSM utilities, the counterpart of libosmocore's `src/gsm`: TDMA frames and paging
//! ([`gsm0502`]), bands, power, time and 7-bit coding ([`gsm_utils`]), A5 and GEA
//! ciphers on KASUMI ([`a5`], [`gea`] and [`kasumi`]), GSM and UMTS authentication
//! ([`auth`], [`comp128`] and, with the `auth` feature, `milenage` and `tuak`), key
//! derivation (`kdf`, with the `auth` feature), 3GPP TS 23.003 subscriber and network
//! identities ([`gsm23003`]) and their 3GPP TS 24.008 encodings ([`gsm48`]), 3GPP TS 23.236
//! Network Resource Indicators for pooling ([`gsm23236`]), 3GPP TS 24.008 BCD numbers
//! ([`gsm48_ie`]), BSSMAP on the A interface ([`gsm0808`]), the Global Call Reference of
//! 3GPP TS 29.205 ([`gsm29205`]), geographical areas ([`gad`]), BSSLAP between a BSC and an
//! SMLC ([`bsslap`]) and the BSSMAP-LE that carries it ([`bssmap_le`]), and TLV messages
//! ([`tlv`]).

pub mod a5;
pub mod auth;
pub mod bsslap;
pub mod bssmap_le;
pub mod comp128;
pub mod gad;
pub mod gea;
pub mod gsm0502;
pub mod gsm0808;
pub mod gsm23003;
pub mod gsm23236;
pub mod gsm29205;
pub mod gsm48;
pub mod gsm48_ie;
pub mod gsm_utils;
pub mod kasumi;
#[cfg(feature = "auth")]
pub mod kdf;
#[cfg(feature = "auth")]
pub mod milenage;
pub mod tlv;
#[cfg(feature = "auth")]
pub mod tuak;

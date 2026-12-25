# Changelog

## [Unreleased]

### Fixed

- `base::bits::unpack_into` with zero bits returns 0 and touches neither slice. It
  used to write the first source bit and return 1, as libosmocore did before its fix
  36e92721, or return a capacity error for an empty slice.

### Added

- `gsm::comp128` with COMP128 v1, v2 and v3, and `gsm::auth` with the `Ki` and `Kc` key
  types, `GsmAlgorithm` and XOR-2G, giving SRES and Kc for a GSM subscriber. Results
  match libosmocore.
- UMTS authentication in `gsm::auth`: `UmtsSubscriber` generates vectors and resyncs
  from AUTS with Milenage or XOR-3G, with SQN and IND handling. Also the `K`, `Op`, `Opc`,
  `Ck` and `Ik` key types, the C2 to C5 conversions, algorithm names and XOR-3G for GSM
  subscribers.
- `gsm::milenage`: the Milenage functions f1 to f5*, OPc derivation, AUTS and the USIM's
  AUTN check. It needs the new `auth` feature, which adds the RustCrypto `aes` crate.
- `compat::auth`: C's `osmo_auth_gen_vec2`, `osmo_auth_gen_vec_auts2`, name helpers and
  key conversions, with C's structs, status codes and SQN changes.
- `gsm::kasumi`: the KASUMI block cipher and the KGCORE keystream. Also
  `compat::kasumi` with C's `_kasumi`, `_kasumi_key_expand` and `_kasumi_kgcore`.
- A5/3 and A5/4 in `gsm::a5`, from a frame number or a raw count. `compat::a5::osmo_a5`
  generates them too.
- `gsm::gea`: the GEA3 and GEA4 GPRS ciphers, the UI and I frame inputs and
  `GprsAlgorithm`. Also `compat::gea` with C's `gprs_cipher_run` and helpers.
- `gsm::tuak`: the TUAK functions f1 to f5*, with every output length TUAK defines,
  TOPc derivation and AUTS. `UmtsAlgorithm::Tuak` and `compat::auth` generate TUAK
  vectors and resync, and `ResLength::Sixteen` gives TUAK's 16-byte RES. The `auth`
  feature now also adds the RustCrypto `keccak` crate.
- `gsm::kdf`: Kc128 for A5/4 and GEA4, and the LTE K_ASME, K_eNB, NH and NAS keys, on
  the 3GPP generic key derivation function. Also `compat::kdf` with C's `osmo_kdf_*`. The
  `auth` feature now also adds the RustCrypto `hmac` and `sha2` crates.
- `osmo_auc_gen` example, which prints authentication vectors and resynchronizes from
  AUTS as libosmocore's `osmo-auc-gen` utility does, with the same options and output.
  It needs the `auth` feature.
- `gsm::gsm23003`: the identities of 3GPP TS 23.003. IMSI, MSISDN and IMEI checks, the
  `Mcc`, `Mnc`, `Plmn`, `Lai`, `Rai`, `Cgi`, `CgiPs`, `Sai`, `RncId`, `MmeId` and `Gummei`
  types with libosmocore's names and order, and the home network and MME domain names.
  Also `compat::gsm23003` with C's structs, names, comparisons and domain functions.
- `gsm::gsm48`: the identity encodings of 3GPP TS 24.008. The PLMN in BCD, the LAI and RAI
  as bytes, and `MobileIdentity`, an IMSI, IMEI, IMEISV or TMSI that encodes, decodes,
  prints and orders as libosmocore's, and is found in Complete Layer 3 messages. Also
  `compat::gsm48` with C's legacy routing area, Mobile Identity struct and functions, and
  `osmo_plmn_to_bcd` and `osmo_plmn_from_bcd` in `compat::gsm23003`. `gsm::kdf::kasme`
  takes a PLMN's `Plmn::to_bcd`.
- `gsm::gsm48_ie`: the BCD numbers of 3GPP TS 24.008, as in the called, calling and
  connected party numbers. `BcdNumber` holds the digits, `*`, `#`, `a`, `b` and `c`, and
  encodes and decodes the IE's length byte, header and digits as libosmocore does. Also
  `compat::gsm48_ie` with C's `gsm48_encode_bcd_number`, `gsm48_decode_bcd_number2` and
  `gsm48_decode_bcd_number`.
- `gsm::gsm0808`: the protocol part of BSSMAP (GSM 08.08, 3GPP TS 48.008), between a BSC
  and an MSC. `BSSMAP_ELEMENTS` and `FIELD_ELEMENTS` hold the formats of its elements for
  `gsm::tlv`, and `MessageType`, `ElementId`, `CauseCode` and the LCLS, speech and
  encryption enums their codes and names. `Cause` and `Diagnostics` read those elements.
  Also `compat::gsm0808` with C's names and cause functions. Elements that libosmocore's
  tables give the wrong length parse as the specification has them.
- Cell identifiers in `gsm::gsm0808`: `CellIdentifier` and `CellIdentifierList` encode,
  decode, print and compare every kind libosmocore does, and convert to and from a CGI.
  `CellIdentifierListSegment` and `SegmentCells` are the lists of group calls in the
  specification's layout, which libosmocore doesn't write or read. Also
  `gsm::gsm23003::LacCi`, and the C functions in `compat::gsm0808`.
- The elements that describe a channel in `gsm::gsm0808`: `ChannelType`, `SpeechCodec` and
  `SpeechCodecList`, `EncryptionInformation`, `AoipTransportAddress`, `CallIdentifier`,
  `Lcls`, and the chosen and current channel. `AmrConfigurations` converts the preferred
  AMR configurations of 3GPP TS 28.062 to and from modes, and unlike libosmocore offers
  only those the modes cover. Also the C functions in `compat::gsm0808`.
- BSSMAP messages about a connection in `gsm::gsm0808`: complete layer 3, reset, clear,
  cipher mode, classmark, SAPI "n" reject, assignment, paging, common ID and LCLS, and
  `Dtap`. Also C's builders in `compat::gsm0808`. A message that its length octet can't count
  is an error, and CIPHER MODE COMPLETE follows the specification, unlike libosmocore and
  osmo-msc (LB-077).
- BSSMAP handover messages in `gsm::gsm0808`: required and its reject, request and its
  acknowledge, command, detect, succeeded, complete, failure and performed, and
  `OldBssToNewBssInformation`. Also C's builders in `compat::gsm0808`, and
  `compat::gsm48::OsmoGsm48Classmark`. The RR cause, Classmark 1 and chosen channel are as
  the specification has them, unlike libosmocore's (LB-082 to LB-085).
- Voice group and broadcast calls (VGCS and VBS) in `gsm::gsm0808`: `GroupCallReference`,
  `RequestPriority`, `VgcsFeatureFlags`, `DataIdentity`, `TalkerIdentity`, `VstkRand` and the
  other elements, and the setup, assignment, uplink, area cell info, SMS and notification data
  messages. Also `gsm::auth::Vstk`, and C's functions in `compat::gsm0808`. Four messages that
  libosmocore builds wrong are as the specification has them (LB-086 to LB-089), and so are
  the elements with additional octets that it refuses (LB-091).
- Location services messages in `gsm::gsm0808`: `PerformLocationRequest`,
  `PerformLocationResponse` and `PerformLocationAbort`, with `LocationType` and `LcsCause`.
  Also C's builders in `compat::gsm0808`, and the functions of the two elements in
  `compat::bssmap_le`. Additional octets and the GANSS positioning methods, which
  libosmocore refuses, are read (LB-097, LB-098).
- `gsm::gad`: the geographical areas of 3GPP TS 23.032, with `Area`, `Point`, `Uncertainty`
  and `Shape`, and `compat::gad` with C's functions. Unlike libosmocore's, the poles aren't
  at the equator and western longitudes have the right codes (LB-092, LB-093), and a high
  accuracy point with uncertainty ellipse has 13 octets (LB-094).
- `gsm::bsslap`: BSSLAP (3GPP TS 48.071), in which a BSC tells an SMLC the timing advance of a
  mobile station, with `Message` and the element formats, and `compat::bsslap` with C's
  functions. A Reset with a Location Area Code, TFI or RRLP element, which libosmocore
  refuses, is read (LB-100, LB-101).
- `gsm::bssmap_le`: BSSMAP-LE (3GPP TS 49.031), in which a BSC asks an SMLC where a mobile
  station is, with `Message` and the element formats, and C's functions in
  `compat::bssmap_le`. Messages with multilateration elements, nearly all of which libosmocore
  refuses, are read (LB-106).
- `gsm::gsm0808::QualityOfService`, `LcsClientType` and `gsm::gad::AltitudeUncertainty`, for
  location requests of BSSMAP and BSSMAP-LE.
- `gsm::gsm48::ChannelDescription`: the Channel Description of 3GPP TS 44.018.
- `gsm::auth::Kc128`, which no longer needs the `auth` feature. `gsm::kdf::Kc128` is the same
  type.
- `gsm::gsm29205`: the Global Call Reference of 3GPP TS 29.205, and `compat::gsm29205`
  with C's `osmo_enc_gcr`, `osmo_dec_gcr` and `osmo_gcr_eq`.
- `gsm::tlv::TlvDefinition::set` is now a `const fn`, for tables in a `static`.
- `gsm::gsm23236`: the Network Resource Indicators of 3GPP TS 23.236, for MSC and SGSN
  pooling. `tmsi_nri` and `set_tmsi_nri` read and write the NRI in a TMSI, `NriRanges`
  keeps a node's NRI ranges as libosmocore's list does, and `limit_tmsi` gives a TMSI one
  of its NRIs. Where no NRI of the list fits the bit length, `limit` returns `None`, and
  the list's text has the commas libosmocore's leaves out. Also `compat::gsm23236` with
  C's functions and VTY parsers.
- `coding::gsm0503::Gsm0503Code`: all 45 convolutional codes of GSM 05.03, for TCH,
  CSD, RACH, SCH, GPRS, AMR and EGPRS, as `base::conv` codes that encode and decode as
  libosmocore's do. Also the parity codes `CS234_CRC16`, `MCS_CRC8_HDR`, `MCS_CRC12`,
  `RACH_CRC6`, `SCH_CRC10`, `TCH_FR_CRC3`, `TCH_EFR_CRC8`, `AMR_CRC6` and `AMR_CRC14`.
- TCH/F speech and FACCH/F channel coding in `coding::gsm0503`: `tch_fr_encode` and
  `tch_fr_decode` for FR in either bit order, EFR and stolen FACCH blocks, and
  `tch_fr_facch_encode` and `tch_fr_facch_decode`. Also the TCH/F interleaver and burst
  mapping on their own. Results match libosmocore.
- `codec`, for libosmocodec's `src/codec`, with the FR and EFR frame sizes and bit
  orders.
- PDTCH CS-1 to CS-4 (GPRS) channel coding in `coding::gsm0503`: `pdtch_encode` and
  `pdtch_decode` with `PdtchBlock`, `CodingScheme` and `PdtchDecoded`, which picks the
  coding scheme from the stealing flags and returns the USF. Results match
  libosmocore, except that CS-1 returns the USF in the right bit order and spare bits
  decode as 0.
- TCH/H speech and FACCH/H channel coding in `coding::gsm0503`: `tch_hr_encode` and
  `tch_hr_decode` for HR and stolen FACCH blocks, `tch_hr_facch_encode` and
  `tch_hr_facch_decode`, and the TCH/H interleaver and its table. `tch_hr_decode` also
  reports stealing flags that libosmocore ignores, so the second speech block a FACCH/H
  replaces can be discarded. `codec` gains the HR
  frame size and the voiced and unvoiced bit orders. Results match libosmocore.
- RACH and SCH channel coding in `coding::gsm0503`: `rach_encode` and `rach_decode` for
  the 8-bit and 11-bit access bursts with the cell's `Bsic`, and `sch_encode` and
  `sch_decode`. Results match libosmocore, except that an RA or BSIC too large for its
  field is rejected where C would use its low bits.
- AMR in `codec`: `AmrFrameType` and C's names, the bit orders between s-bits and
  d-bits, codec parameters with `AmrParamSet`, the decoder homing frames, and
  `amr_rtp_decode` and `AmrRtpFrame::encode` for octet-aligned RFC 4867 payloads. Also
  `compat::codec` with C's `osmo_amr_*` functions and tables. Results match libosmocore,
  except that a SID frame's mode indication is read least significant bit first, a
  payload too short for its frame is rejected, and reordering takes whole frames only.
- FR, EFR and HR comfort noise in `codec`: `SidClass`, the SID checks, classifiers,
  resets and preening of GSM 06.31, 06.81 and 06.41, the FR silence frame, the HR silence
  frame, the EFR and HR decoder homing frames, and `FrField` for the fields of an FR frame.
  Also C's functions and frames in `compat::codec`. Results match libosmocore.
- `codec::FrEcu`, full rate error concealment from TS 46.011: repeating and muting lost
  speech, and comfort noise through DTX pauses. Also `compat::codec` with C's `osmo_ecu_*`
  functions. Results match libosmocore, except that an invalid SID frame starts or
  restarts comfort noise. This completes `codec`.

### Changed

- **Breaking:** the error enums, and the runtime's `Rejection`, are `#[non_exhaustive]`, so a
  `match` on one needs a `_` arm and later releases can add errors.
- Every public error type now has `Display` and `std::error::Error`, so `?` converts it to a
  boxed error. New are those of `base` (`MsgbError`, `BitError`, `BitVecError`, `BcdError`,
  `HexParseError`, `CrcError` and `ConvError`) and `runtime` (`ControlError`, `SubmitError`,
  `EnqueueError` and `DriverRegistrationError`).
- The `runtime` feature accepts any `mio` 1.x from 1.2.4, instead of only 1.2.4.
- `AmrMode`, `AmrFrame` and `AmrSidFrame` moved to `codec`. `coding::gsm0503` still
  re-exports them, so their paths there keep working.

- `compat::a5::osmo_a5` takes its key as `Option<&[u8]>`, so it can take A5/4's 16
  bytes. It returns -22 for a key shorter than the cipher reads.
- `compat::` no longer reproduces libosmocore bugs. Each is recorded in the new
  libosmocore bug register, `docs/libosmocore-bugs.md`, with its evidence and upstream
  status. For modules released in 0.2.0:
  - `compat::tlv`: `tlv_encode_one` returns `ValueTooLong` for a length its field can't
    hold, and the Tvlv and GAN writers reject lengths and GAN tags from `0x8000`, where
    C truncates them or writes what parses back as something else.
    `osmo_tlvp_merge` keeps each merged length, and `osmo_tlvp_copy` returns a full
    `TlvParsed` copy instead of C's lengths with no values.
  - `compat::gsm_utils::gsm_7bit_decode_n_hdr` decodes no text when the header takes
    every septet, where C's septet count wraps.
  - `GsmTime`'s text and `compat::gsm_utils::osmo_dump_gsmtime` end with the frame
    number modulo 52, where C prints its low byte modulo 52.

## [0.2.0] - 2026-11-08

### Fixed

- `conv::decode` and `osmo_conv_decode_acc` no longer return `ArithmeticOverflow`
  for long unpunctured K=5 and K=7 frames at or near full scale. Path metrics now
  saturate like the C SSE and AVX backends. Affected frames include clean +/-127
  xCCH blocks.

### Changed

- **Breaking:** functional modules are grouped like libosmocore's sources. Import them
  from `base` (C's `src/core`), `gsm` or `coding`: `osmocore_rs::bits` is now
  `osmocore_rs::base::bits`, and the same for `bitvec`, `prbs`, `base64`, `bcd`,
  `hexparse`, `crc`, `conv`, `msgb`, `prim`, `gsmtap`, `time`, `timer`, `tdef`,
  `time_accounting`, `fsm`, `rate_ctr`, `use_count`, `strrb` and `sockaddr_str`.
  `gsm0502`, `gsm_utils`, `a5` and `tlv` are under `gsm`, and `gsm0503` under `coding`.
  Item names are unchanged. `compat::<subsystem>`, `runtime`, `net` and `diagnostics` keep
  their paths, and so do the tracing targets `osmocore_rs::fsm`, `osmocore_rs::timer` and
  `osmocore_rs::gsmtap`.
- `TimerId`, `FsmId`, `FsmDefinitionId` and `RateCtrGroupId` are now `Copy`, `Send`
  and `Sync`, and `TimerScheduler` and `RateCtrRuntime` can move between threads.
  Existing code still compiles, but `.clone()` on these handles now triggers
  Clippy's `clone_on_copy`. `FsmRuntime` and `IoRuntime` stay on one thread.
- `conv::decode` is faster for K=5 and K=7 codes, and so is `xcch_decode`, because
  the compiler now vectorizes the correlation decoder's main loop. Results are
  unchanged. See `docs/benchmarks.md`.
- `TimerScheduler::update` is faster when nothing is due and for small batches,
  because it returns early and reuses its batch buffer, which stays allocated at
  the largest batch size so far. Very large batches are about 2% slower. See
  `docs/benchmarks.md`.
- The 10 largest test fixtures are stored gzip-compressed. Their decompressed
  content and fingerprints are unchanged.

### Added

- `xcch_demo` example, which sends a BCCH System Information block through a noisy
  channel and out as GSMTAP to the gsmtap-rs workbench or Wireshark.
- `Msgb::put_slice` and `Msgb::push_slice`, which append and prepend bytes in one call.
- `gsmtap::GSMTAP_UDP_PORT` and the `gsmtap::message_type` and `gsmtap::channel`
  constants, checked against the C header.
- `bits::to_soft` and `bits::from_soft`, for C's `osmo_ubit2sbit` and `osmo_sbit2ubit`,
  checked against the C library.
- `PrbsState::next_bits`, which reads up to 64 bits as one number.
- `gsm0503::XCCH_STEALING_FLAG_OFFSETS`, where the stealing flags sit in a burst.
- `strrb` module with a ring of recent log strings, checked against the C library.
- `sockaddr_str` module with IP addresses kept as text with a port, checked against the C library.
- `use_count` module with named use counters for one object, checked against the C
  library.
- `a5` module with the A5/0, A5/1 and A5/2 cipher streams, checked against the C
  library.
- `gsm_utils` module with GSM bands, ARFCN and frequency conversion, mobile power
  levels, RxLev, a `GsmTime` type, reduced frame numbers, TLLIs, classmark A5 support,
  RACH parameters and SMS and USSD 7-bit coding with user data header support,
  checked against the C library.
- `tlv` module for parsing, encoding and validating tag-length-value messages, with
  values borrowed from the input and an encoding method on `Msgb` for each format,
  checked against the C library.
- `gsm0503` module with SACCH, SDCCH and BCCH block encoding and soft decoding,
  including bit-error counts, checked against the C library.
- `gsm0502` module with TDMA frame arithmetic, burst sizes, block starts, CCCH
  blocks, frequency hopping and paging groups, checked against the C library.
- `prbs` module with the ITU-T O.150 PRBS-7, 9, 11 and 15 sequences and
  caller-defined ones, checked against the C generator.
- Criterion benchmarks for CRC, convolutional coding, bit packing, message buffers,
  timers and FSMs, with tracked results in [docs/benchmarks.md](docs/benchmarks.md).

## [0.1.0] - 2026-10-26

First release.

### Added

- Rust-native message buffers, primitive metadata, bit/bit-vector helpers,
  Base64/BCD/hexadecimal conversion, CRC and convolutional coding.
- Explicit clocks, checked timer schedulers, timeout definitions and owned FSMs
  with hierarchy, transitions, teardown and timer integration.
- Rate counters, groups, monotonic rollups and cumulative time accounting.
- Optional `tracing` diagnostics for FSMs, timers, runtime/transport, networking
  establishment and GSMTAP preparation, with application-owned subscribers.
- Optional `net` helpers for IPv4/IPv6 resolution, TCP/UDP setup, pre-bind options,
  local binding and caller-bounded completed TCP connection attempts.
- Independent Mio-backed synchronous `runtime` with checked resource handles,
  bounded TCP/UDP output, typed cross-thread commands, deferred callback effects,
  typed component drivers and coordinated shutdown.
- GSMTAP v2 Vec/Msgb encoding and generic UDP runtime integration.
- Safe, always-compiled `compat::<subsystem>` adapters for selected observed C
  contracts. Defaults are empty; `tracing`, `net` and `runtime` select independently.

### Changed

- Runtime initialization and registration errors preserve I/O source errors;
  generic runtime failures support conventional formatting and conditional
  `std::error::Error` propagation without additional state or command bounds.
- The standalone composition/round-trip example requests shutdown on worker
  unwind and bounds the scenario with an independent watchdog.

### Compatibility

- Selected behavior is checked against recorded Osmocom/libosmocore observations,
  with documented Rust safety differences. No C ABI or full upstream parity is
  promised. See [compatibility status](docs/README.md#compatibility-status).
- Pending TCP connect, SCTP/TLS, async runtime integration, native C select/timerfd
  compatibility, exporters, VTY/CTRL, supervision and general GSMTAP parsing remain
  intentionally excluded.
- Licensing is `GPL-3.0-or-later`; see [LICENSE](osmocore-rs/LICENSE).

### Platform

- Initial validated platform: Linux x86_64.
- Rust edition: 2024. Toolchain policy: current stable. MSRV: not declared.
- Broader runtime portability has not been validated; subsystem guides describe
  platform-specific clock and compatibility boundaries.

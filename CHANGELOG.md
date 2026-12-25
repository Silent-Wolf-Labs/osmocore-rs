# Changelog

## [Unreleased]

## [0.3.0] - 2026-12-25

This release adds GSM and UMTS authentication and key derivation, the remaining GSM 05.03
channel coding, speech codec support, subscriber and network identities, and the BSSMAP,
BSSLAP and BSSMAP-LE protocols. The [subsystem guides](osmocore-rs/src/README.md) list each
API and where its results deliberately differ from libosmocore's.

### Changed

- **Breaking:** the public error enums, and the runtime's `Rejection`, are
  `#[non_exhaustive]`, so a `match` on one needs a `_` arm and later releases can add errors.
- **Breaking:** `compat::a5::osmo_a5` takes its key as `Option<&[u8]>`, so it can take A5/4's
  16 bytes. It returns -22 for a key shorter than the cipher reads.
- **Breaking:** `compat::tlv::osmo_tlvp_copy` returns a full `TlvParsed` copy instead of the
  lengths with no values.
- `compat::` no longer reproduces libosmocore bugs, except the 7-bit default alphabet's
  (LB-033), which will change later. Each is recorded in the new
  [libosmocore bug register](docs/libosmocore-bugs.md) with its evidence and upstream status.
  This changes the results of these functions from 0.2.0:
  - `compat::tlv`: `tlv_encode_one` returns `ValueTooLong` for a length its field can't
    hold, and the Tvlv and GAN writers reject lengths and GAN tags from `0x8000`, where
    C truncates them or writes what parses back as something else.
    `osmo_tlvp_merge` keeps each merged length.
  - `compat::gsm_utils::gsm_7bit_decode_n_hdr` decodes no text when the header takes
    every septet, where C's septet count wraps.
  - `GsmTime`'s text and `compat::gsm_utils::osmo_dump_gsmtime` end with the frame
    number modulo 52, where C prints its low byte modulo 52.
- Every public error type now has `Display` and `std::error::Error`, so `?` converts it to a
  boxed error. New are those of `base` (`MsgbError`, `BitError`, `BitVecError`, `BcdError`,
  `HexParseError`, `CrcError` and `ConvError`) and `runtime` (`ControlError`, `SubmitError`,
  `EnqueueError` and `DriverRegistrationError`).
- The `runtime` feature accepts any `mio` 1.x from 1.2.4, instead of only 1.2.4.
- `gsm::tlv::TlvDefinition::set` is a `const fn`, for tables in a `static`.

### Fixed

- `base::bits::unpack_into` with zero bits returns 0 and touches neither slice. It
  used to write the first source bit and return 1, as libosmocore did before its fix
  36e92721, or return a capacity error for an empty slice.

### Added

The modules under `gsm` and `codec` below come with C's functions in `compat::<subsystem>`;
those for COMP128, Milenage and TUAK are in `compat::auth`.

Authentication and ciphering. The new `auth` feature adds the RustCrypto `aes`, `keccak`,
`hmac` and `sha2` crates:

- `gsm::auth`: GSM and UMTS authentication vectors and resynchronization from AUTS, with
  SQN and IND handling, using COMP128, XOR-2G, XOR-3G and, with `auth`, Milenage and TUAK.
- `gsm::comp128`: COMP128 v1, v2 and v3.
- `gsm::milenage` and `gsm::tuak` (`auth`): the functions f1 to f5*, OPc and TOPc derivation.
- `gsm::kdf` (`auth`): Kc128 for A5/4 and GEA4, and the LTE K_ASME, K_eNB, NH and NAS keys.
- `gsm::a5`: A5/3 and A5/4, from a frame number or a raw count.
- `gsm::kasumi` and `gsm::gea`: the KASUMI block cipher and its KGCORE keystream, and the GEA3
  and GEA4 GPRS ciphers.
- `osmo_auc_gen` example, which does what libosmocore's `osmo-auc-gen` utility does, with the
  same options and output.

Channel coding and speech codecs:

- `coding::gsm0503`: TCH/F and TCH/H speech for FR, HR, EFR and AMR with DTX, FACCH/F and
  FACCH/H, the CSD data channels, PDTCH CS-1 to CS-4 (GPRS) and MCS-1 to MCS-9 (EGPRS), RACH
  and SCH.
- `coding::gsm0503::Gsm0503Code`: all 45 convolutional codes of GSM 05.03, and the parity
  codes, for use on their own.
- `codec`, for C's `src/codec`: FR, EFR, HR and AMR frame sizes and bit orders, silence and
  homing frames, SID frame handling, AMR codec parameters and RTP payloads, and full rate error
  concealment.

Identities and addresses:

- `gsm::gsm23003`: 3GPP TS 23.003 identities, from IMSI, MSISDN and IMEI checks to PLMN, LAI,
  RAI, CGI, SAI and GUMMEI, and home network and MME domain names.
- `gsm::gsm23236`: Network Resource Indicators for MSC and SGSN pooling.
- `gsm::gsm48` and `gsm::gsm48_ie`: the PLMN, LAI, RAI, Mobile Identity and BCD number
  encodings of 3GPP TS 24.008, and the Channel Description of 3GPP TS 44.018.
- `gsm::gsm29205`: the Global Call Reference of 3GPP TS 29.205.

Protocols:

- `gsm::gsm0808`: BSSMAP (3GPP TS 48.008) and DTAP, between a BSC and an MSC. It has the
  message types, element formats, causes, cell identifiers, speech codecs, channel types,
  encryption and LCLS, and the messages about a connection, for handovers, for voice group and
  broadcast calls (VGCS and VBS) and for location services.
- `gsm::bsslap`: BSSLAP (3GPP TS 48.071), in which a BSC tells a location centre (SMLC) the
  timing advance of a mobile station.
- `gsm::bssmap_le`: BSSMAP-LE (3GPP TS 49.031), in which a BSC asks an SMLC where a mobile
  station is.
- `gsm::gad`: the geographical areas of 3GPP TS 23.032.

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

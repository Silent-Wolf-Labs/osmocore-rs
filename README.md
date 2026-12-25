# osmocore-rs

Rust-native telecom and core primitives with owned buffers, explicit clocks,
checked handles and typed errors. The project provides selected libosmocore
contracts through Rust APIs with explicit ownership and documented safety rules.
Behavior follows the 3GPP specifications and libosmocore's documented contracts,
with recorded libosmocore outputs as the baseline and known C bugs documented
rather than reproduced. It is implemented as idiomatic Rust rather than
translated C; see the [development approach](docs/README.md#development-approach).

The crate lives in [osmocore-rs/](osmocore-rs). Its Cargo package is
`osmocore-rs`; Rust imports use `osmocore_rs`. The current release is `0.2.0`.

## Capabilities

Message buffers and primitive metadata; bit/bit-vector, Base64/BCD/hexadecimal,
CRC, PRBS and convolutional coding; GSM 05.02 frame, hopping and paging helpers; GSM 05.03 xCCH block coding; TLV parsing and encoding; timers, FSMs, time accounting and rate counters;
GSMTAP Vec/Msgb encoding and generic UDP runtime integration. Distinct observed
C contracts use always-compiled `compat::<subsystem>` adapters.

| Feature | Capability |
| --- | --- |
| `tracing` | Structured diagnostics with application-owned subscribers, filters and output |
| `net` | TCP/UDP establishment, explicit resolution, local binding and pre-bind options |
| `runtime` | Mio readiness, bounded output, typed commands/drivers and coordinated shutdown |
| `auth` | Milenage and TUAK authentication and key derivation, on the RustCrypto `aes`, `keccak`, `hmac` and `sha2` crates |

Default features are empty. All four features select independently.

## Usage

Add the crate from crates.io, selecting optional features as needed:

```toml
[dependencies]
osmocore-rs = "0.2"
# osmocore-rs = { version = "0.2", features = ["net", "runtime", "tracing", "auth"] }
```

```rust
use osmocore_rs::base::{base64, msgb::Msgb};

let encoded = base64::encode(b"telecom").unwrap();
assert_eq!(base64::decode(encoded.as_bytes()).unwrap(), b"telecom");
let mut message = Msgb::with_headroom(16, 4).unwrap();
message.put_u16(0x1234).unwrap();
assert_eq!(message.data(), &[0x12, 0x34]);
```

See the [crate README](osmocore-rs/README.md) for feature-specific usage and the
[source overview](osmocore-rs/src/README.md) for API and subsystem guides.

## Upstream contributions

Recording libosmocore's results and checking them against the 3GPP specifications has
found bugs and technical debt in the C library. Fixes from this work have been merged
upstream:

- **TUAK resynchronisation** ([OS#7119](https://osmocom.org/issues/7119)): with a 16-byte
  K, libosmocore checked AUTS with 32 key bytes and rejected every valid resync.
  Fixed in [Gerrit 44088](https://gerrit.osmocom.org/c/libosmocore/+/44088), merged as
  99541457.
- **TUAK tests:** `tuak_test` was built but never run by `make check`.
  [Gerrit 44092](https://gerrit.osmocom.org/c/libosmocore/+/44092), merged as
  794590b5.
- **Missing exports:** `osmo_sai_name` and its variants were declared but not exported
  from libosmogsm. [Gerrit 44100](https://gerrit.osmocom.org/c/libosmocore/+/44100),
  merged as c40749ee.
- **BCD number encoders** ([OS#7126](https://osmocom.org/issues/7126)): a one-byte stack
  overflow, reachable from osmo-msc with an over-long calling number.
  Fixed in [Gerrit 44142](https://gerrit.osmocom.org/c/libosmocore/+/44142), merged as
  9e62fa16, with osmo-sgsn [Gerrit 44150](https://gerrit.osmocom.org/c/osmo-sgsn/+/44150),
  merged as 88027e4a.
- **NRI limit** ([OS#7146](https://osmocom.org/issues/7146)): a division by zero that
  crashes osmo-msc on a misconfigured pool.
  Fixed in [Gerrit 44187](https://gerrit.osmocom.org/c/libosmocore/+/44187), merged as
  d2886bf3.
- **AMR half rate INH frames:** correctly sent SID_FIRST_INH and SID_UPDATE_INH frames were
  missed, and the check read uninitialized memory, also for ordinary uplink speech in
  osmo-bts. Fixed in [Gerrit 44280](https://gerrit.osmocom.org/c/libosmocore/+/44280),
  merged as 95dddae3.

osmo-msc and osmo-sgsn also ignored the result of the NRI limit, so
a TMSI could keep random NRI bits instead of a configured NRI. Fixed in osmo-msc
[Gerrit 44220](https://gerrit.osmocom.org/c/osmo-msc/+/44220), merged as 2cff3b28.
osmo-sgsn can't configure NRI ranges yet, so its change,
[Gerrit 44223](https://gerrit.osmocom.org/c/osmo-sgsn/+/44223), merged as 0e4548a0,
keeps the shared code in step.

Every C bug found so far, reported or not, is tracked in the
[libosmocore bug register](docs/libosmocore-bugs.md) with its evidence and what Rust
does instead.

## Support and documentation

Initial validated platform: Linux x86_64. Rust edition: 2024. Toolchain policy:
current stable. MSRV: not declared. Compatibility is limited to documented APIs
and recorded inputs; the crate provides no C ABI or full libosmocore parity.

- [Architecture and compatibility](docs/README.md): design, diagrams and supported boundaries.
- [libosmocore bug register](docs/libosmocore-bugs.md): C bugs found and their upstream status.
- [libosmocore technical debt](docs/libosmocore-technical-debt.md): weaknesses that aren't bugs.
- [Changelog](CHANGELOG.md): unreleased user-facing changes.
- [Test guide](osmocore-rs/tests/README.md): fixture evidence and developer checks.
- [Repository](https://github.com/Silent-Wolf-Labs/osmocore-rs).

## License

`GPL-3.0-or-later`. See [LICENSE](osmocore-rs/LICENSE). Copyright for original
Rust contributions is held by Josh Shilts.

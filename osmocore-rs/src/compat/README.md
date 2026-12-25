# Compatibility adapters

`compat::<subsystem>` exposes safe Rust adapters for selected observed C
contracts. Use the functional modules' owned types and methods for new code;
choose an adapter when integer statuses, sentinel inputs, signed lengths,
terminated buffers, mutation order or conformance inspection are needed.

This namespace is always compiled. There is no `compat` Cargo feature, and
`net`, `runtime` and `tracing` do not control adapter availability. Adapters
share the functional implementations and owned types; they require no upstream
C library and export no C ABI.

## Adapter modules

| Module | Distinct contract | Functional implementation |
| --- | --- | --- |
| [a5.rs](a5.rs) | Cipher numbers as integers, -95 and -22 results, an optional key of any length, optional output directions | [a5](../gsm/a5.rs) |
| [auth.rs](auth.rs) | C's subscriber and vector structs, integer algorithms and results, SQN changes on a failed resync, names for unknown values | [auth](../gsm/auth/mod.rs), [milenage](../gsm/milenage.rs), [tuak](../gsm/tuak.rs) |
| [base64.rs](base64.rs) | Integer statuses, output lengths, termination and nullable size probes | [base64](../base/base64.rs) |
| [bcd.rs](bcd.rs) | Signed lengths, terminated inputs/outputs and buffer mutation | [bcd](../base/bcd.rs) |
| [bitvec.rs](bitvec.rs) | Cursor, buffer, sentinel and partial-progress operations | [bitvec](../base/bitvec/mod.rs) |
| [bssmap_le.rs](bssmap_le.rs) | One struct for C's unions, any octet for a client type, priority or cause to send, identities of a wrong type left out, C's headroom and L2 header, what C wrote before an error, -1 and -22 results, C's error without its text; the Location Type and LCS Cause with any octets | [bssmap_le](../gsm/bssmap_le.rs), [gsm0808](../gsm/gsm0808/mod.rs) |
| [bsslap.rs](bsslap.rs) | One struct for C's union, any octet as a cause, spare bits of a Channel Description, what C wrote before an error, -22 and -95 results, C's error without its text | [bsslap](../gsm/bsslap.rs) |
| [codec.rs](codec.rs) | AMR frame types as integers, tables indexed by frame type, -19, -22 and -95 results, optional RTP decode outputs, C's 0 or 16 STI; FR, EFR and HR SID checks of any payload length and HR's optional BCI output; the ECU API with C's codec numbers and status codes | [codec](../codec/README.md) |
| [conv.rs](conv.rs) | Signed lengths, low-level encode/scan contracts and read-only decoder inspection | [convolutional coding](../base/conv/README.md) |
| [crc.rs](crc.rs) | Signed bit counts, check/set statuses and generated CRC table metadata | [crc](../base/crc.rs) |
| [fsm.rs](fsm.rs) | Integer error mapping, names and identifier-formatting adapters | [FSMs](../base/fsm/README.md) |
| [gad.rs](gad.rs) | C's union as 91 octets, out-of-range coordinates taken as the nearest, uncertainties rounded down, -22 and -95 results with C's log messages, C's names and text | [gad](../gsm/gad.rs) |
| [gea.rs](gea.rs) | Integer algorithms and directions, -34 and -22 results, C's 1,523-byte limit, names for C's table, 32-bit SAPI arithmetic | [gea](../gsm/gea.rs) |
| [gsm0502.rs](gsm0502.rs) | Integer comparison, input-returning remap, negative CCCH codes and wrapping paging values | [gsm0502](../gsm/gsm0502.rs) |
| [gsm0503.rs](gsm0503.rs) | Integer status and output parameters for xCCH coding | [gsm0503](../coding/gsm0503/mod.rs) |
| [gsm0808.rs](gsm0808.rs) | Names of any octet with `unknown 0x..` for others, causes as integers, the second octet alone for a national cause, cell identifiers of any kind with any PLMN, C's limit of 127 in a list, made-up SAC and RAC 0, codecs, channel types and encryption as raw octets, what a failed decode had read, 0xff for a missing LCLS element, messages in a `Msgb` with C's headroom and L3 header or `None` for a null pointer, -2, -22, -28, -74, -75 and -95 results | [gsm0808](../gsm/gsm0808/mod.rs) |
| [gsm23003.rs](gsm23003.rs) | C's identity structs with any 16-bit MCC and MNC, NUL-ended and NULL text, -22 and -1 results, `snprintf` truncation, and the domain parsers' results where `sscanf` fails | [gsm23003](../gsm/gsm23003.rs) |
| [gsm23236.rs](gsm23236.rs) | C's `int16_t` NRIs and ranges, -1, 1, -2, 2 and -3 results, bit lengths of 0 and past 15, truncating TMSI writes, the VTY's `strtoll` parsing and messages, and -1 where C divides by zero | [gsm23236](../gsm/gsm23236.rs) |
| [gsm29205.rs](gsm29205.rs) | C's struct with any network ID length, 0 bytes for one that can't be encoded, -2, -22 and -74 results with partly written outputs | [gsm29205](../gsm/gsm29205.rs) |
| [gsm48.rs](gsm48.rs) | C's legacy `gprs_ra_id` and Mobile Identity struct with its union, packed structs as byte arrays, hex digits, unchecked legacy functions, -5, -22, -28, -74 and -95 results | [gsm48](../gsm/gsm48.rs) |
| [gsm48_ie.rs](gsm48_ie.rs) | C's output buffers, `max_len` as the buffer size (upstream's fix for OS#7126), partial writes before -22, NUL fillers mid-number, -5, -22 and -28 results | [gsm48_ie](../gsm/gsm48_ie.rs) |
| [gsm_utils.rs](gsm_utils.rs) | Integer band and type values, -22 and 0xffff error results, `gsm_time` fields that can disagree, bounded and NUL-terminated 7-bit buffers, wrapped header lengths | [gsm_utils](../gsm/gsm_utils/mod.rs) |
| [gsmtap.rs](gsmtap.rs) | Positional packet constructors returning owned wire bytes | [GSMTAP](../base/gsmtap/README.md) |
| [kasumi.rs](kasumi.rs) | Eight separate subkey arrays, KGCORE's length in bits, byte bearer and direction inputs | [kasumi](../gsm/kasumi/mod.rs) |
| [kdf.rs](kdf.rs) | C's argument order and output buffers, SQN and AK apart, any NAS algorithm type byte (`auth` feature) | [kdf](../gsm/kdf.rs) |
| [msgb.rs](msgb.rs) | Buffer/layer operations, comparisons, queues and bounded formatting | [message buffers](../base/msgb/README.md) |
| [prim.rs](prim.rs) | Initialization, event-map sentinel and lookup contracts | [primitive metadata](../base/prim.rs) |
| [sockaddr_str.rs](sockaddr_str.rs) | C's struct with any family, errno results, writes made before a failure, glibc's address text, Linux socket address layouts, comparison that falls back to text | [sockaddr_str](../base/sockaddr_str.rs) |
| [strrb.rs](strrb.rs) | C's size with one unused slot, 16-bit sizes, slot checks, indexes past the newest string, text up to a NUL | [strrb](../base/strrb.rs) |
| [tdef.rs](tdef.rs) | Sentinel tables/groups, fallback lookup, status mapping and range buffers | [timeout definitions](../base/tdef.rs) |
| [timer.rs](timer.rs) | Optional-handle pending query | [timer scheduler](../base/timer.rs) |
| [tlv.rs](tlv.rs) | Integer status, partly written parse outputs, elements kept before a failed encode | [tlv](../gsm/tlv/mod.rs) |
| [use_count.rs](use_count.rs) | Integer results, a callback after each change, optional counters, bounded text buffers | [use_count](../base/use_count.rs) |

[mod.rs](mod.rs) declares the public namespace and links to this guide.
Subsystem files re-export the relevant functional operations or provide
small adapters. Clocks, accounting and rate counters use their functional types
and methods directly; matching an upstream family name does not require an
additional compatibility module.

## Safety and evidence boundaries

An `osmo_*` name identifies a selected contract, not complete upstream API
coverage or an identical Rust signature. Each operation defines whether errors
preserve the destination or retain a successful mutation prefix. Rust bounds
checks, checked handle ownership and typed errors still apply. There is no
pointer/layout, allocator-failure or undefined-behavior parity guarantee.

`compat::conv::diagnostics` borrows read-only decoder state for conformance
replay. It is separate from the optional event/span instrumentation documented
by the [diagnostics module](../diagnostics/README.md).

Repository integration tests replay frozen C observations and supplement them
with independent Rust safety and consumer checks. Tests are grouped by
functional subsystem under `tests/`; the adapters do not have a parallel
implementation or a separate fixture oracle. The
[public API tests](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/osmocore-rs/tests/public_api.rs) also check the public interface
boundaries. Ordinary package builds need no C checkout, harness or evidence
fixtures.

The [source guide](../README.md#converted-c-api-mapping) maps selected C APIs to
Rust families. The consolidated
[compatibility status](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/README.md#compatibility-status) records
supported families and exclusions, and the [test guide](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/osmocore-rs/tests/README.md)
documents evidence and regeneration procedures.

# GSM utilities

`gsm` holds the counterpart of libosmocore's `src/gsm`. [Library source guide](../README.md).

| Module | Covers |
| --- | --- |
| [gsm0502](gsm0502.rs) | TDMA frame arithmetic, burst sizes, block starts, hopping and paging |
| [gsm_utils](gsm_utils/mod.rs) | Bands, ARFCNs, power, GSM time, TLLIs, classmarks, RACH and 7-bit coding |
| [a5](a5.rs) | A5/0 to A5/4 cipher streams |
| [kasumi](kasumi/mod.rs) | The KASUMI block cipher and the KGCORE keystream |
| [gea](gea.rs) | GEA3 and GEA4 GPRS ciphers and their LLC frame input |
| [auth](auth/mod.rs) | GSM and UMTS authentication: key types, vectors, SQN, resync, XOR-2G and XOR-3G |
| [comp128](comp128/mod.rs) | COMP128 v1, v2 and v3 |
| [milenage](milenage.rs) | Milenage f1 to f5*, AUTS and the USIM's AUTN check (`auth` feature) |
| [tuak](tuak.rs) | TUAK f1 to f5*, TOPc and AUTS (`auth` feature) |
| [kdf](kdf.rs) | Kc128, and the LTE K_ASME, K_eNB, NH and NAS keys (`auth` feature) |
| [gsm23003](gsm23003.rs) | 3GPP TS 23.003 identities: IMSI, MSISDN and IMEI checks, PLMN, area, cell and MME identities, and domain names |
| [gsm23236](gsm23236.rs) | 3GPP TS 23.236 Network Resource Indicators: the NRI in a TMSI, NRI range lists, and TMSIs with an NRI of the list |
| [gsm48](gsm48.rs) | 3GPP TS 24.008 identity encodings: the PLMN in BCD, LAI and RAI bytes, and the Mobile Identity |
| [gsm48_ie](gsm48_ie.rs) | 3GPP TS 24.008 BCD numbers: the called, calling and connected party numbers |
| [gsm0808](gsm0808/mod.rs) | BSSMAP (3GPP TS 48.008): message types, element formats, causes, diagnostics, cell identifiers, speech codecs, channel types, encryption, LCLS and names, the messages about a connection, for handovers, for voice group calls and for location services, and DTAP |
| [bsslap](bsslap.rs) | BSSLAP (3GPP TS 48.071): the messages about timing advance between a BSC and an SMLC, causes, and element formats and names |
| [bssmap_le](bssmap_le.rs) | BSSMAP-LE (3GPP TS 49.031): the messages about locations between a BSC and an SMLC, with BSSLAP inside, and element formats and names |
| [gad](gad.rs) | Geographical areas (3GPP TS 23.032): points, uncertainty circles and the octets of every other shape |
| [gsm29205](gsm29205.rs) | The Global Call Reference of 3GPP TS 29.205 |
| [tlv](tlv/mod.rs) | Tag-length-value parsing, encoding and validation |

## GSM 05.02

[gsm0502.rs](gsm0502.rs) provides TDMA frame arithmetic, burst sizes, block starts,
CCCH blocks, frequency hopping and paging groups.

`hop_index` and `hop_arfcn` take a frame number, not C's `gsm_time`, and derive T1,
T2 and T3 from it. Results match C when the `gsm_time` comes from `gsm_fn2gsmtime`.
A caller with only T1, T2 and T3 gets the frame number from `GsmTime::from_parts`.
There is no equivalent of a `gsm_time` whose fields disagree, and that C behavior
isn't recorded for hopping.

Rust rejects inputs where C crashes, reads out of bounds or computes a meaningless
result:

| Input | C | Rust |
| --- | --- | --- |
| Empty mobile allocation | Divides by zero ([LB-021](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `HopError::EmptyAllocation` |
| Hopping sequence number above 63 | Can read past RNTABLE ([LB-022](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `HopError::InvalidHsn` |
| No block ends on the frame | Logs an error, returns the input | `block_start` returns `None` |
| Frame can't carry CCCH | Returns a negative code | `ccch_block` returns `None` |
| Reserved `CCCH_CONF` code | Wrapped arithmetic ([LB-023](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `CcchConf::from_code` returns `None` |
| `BS_AG_BLKS_RES` above 2 on a combined channel | Clamped or wrapped arithmetic ([LB-024](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `PagingConfig::new` returns `None` |

`compat::gsm0502` keeps the C results for all but the first two rows, and returns
`None` from the group helpers where C divides by zero. The paging functions return an
unsigned count with no error value, so for the last two rows compat can only give C's
result; use the preferred API to reject those inputs. Frames exactly half a
hyperframe apart each compare as later than the other, in both `frame_cmp` and C,
so `frame_cmp` must not be used as a sort order.

## GSM utilities

[gsm_utils.rs](gsm_utils/mod.rs) provides the numeric helpers from C's `gsm_utils`: bands,
ARFCNs and frequencies, mobile power levels, RxLev, GSM time, reduced frame numbers,
TLLIs, classmark A5 support, RACH parameters and SMS and USSD 7-bit coding.

Results match C, with these differences in the preferred API. `compat::gsm_utils`
keeps C's integer and sentinel results for all but the first two rows. C's time
conversions have no error result, so for those rows compat can only give C's result.

| Input | C | Rust |
| --- | --- | --- |
| RFN of 42432 or more | Aborts ([LB-025](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `rfn_to_frame` returns `None` |
| dBm within 110 of `INT_MAX` | Overflows ([LB-026](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `dbm_to_rxlev` returns 63 |
| A band value that names no band | Returns -22 or `"invalid"` | `Band` can't hold one |
| Frame number from the hyperframe on | Keeps it, and `t1` truncates ([LB-027](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `GsmTime::from_frame` returns `None` |
| T1, T2 or T3 out of range | Reduces the result, possibly oddly ([LB-028](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `GsmTime::from_parts` returns `None` |
| TLLI type with no conversion | `gprs_tmsi2tlli` returns 0 | `local_tlli` and `foreign_tlli` have no such input |

Some C results look surprising, and both APIs keep them:

- **Uplink ARFCNs:** `freq10_to_arfcn` sets `ARFCN_UPLINK` on an uplink result, but
  `arfcn_to_freq10` returns nothing for an ARFCN with that flag, so the two don't
  round-trip until the flag is cleared.
- **Reduced frame numbers:** an RFN over half the modulus from the current frame's
  RFN counts as the previous cycle, even when it's the larger of the two.

`osmo_dump_gsmtime` ends with the frame number's low byte modulo 52, which differs from
the frame number modulo 52 from frame 256 on ([LB-029](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)). `GsmTime`'s text and
`compat::gsm_utils::osmo_dump_gsmtime` end with the frame number modulo 52, its place in
a 52-multiframe.

A local TLLI of `0xffffffff` converts to the P-TMSI `0xffffffff`, the same value C
uses for an error. `tlli_to_tmsi` tells them apart, and `compat::gsm_utils::gprs_tlli2tmsi`
doesn't. Text after a NUL in `Band::parse` is ignored, because C would never see it.

### 7-bit coding

`encode_7bit`, `encode_7bit_ussd`, `decode_7bit`, `decode_7bit_ussd` and
`decode_7bit_with_header` convert between bytes and packed septets, and `encode_septets`,
`pack_septets` and `septets_to_octets` expose the steps. Text is bytes, not UTF-8: the
alphabet maps Latin-1 values. Results match C, with these differences in the preferred
API. The last column gives what `compat::gsm_utils` does.

| Input | C | Preferred API | `compat::gsm_utils` |
| --- | --- | --- | --- |
| Byte 0xff | Reads past its table ([LB-031](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | No septet, packs as 0x7f | Same as preferred |
| NUL in the text | Ends the text | A byte with no septet | Ends the text |
| Padding above 7 | Shifts by a negative amount ([LB-030](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `pack_septets` returns `None` | Returns -22 |
| Too little result space for `gsm_septet_encode` or `gsm_septet_pack` | Overruns | Returns a `Vec` | Returns -22 |
| Input shorter than the septets | Reads past it | `None` | Missing octets read as zero |
| Header longer than the message | The septet count wraps in 8 bits, and it reads on ([LB-032](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `None` | Empty text |
| Empty decode output | Aborts | No output limit | Returns 0 |
| More than 255 septets to decode | Can't be passed | Decodes them | Takes `u8`, like C |

Some C results don't follow the GSM 7-bit default alphabet of 3GPP TS 23.038, and both
APIs still keep them ([LB-033](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)); a later change will follow the standard. Most come
from C keeping the byte-to-septet map and the extension characters in one table, so each
overwrites part of the other:

- **Accented letters don't round-trip:** `Ä`, `Ö`, `Ñ`, `Ü`, `ä`, `ö`, `ñ` and `ü` encode
  to the right septets, but those decode to 0xbb, 0xae, 0xbd, 0x93, 0xa7, 0xbf, 0xa8 and
  0xbc. `ø` decodes to 0x89, and `¡` encodes correctly but decodes to `|`.
- **`§` and `¿`:** these encode as `ä` and `ö`, and septets 0x5f and 0x60 decode to 0xff.
- **Greek letters:** septets 0x10 and 0x12 to 0x1a decode to 0xff, and no byte encodes to
  them.
- **Escapes:** an escape before a septet that isn't an extension character gives the
  value at that table position. Escape and 0x65, which is `€` in the standard, gives `{`.
  An escape as the last septet decodes to 0xff.
- **Form feed:** this encodes to an escape and 0x7f, which decodes to 0xff.
- **Bytes with no septet:** these pack as 0x7f, which is `à`.
- **Limits:** a limit can cut between an escape and its character.
- **USSD:** `decode_7bit_ussd` drops the last byte whenever the top seven bits of the
  last octet hold `<CR>`, even if those bits aren't a whole septet. `encode_7bit_ussd`
  adds a second `<CR>` only if that leaves an octet free, though it would fit without.

## A5 ciphers

[a5.rs](a5.rs) generates one frame's A5/0 to A5/4 stream, as 114 unpacked bits for each
direction. Results match C, and `frame_count` gives C's count. A5/3 and A5/4 run KGCORE:
A5/3 with the 8-byte Kc repeated by C4, and A5/4 with a 16-byte key. `a5_3_count` and
`a5_4_count` take the count directly, as 3GPP's test data gives it. A5/1 and A5/2 are
publicly broken, so use them to interoperate with GSM networks, not to protect data.

| Input | C | Rust |
| --- | --- | --- |
| A5/1 to A5/4 with no key | Crashes | Each function requires a key. `compat::a5::osmo_a5` returns -22 |
| A5/4 with an 8-byte key | Reads past it | `a5_4` takes 16 bytes. `compat::a5::osmo_a5` returns -22 for a key shorter than the cipher reads |
| Frame number from 1326 x 2^20 on | A shift overflows an `int` | Uses unsigned 32-bit arithmetic |

A5/1 and A5/2 load only the low 22 bits of the count, as in C, so a frame number past
the hyperframe can give the same stream as a smaller one. A5/3 and A5/4 use all 32 bits.

## KASUMI

[kasumi](kasumi/mod.rs) gives the KASUMI block cipher of 3GPP TS 35.202: `Subkeys` derives
the eight rounds' subkeys from a 16-byte key, and `Kasumi::encrypt` encrypts a 64-bit
block. `kgcore` runs it in output feedback mode, as the A5/3 and GEA3 specification
(3GPP TS 55.216) describes, to fill a buffer of any length with keystream. Results match
C. The S7 and S9 S-boxes come from the decimal tables of TS 35.202, and the key constants
from its table 2. `Kasumi` and `Subkeys` don't show the subkeys in their `Debug` output.

| Input | C | Rust |
| --- | --- | --- |
| A bearer past 5 bits or a direction past 1 bit | Shifted into the bits above their fields, giving another input's keystream ([LB-009](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `Bearer::new` returns `None` past 31, and the direction is a `bool`. `compat::kasumi::_kasumi_kgcore`, which returns nothing, panics |
| A length that isn't a whole number of bytes | Writes whole bytes, with keystream bits past the length | `kgcore` fills whole bytes. `compat::kasumi::_kasumi_kgcore` writes C's bytes |
| Output shorter than the length | Writes past it | `compat::kasumi::_kasumi_kgcore` panics |
| More than 65,535 bits | The bit count is 16 bits, so can't be asked for | `kgcore` fills any length |

libosmogsm declares `_kasumi`, `_kasumi_key_expand` and `_kasumi_kgcore` in `kasumi.h`
but doesn't export them. They're recorded by linking its internal archive, as its tests
do.

## GEA ciphers

[gea.rs](gea.rs) gives the GPRS ciphers GEA3, which takes the 8-byte Kc and repeats it by
C4, and GEA4, which takes a 16-byte key. Each fills a buffer with keystream from the
32-bit input and the direction. `input_ui` and `input_i` give the input for UI and I
frames, as 3GPP TS 44.064 section A.2.1 defines it, and `GprsAlgorithm` gives each
algorithm's name and key length. Results match C. libosmocore doesn't implement GEA1 or
GEA2, and nor does this crate.

| Input | C | Rust |
| --- | --- | --- |
| A frame longer than 1,523 bytes | `gprs_cipher_run` returns `-ERANGE` | `gea3` and `gea4` fill any length. `compat::gea` returns -34 |
| A key or output shorter than the cipher needs | Reads or writes past it | The functions take fixed-size keys. `compat::gea::gprs_cipher_run` returns -22 |
| A direction past 1 | Shifted into the bearer bits, giving another input's keystream ([LB-010](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `Direction` has two values. `compat::gea::gprs_cipher_run` returns -22 |
| A SAPI from 16 on | Overflows an `int` ([LB-011](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `input_ui` returns `None`. `compat::gea` keeps to 32 bits, as TS 44.064 A.2.1's formula does |

`compat::gea` has GEA3 and GEA4 and nothing else, as C does with no plugins loaded.

## GSM and UMTS authentication

[auth](auth/mod.rs) computes GSM and UMTS authentication vectors. Results match C.

- **GSM:** `GsmAlgorithm::vector` gives SRES and Kc from Ki and RAND with COMP128 v1, v2
  or v3 ([comp128](comp128/mod.rs)), XOR-2G or XOR-3G.
- **UMTS:** `UmtsSubscriber` holds K, OP or OPc, AMF, SQN and IND. `vector` gives AUTN,
  RES, CK, IK and the derived SRES and Kc with Milenage, TUAK or XOR-3G, and `resync`
  takes a USIM's AUTS first.
- **Conversions:** `c2` to `c5` derive GSM values from UMTS ones and back, and `Algorithm`
  gives libosmocore's names.

[milenage](milenage.rs), with the `auth` feature, gives the Milenage functions themselves:
f1 to f5*, OPc from OP, AUTS for both sides and the USIM's AUTN check. It uses AES-128
from the RustCrypto `aes` crate.

[tuak](tuak.rs), also with the `auth` feature, gives the TUAK functions: f1 to f5* with
every output length TUAK defines, TOPc from TOP, AUTS for both sides and more than one
Keccak run per function. The lengths are const parameters, so a length TUAK doesn't
define doesn't compile. It takes a 16 or 32-byte K and uses Keccak-f\[1600\] from the
RustCrypto `keccak` crate.

Milenage and TUAK move SQN on by one SEQ for each vector and set this client's IND, as C
does.
XOR-3G uses SQN as it is, and resync makes it the USIM's SQN. Key types wrap their bytes,
and their `Debug` output doesn't show them. Nothing claims to run in constant time, and
keys aren't cleared from memory when dropped, as in C. COMP128v1 is broken and the XOR
algorithms are for test SIMs, so use them to interoperate, not to protect anything.

| Input | C | Rust |
| --- | --- | --- |
| COMP128 or XOR-2G with a UMTS subscriber | Reads Ki from the UMTS fields, which share its memory, or returns `-ENOTSUP` | `GsmAlgorithm::vector` takes a `Ki`, so there's no UMTS subscriber to pass |
| Milenage with a K, OP or OPc other than 16 bytes, or IND out of range | Returns `-EINVAL`, -2 or -3 | `AuthError`, and nothing changes |
| TUAK with an OP or OPc other than 32 bytes | Returns `-EINVAL` | `AuthError::OperatorKeyLength`. `K` holds only 16 or 32 bytes |
| A RES length other than 4 or 8 for Milenage, or 4, 8 or 16 for TUAK | Returns `-EINVAL` | `ResLength` has only those three, and Milenage returns `AuthError::ResLength` for 16 |
| TUAK resync for a 16-byte K | Before upstream 99541457, checked AUTS with all 32 bytes of the key buffer, so it rejected the USIM's AUTS ([LB-001](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)). At the reference revision it uses K as it is | Checks AUTS with K as it is, and so does `compat::auth` |
| A TUAK output length TUAK doesn't define, or a K of another length | Returns `-EINVAL` | Doesn't compile, or `K::new` fails |
| Resync with AUTS that matches, then an IND out of range | Moves SQN to the USIM's, as TS 33.102 6.3.5 has the HE do, then fails | Checks IND first, fails and changes nothing. `compat::auth` keeps C's result |
| Resync with a bad AUTS and IND out of range | -1 | `AuthError::IndRange` |
| XOR-3G resync | Checks AUTS against the new RAND, not `rand_auts`, the RAND the USIM made it for ([LB-006](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Checks it against `rand_auts`, as TS 33.102 6.3.3 and TS 34.108 8.1.2 give it, and so does `compat::auth` |
| The USIM's AUTN check | Compares SQN before the MAC, with no IND or age limit | The same, documented on `Milenage::check` |

C keeps GSM and UMTS subscriber data in a union. `compat::auth` keeps them apart, so where
C would read the other part's memory, it reads its own fields instead. Those cases aren't
recorded.

COMP128's substitution tables are part of the algorithm, so the crate holds the same
values. They come from the public descriptions of COMP128 recovered from SIMs.
Milenage's rotations and constants come from 3GPP TS 35.206, and TUAK's input layout,
INSTANCE values and ALGONAME from 3GPP TS 35.231.

### The `osmo_auc_gen` example

[`examples/osmo_auc_gen.rs`](../../examples/osmo_auc_gen.rs), with the `auth` feature, does
what libosmocore's `osmo-auc-gen` utility does with `gsm::auth`: it prints a GSM or UMTS
vector for given keys, or resynchronizes from AUTS first, sets SQN, IND and the RES length,
and can print a strongswan `triplets.dat` line. It parses its options as glibc's
`getopt_long()` does, and SQN, IND and lengths as C's `strtoull()` and `atoi()` do. For
every recorded run of the C program, it gives the same exit status, stdout and stderr,
apart from:

| Input | C | Rust |
| --- | --- | --- |
| Any run | Prints C's banner, and C's help text for `--help` and option errors | Prints its own banner and help text, and its own heading for the list of algorithms |
| `-k`, `-o` or `-O`, then a later `-2` or `-3` | The key stays in the union member it was written to, so the other type reads it as its own key | Keys stay with the type they were given for, so the other type has none |
| `-3` with COMP128 | Reads Ki from the first 16 bytes of the OPc | `error generating auth vector` |
| `-A`, then `-2` with XOR-3G | Resynchronizes the GSM subscriber with its Ki | `AUTS from MS seems incorrect` |
| `--ind` with an IND length of 31 bits or more, or any run with 64 bits or more | Shifts by the length, which is undefined | Checks in 64 bits, and fails as an IND length past 28 does |
| No `-r` | RAND from `osmo_get_rand_id()` | RAND from `/dev/urandom`, so the example needs a Unix system for it |

The harness records none of these inputs, and `tests/osmo_auc_gen/behavior.rs` checks the
example's results for them.

## Key derivation

[kdf](kdf.rs), with the `auth` feature, derives keys with the generic key derivation
function of 3GPP TS 33.220 Annex B: HMAC-SHA-256 over a function code and each parameter
with its length, using the RustCrypto `hmac` and `sha2` crates. Results match C.

- `kc128` gives the 128-bit Kc for A5/4 and GEA4 from CK and IK (3GPP TS 33.102).
- `kasme` gives K_ASME from CK, IK, the serving network's PLMN identity and SQN xor AK,
  the first six bytes of the vector's AUTN (3GPP TS 33.401).
- `kenb`, `nh` and `knas` give K_eNB, each next NH and the NAS encryption and integrity
  keys from K_ASME.

The keys are `Kc128`, `Kasme`, `Kenb`, `Nh` and `Knas`, which hide their bytes like the
authentication keys.

| Input | C | Rust |
| --- | --- | --- |
| K_ASME's SQN and AK | Takes them apart and XORs them | Takes SQN xor AK, as AUTN carries it. `compat::kdf` takes them apart |
| A NAS algorithm type other than encryption or integrity | Takes any byte | `NasKey` has only the two NAS types. `compat::kdf` takes any byte |
| A NAS algorithm identity past four bits | Takes any byte | The same |

The function codes come from 3GPP TS 33.102 Annex B.5 and TS 33.401 Annex A.

## Subscriber and network identities

[gsm23003.rs](gsm23003.rs) holds the identities of 3GPP TS 23.003:

- **Digit checks:** `is_valid_imsi`, `is_valid_msisdn`, `is_valid_imei`, which also checks
  the Luhn check digit, and `is_valid_imei_without_check_digit`.
- **Identities:** `Mcc`, `Mnc`, `Plmn`, `Lai`, `Rai`, `Cgi`, `CgiPs`, `Sai`, `RncId`,
  `MmeId` and `Gummei`. Each prints as libosmocore names it, such as `262-42-1-2` for a
  CGI and `901-70-a123-b1` for a GUMMEI, and orders field by field as C's `osmo_*_cmp`
  does. `Sai` has no order, since C has none. `Mcc` and `Mnc` parse from one to three
  digits.
- **Domain names:** `Plmn::home_network_domain`, `Plmn::mme_group_domain` and
  `Gummei::mme_domain` write the names of TS 23.003 section 19, and
  `Plmn::from_home_network_domain` and `Gummei::from_mme_domain` parse them.

An `Mnc` keeps whether it has three digits, since `01` and `001` are different MNCs. From
100 on it always has three, so `Eq`, `Hash` and `Ord` agree with C's `osmo_mnc_cmp`, which
ignores the flag there. A domain name always has three MNC digits, so parsing one gives a
two-digit MNC under 100, as in C.

Results match C, with these differences in the preferred API. `compat::gsm23003` keeps
C's behavior for each of them, apart from the bugs.

| Input | C | Rust |
| --- | --- | --- |
| An MCC or MNC past 999 | Names and compares any 16-bit value. The domain generators return `-EINVAL` | `Mcc::new` and `Mnc::new` return `None` |
| An MNC from 100 with the two-digit flag | Keeps the flag, which names and comparisons ignore | `Mnc` always has three digits from 100 |
| Text with a NUL in it | Ends at the NUL | Not a digit, so the text is invalid |
| A domain with another suffix or none, or digits after the MCC | Parsed, and the rest ignored ([LB-015](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `IdentityError::Domain`. `compat` returns -22 with the output cleared |
| A domain field that's short, signed, has leading spaces or, for hex, a `0x` prefix | Parsed by `sscanf`, so `mnc-1` gives MNC 65535 ([LB-015](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `IdentityError::Domain`. `compat` returns -22 with the output cleared |
| A domain that ends before its first field | Returns -1, `sscanf`'s `EOF` | `IdentityError::Domain` |
| A domain that fails after some fields | Returns `-EINVAL`, and the fields read so far keep their values | Returns only the error |

C's `osmo_gen_home_network_domain` asks for a buffer of at least 33 bytes, but writes 34
with the NUL. `compat::gsm23003` takes a 34-byte array, and the MME domain functions an
array of `GSM23003_MME_DOMAIN_LEN`, so neither can overflow. Before upstream c40749ee,
libosmogsm didn't export `osmo_sai_name` and its variants, though `gsm23003.h` declared
them.

## Identity encodings

[gsm48.rs](gsm48.rs) holds the identity encodings of 3GPP TS 24.008:

- **PLMN:** `Plmn::to_bcd` and `Plmn::from_bcd`, in `gsm23003`, give the three bytes of
  section 10.5.1.3, with F as a two-digit MNC's third digit. `gsm::kdf::kasme` takes
  this form.
- **Areas:** `Lai::to_bytes` and `from_bytes` add the LAC, and `Rai`'s add the RAC.
- **Mobile Identity:** `MobileIdentity` is an `Imsi`, `Imei`, `Imeisv` or TMSI. It
  encodes and decodes the value of section 10.5.1.4, prints as libosmocore names it, such
  as `IMSI-262420123456789` and `TMSI-0x00C0FFEE`, and orders as C's
  `osmo_mobile_identity_cmp`: by type, then by digits as text or by TMSI.
  `MobileIdentity::from_l3` finds one in a Complete Layer 3 message.

An `Imsi` has 6 to 15 digits, an `Imei` 14 or 15, whose check digit isn't checked since
24.008 sends it as a spare digit, and an `Imeisv` 16. Each parses from text with
`FromStr`.

Results match C, with these differences in the preferred API. `compat::gsm48` and
`compat::gsm23003` keep C's behavior for each of them.

| Input | C | Rust |
| --- | --- | --- |
| A PLMN in BCD with a hex nibble, or an F other than the MNC's third digit | Weighs each nibble by its decimal place, so `aaaaaa` gives 1110-1110 ([LB-016](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `IdentityError::Bcd`. `compat` keeps C's value, since `osmo_plmn_from_bcd` returns nothing to report an error with |
| An MCC or MNC past 999 to encode | Encodes its last three digits | The types hold none |
| A Mobile Identity with hex digits | Decodes and encodes them with `allow_hex` | `MobileIdentityError::Malformed` to decode, and `MobileIdentityError::Digits` to parse |
| An identity of type NONE or an unknown type | Holds any type byte; decoding returns `-EINVAL` and encoding `-ENOTSUP` | No such identity: `MobileIdentityError::UnknownType` |
| Digits of the wrong length for the type | Encoding returns `-EINVAL` | `MobileIdentityError::Digits` when parsed |
| A failed decode | Leaves type NONE and every byte of the union 0. C also documents a TMSI of `GSM_RESERVED_TMSI`, which the all-zero digits it documents share memory with ([TD-003](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | Returns only the error. `compat` zeroes the union, as C does |
| Two identities' digits compared | `strncmp`'s result: glibc gives the difference of the first differing bytes, though C documents -1, 0 or 1 ([LB-018](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `Ord`. `compat` returns -1, 0 or 1 |
| The legacy `gsm48_generate_mid`, `osmo_mi_name` and `gsm48_mi_to_string` | Don't check the length, filler or digits, and encode any other character as 0 | In `compat::gsm48` only; the TMSI in decimal of `gsm48_mi_to_string` too |
| Identity text with no NUL in C's union | `strlen` reads past the union | `compat::gsm48`'s text ends with the union |

The encodings and identity types come from 3GPP TS 24.008 sections 10.5.1.3, 10.5.1.4 and
10.5.5.15, and the message layouts `from_l3` reads from TS 24.008 section 9.2 and TS
44.018 section 9.1.

## BCD numbers

[gsm48_ie.rs](gsm48_ie.rs) holds the BCD numbers of 3GPP TS 24.008 section 10.5.4.7, the
layout of the called, calling and connected party numbers and the IEs that share it. A
`BcdNumber` holds the digits: decimal digits, `*`, `#`, `a`, `b` and `c`, in lowercase as
libosmocore prints them, and parses from text with `FromStr`.

- **Encoding:** `BcdNumber::encode(header)` gives the IE's value: the length byte, the
  header, then two digits per byte, low nibble first, with an F filler after an odd count.
  The header is the IE's own, such as the type of number and numbering plan, and the
  caller supplies it. `encoded_len` gives the size first.
- **Decoding:** `BcdNumber::decode(lv, header_len)` reads the digits after the header. Bytes
  past the ones the length byte counts are ignored, a header past them gives no digits, and
  the number ends at the first filler, where C's text ends.

Results match C, with these differences in the preferred API. `compat::gsm48_ie` keeps C's
behavior for each of them, apart from the two bugs upstream fixed in 9e62fa16.

| Input | C | Rust |
| --- | --- | --- |
| The header bytes | Left as they were, for the caller to write | `encode` writes the ones it's given |
| A header and digits of more than 255 bytes | Before upstream 9e62fa16, wrote the length byte modulo 256 and every digit: 511 digits gave a length of 0 and wrote 257 bytes ([LB-004](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)). At the reference revision it returns `-EIO` and writes nothing | `BcdNumberError::TooLong` |
| A length byte equal to `max_len` | Before upstream 9e62fa16, wrote `max_len + 1` bytes, one past a buffer of `max_len` bytes ([LB-004](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)). At the reference revision it returns `-EIO` and writes nothing | No `max_len`: `encode` returns a `Vec` |
| An invalid character | Returns `-EINVAL` after the length byte and the digits before it | `BcdNumberError::Digits` when parsed, and nothing written |
| A filler before the last nibble | Writes a NUL there, then the digits after it | The number ends there |
| An output buffer too short | Writes the digits that fit and returns `-ENOSPC` | No output buffer |
| `gsm48_decode_bcd_number` on an input shorter than its length byte | Reads past the input | `compat::gsm48_ie` decodes only the input and returns `-EINVAL` |

C at the reference revision checks only the length byte against `max_len`, but
libosmogsm's own callers pass the size of their buffer. `gsm48_encode_callerid` does it with
a buffer of 13 bytes for calling and connected numbers and of 18 for redirecting ones, and
`gsm0808_enc_msisdn` with 11, so numbers long enough for a length byte of exactly that size
write one byte past the buffer. Upstream fixed this in 9e62fa16 (OS#7126): `max_len` is the
buffer size, and a number that doesn't fit, or whose length byte would wrap, returns
`-EIO` with nothing written. `compat::gsm48_ie::gsm48_encode_bcd_number` follows the fix,
and also returns -5 with nothing written where its slice is shorter than `max_len` and C
would write past it. `BcdNumber` has no `max_len` to get wrong.

The layout and digits come from 3GPP TS 24.008 section 10.5.4.7 and table 10.5.118.

## Network Resource Indicators

[gsm23236.rs](gsm23236.rs) holds the Network Resource Indicators (NRI) of 3GPP TS 23.236,
which say which MSC or SGSN of a pool gave out a TMSI or P-TMSI.

- **In a TMSI:** the NRI is the TMSI's bits from bit 23 down, as many as an `NriBitlen` of
  1 to 15 says (TS 23.003 allows up to 10). `tmsi_nri` reads it and `set_tmsi_nri` writes it.
- **Ranges:** an `NriRange` holds the values from its first to its last, up to `NRI_MAX`
  (32767, which C keeps in an `int16_t`). `NriRange::parse` takes the VTY's `nri add` and
  `nri del` arguments, decimal or `0x` and hexadecimal.
- **Lists:** `NriRanges` keeps its ranges sorted, joining those that overlap or touch, as
  C's list does. `add`, `remove`, `contains` and `overlaps` match C's functions, and
  `Display` writes `empty` or ranges like `23..42,123..142`.
- **Making TMSIs:** `NriRanges::limit` picks one of the list's values that fit in the bit
  length, the one at its argument modulo their number, and `limit_tmsi` puts it in a TMSI.
  A node calls it on a random TMSI to give it one of its NRIs.

Results match C, with these differences in the preferred API. `compat::gsm23236` keeps C's
behavior for each of them, apart from the bugs.

| Input | C | Rust |
| --- | --- | --- |
| `osmo_nri_v_limit_by_ranges` where no value of the list fits in the bit length: an empty list, ranges all past it, or a bit length past 15 | Before upstream d2886bf3, divided by zero: the process ended by `SIGFPE` ([LB-005](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)). At the reference revision it returns -1 | `limit` returns `None`; `compat` returns -1 |
| The list's text, `osmo_nri_ranges_to_str_buf` and `osmo_nri_ranges_to_str_c` | Its documentation says `23..42,123..142`, but it writes no commas: `23..42123..142` ([LB-019](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `Display` and `compat` write the commas |
| An NRI too large for the bit length, in `osmo_tmsi_nri_v_set` | Keeps its low bits | `NriError::TooLarge` |
| NRI text with leading whitespace or a sign, like ` 5`, `+5` or `-0` | Taken, as `strtoll` takes it | `NriError::Syntax` |
| A negative value, or a range whose first value is past its last | Rejected by the functions, but `osmo_nri_range_overlaps_ranges` takes a range whose first value is past its last as overlapping a range that holds one of its ends, though it holds no values ([LB-020](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Can't be built. `compat` says it overlaps nothing |
| A bit length of 0, or past 15 | Taken by the functions that check values: a value fits nothing at 0 bits, and only its sign is checked from 15 on | `NriBitlen::new` returns `None` |

libosmocore's own pooling code reaches the division by zero. osmo-msc's VTY takes
`nri bitlen 8` and `nri add 300 400` with only a warning that the range passes the bit
length, and its VLR then calls `osmo_tmsi_nri_v_limit_by_ranges` for each new TMSI. It
checks only that the list isn't empty.

The NRI's place in the TMSI comes from 3GPP TS 23.003 section 2.4, which gives it 0 to 10
bits from bit 23 down, 0 meaning no pool. libosmocore takes 1 to 15 bits, and so does
`NriBitlen`. Pooling itself is 3GPP TS 23.236.

## BSSMAP

[gsm0808](gsm0808/mod.rs) holds the protocol part of BSSMAP, which a BSC and an MSC speak
on the A interface (GSM 08.08, now 3GPP TS 48.008), its cell identifiers, the elements
that describe a channel, and the messages about a connection, for handovers, for voice group
and broadcast calls (VGCS and VBS) and for location services. [gad.rs](gad.rs) holds the
geographical areas in which a BSS says where a mobile station is. [gsm29205.rs](gsm29205.rs) holds the Global Call Reference, which identifies a
call for local switching (LCLS).

- **Formats:** `BSSMAP_ELEMENTS` and `FIELD_ELEMENTS` are `TlvDefinition`s to parse a
  message's elements with, and the Old BSS to New BSS Information inside one. They come
  from the layouts in TS 48.008 V19.0.0 3.2.2 and 3.2.3, each compared with C's.
- **Codes:** each enum, such as `MessageType`, `ElementId` and `CauseCode`, has
  `from_code`, `code` and `ALL`, and most have the `name` libosmocore prints.
- **Causes:** `Cause` is a one-octet cause, assigned or not, or a two-octet cause for
  national use with its class.
- **Diagnostics:** `Diagnostics` splits the error pointer from the message it's about.
- **Cells:** `CellIdentifier` is one cell or area, and `CellIdentifierList` several of one
  kind. Both encode, decode, print and match, and a cell converts to and from a `Cgi`.
- **Group call cells:** `CellIdentifierListSegment` is one numbered part of a group call
  area. `SegmentCells` is its cells, and alone the value of the elements for established,
  released and other cells, which have no number.
- **Channels:** `ChannelType` is what an MSC asks for: speech, data or signalling, each with
  the channels it can have. `ChosenChannel`, `CurrentChannelType1` and `CurrentChannelType2`
  split the octets that libosmocore leaves to its callers.
- **Codecs:** `SpeechCodec` is a codec with its configurations and the A interface types it's
  for, and `SpeechCodecList` several. `AmrConfigurations` converts S0 to S15 to and from
  the AMR modes of 3GPP TS 28.062.
- **Other elements:** `EncryptionInformation`, whose `Debug` output hides the key,
  `AoipTransportAddress`, `CallIdentifier`, and `Lcls` for the four LCLS elements of a
  request. The Osmux CID is only in `compat`, as its value needs no decoding.
- **Messages:** each is a struct, such as `AssignmentRequest` or `Paging`, with an `Option`
  for every optional element that C can send. `encode` gives the octets with their BSSAP
  header, or a `MessageError`. To read one, use `BSSMAP_ELEMENTS` and the elements' `decode`.
- **Handovers:** `OldBssToNewBssInformation` encodes and decodes the field elements that C
  can send. `HandoverRequest` takes its octets, so that an MSC can pass them on unchanged.
- **Group calls:** `GroupCallReference`, `RequestPriority`, `VgcsFeatureFlags`,
  `DataIdentity`, `TalkerIdentity` and `VstkRand` encode and decode the elements of group
  calls, and messages such as `VgcsVbsSetup` and `UplinkRequest` take them. `auth::Vstk` is
  the short term key of a ciphered call, and its `Debug` output hides it. An MSISDN is a
  `BcdNumber`.
- **Location services:** `PerformLocationRequest`, `PerformLocationResponse` and
  `PerformLocationAbort`, with `LocationType`, `LcsClientType`, `QualityOfService` and
  `LcsCause`, which keeps a cause that the specification doesn't assign. A request for the
  current location needs a client type and a quality of service.
- **Areas:** `gad::Area` reads every shape of TS 23.032, also two that C doesn't know, and
  gives the points of those without high accuracy. It's made from a `Point` in
  micro-degrees, with an `Uncertainty` or without.
- **DTAP:** `Dtap` is a layer 3 message with its link, a `Dlci`.

Results match C, with these differences. `compat::gsm0808`, `compat::gsm29205`,
`compat::gad` and `compat::bssmap_le` keep C's behavior for each of them, apart from the bugs.

| Input | C | Rust |
| --- | --- | --- |
| Connection Release Requested, LCLS-Correlation-Not-Needed or LCLS-Break-Request | Defined with a value they don't have, so the next tag is lost. C can't parse its own LCLS-NOTIFICATION with a break request ([LB-055](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both define them as a tag alone |
| Resource Available or Trace Reference | Defined one octet too long and one too short ([LB-056](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both use the specification's lengths |
| A field element with an unassigned identifier | Ends parsing with -3 ([LB-057](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both parse it as tag, length and value, and go on |
| A one-octet cause with more octets after it | -22 ([LB-058](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both ignore them |
| A two-octet cause cut off after the first | The first octet ([LB-058](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `CauseError::Truncated`; `compat` returns -74 |
| A two-octet cause | Its second octet, which can be another cause's number ([TD-011](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | `Cause` keeps its class and isn't equal to the other |
| A cause past 0x7f to encode, without a first octet of the form `1xxx0000` | Writes its low octet, even one that says a second follows | Can't be built |
| A Global Call Reference whose node ID isn't 2 octets long | Takes it as 2 ([LB-060](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `GcrError::NodeIdLength`; `compat` returns -2 |
| A network ID that isn't 3 to 5 octets long | `osmo_enc_gcr` writes nothing and returns 0 | `GcrError::NetworkIdLength` |
| A network ID length past 5 in `osmo_gcr_eq` | Reads past the struct's array | Can't be built. `compat` compares the 5 octets there are |
| The name of message 0x45 | `CIRC GORUP BLOCK ACK` ([LB-059](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both spell it right |
| More cells than a length octet can count | The length wraps, and so does the result for 127 LACs ([LB-061](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `CellIdentifierError::TooLong`; `compat` returns an error and writes nothing |
| A list segment to encode | Has a list's identifier and length inside, and a sequence octet even where the element has none ([LB-062](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md), [LB-064](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both write the specified layout |
| A list segment of LAC-CIs, CIs or PLMNs | Reads the shared PLMN or LAI as cells and never writes it; refuses PLMNs ([LB-063](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `SegmentCells` holds it; `compat` refuses these kinds |
| Two SAIs that differ in the SAC, or CGI-PSs in the RAC | Match, also exactly, and the CGI-PS isn't added to a list ([LB-065](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md), [LB-066](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both tell them apart |
| A single cell with more octets after it | -22 if they could be another cell ([LB-067](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both ignore them |
| A list without a whole cell | An empty list, but -22 for LAC-CI ([TD-012](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | `CellIdentifierError::Truncated`; `compat` keeps C's results |
| A SAI or CGI-PS from a CGI | SAC 0 or RAC 0 ([TD-014](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | `None`; `compat` keeps C's values |
| A UTRAN or unknown kind to encode | Aborts | Can't be built; `compat` returns an error |
| A non-transparent 14.5 kbit/s data rate | Coded 0x14 ([LB-068](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | 0x18 |
| The asymmetry preference of a Channel Type | Read from the wrong bits ([LB-069](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both read the right ones |
| Nine speech versions that all say another follows | A count of 10 ([LB-070](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both give nine |
| A Channel Type over 11 octets | -22 ([LB-071](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both ignore the additional octets |
| Spare bits in the LCLS configuration or control | Part of the value ([LB-072](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both ignore them; `Lcls` takes a reserved value for a missing one |
| LCLS elements with a broken Global Call Reference | Half an element stays in the message ([LB-073](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Can't be built; `compat` returns 0 and writes nothing |
| The text of LCLS parameters | Some variants return another call's ([LB-074](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `compat` returns the right one |
| AMR modes to configurations | Adds configurations with modes that aren't there ([LB-075](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both give only those the modes cover |
| S8, S9, S10, S12 or S14 alone | -22 ([LB-076](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both give the configuration's modes |
| S1 for half rate AMR | Includes 12.2 kbit/s ([TD-017](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | `active_set` leaves it out; `compat` keeps C's result |
| No encryption algorithm, a key that isn't 8 octets, or no speech version, to encode | Written ([TD-015](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | An error or can't be built; `compat` keeps C's results |
| A codec of unknown type in a list to encode | -22, with a part in the message ([TD-016](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | Can't be built; `compat` returns -22 and writes nothing |
| Reserved configurations of a codec to encode | Written | Left out; `compat` keeps them |
| An unknown speech version in a Channel Type | Returned as it is | Left out, or an error if there is no other; `compat` keeps it |
| A reserved channel rate and type | Returned as it is | `ChannelTypeError::Rate`; `compat` keeps it |
| Over 9 speech versions, an unknown indicator, a transparent service with allowed rates, or an algorithm that isn't 1 to 8, to encode | Aborts | An error or can't be built; `compat` returns an error |
| A message of over 255 octets | Sent with a length octet that has wrapped, and partly cut ([LB-078](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `MessageError::TooLong`; `compat` returns `None` |
| The layer 3 message of a CIPHER MODE COMPLETE | Sent whole ([LB-077](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both leave out its first two octets; see below |
| The RR cause of a HANDOVER COMPLETE or FAILURE, or Classmark 1 in a HANDOVER REQUEST | Has a length octet, which a receiver takes for the value ([LB-082](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md), [LB-083](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both leave it out |
| The channel of a HANDOVER COMPLETE, or for `gsm0808_create_handover_request_ack` | Dropped ([LB-084](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md), [LB-085](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Sent |
| A VGCS/VBS AREA CELL INFO or VGCS SMS | Has another message's type, or none ([LB-086](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md), [LB-087](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both send the right one |
| The Circuit Pool List of a VGCS/VBS ASSIGNMENT FAILURE | There if the Circuit Pool is ([LB-088](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | There if it's given |
| The Mobile Identity of an UPLINK REQUEST | Has no identifier and length ([LB-089](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both write them |
| An MSISDN to decode | Read by the octet before it ([LB-090](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both read the octets given |
| A group call element with more octets than C knows | -22 for four of them ([LB-091](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both ignore them |
| An MSISDN that isn't valid, under 9 octets of application data, a rejected talker priority alone, or an unknown group call code to send | Left out or sent ([TD-020](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | An error or can't be built; `compat` keeps C's results |
| A latitude of 90 degrees, north or south | The equator ([LB-092](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both give the last code |
| A longitude west of Greenwich | Mostly the code east of the right one ([LB-093](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both give the right one |
| A high accuracy point with uncertainty ellipse | 16 octets, 3 too many ([LB-094](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both have 13 |
| An uncertainty code with its spare bit set | -22 ([LB-095](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both ignore the bit |
| A Location Type with an error | Partly written ([LB-096](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | An error has no value; `compat` clears it |
| A Location Type or LCS Cause with more octets than C knows | -22 ([LB-097](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both ignore them |
| Assisted GANSS as a positioning method | -22 ([LB-098](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both read it |
| The result of `osmo_gad_enc` where a pointer has 4 octets | 4 ([LB-099](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `compat` returns 8 |
| A radius between two steps of an uncertainty | The smaller step ([TD-022](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | `Uncertainty::from_millimeters` takes the larger; `compat` keeps C's result |
| An area with more octets after it | -22 ([TD-023](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | `Area::decode` ignores them; `compat` keeps C's result |
| A request for a location without a client type or quality of service, a reserved location type, or a diagnostic of another cause than a position method failure, to send | Sent, without the diagnostic ([TD-024](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | An error or can't be built; `compat` keeps C's results |
| An LCLS-NOTIFICATION with a break request | Has the status too ([LB-080](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both send only the request |
| An IMSI of over 15 digits in a COMMON ID | Cut to 15 ([LB-081](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Can't be built; `compat` returns `None` |
| An invalid IMSI to page or hand over | Another subscriber's, or aborts ([TD-019](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | Can't be built; `compat` keeps C's results, and returns `None` where it aborts |
| A5/4 without a Kc128, no classmark or one of the wrong length, or an unknown LCLS status to send | Sent ([TD-018](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | An error or can't be built; `compat` keeps C's results |
| An assignment with a broken Global Call Reference | Sent with half an element ([LB-073](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Can't be built; `compat` returns `None` |
| A list of more than 127 cells | `gsm0808_cell_id_list_add` returns -28 | Can be built, but not encoded; `compat` returns -28 |

The specification gives LAI, LAC and BSS only for lists and SAI only for a single cell. C
takes each in both, upstream's tests have a SAI list from a real MSC, and Rust does the same.
The UTRAN kinds, 8 to 10 and 12, aren't decoded by C or here. NO-CELL and BSS match
themselves, though C documents that they match nothing ([TD-013](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)).

**CIPHER MODE COMPLETE and osmo-msc:** TS 48.008 3.1.14.1 wants the mobile station's message
without its protocol discriminator and message type. osmo-bsc and osmo-msc both take it
whole, so osmo-msc misreads what the specification and this crate have, and loses the IMEISV
in it. To talk to osmo-msc, put the whole message into `CipherModeComplete::layer3_contents`.
`compat` has no way to do that.

RESET and RESET ACKNOWLEDGE have no A-Interface Selector, as in C. For a HANDOVER REQUEST
ACKNOWLEDGE without a layer 3 message, C leaves out that mandatory element, and so does
`compat`. `HandoverRequestAcknowledge` writes it empty, as C does in a HANDOVER COMMAND.

A `RequestPriority` of level 0, which is reserved, can be read but not written. A VGCS/VBS
ASSIGNMENT REQUEST can permit A5/4 without a Kc128, as it has no element for one.

Coordinates drop fractions of a micro-degree when they are decoded. Both APIs add nearly one
before they look for the code of a latitude or an eastern longitude, as C does, so that a
decoded coordinate gets its code again ([TD-021](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)).
A PERFORM LOCATION RESPONSE can't have the positioning data, deciphering keys, velocity or
GANSS elements, as in C.

Half rate speech version 2 has no codec type, and a codec of unknown type ends a list with an
error, as its length isn't known. A list without codecs is written and read, as upstream's
tests have it, and a signalling channel's spare third octet isn't counted by
`gsm0808_dec_channel_type`.

An element with an unassigned identifier still ends the parsing of a message itself, as in
C: TS 48.008 3.1.19.3 ignores everything from there on and goes by the elements before it.
`tlv::parse_multiple` keeps those.

Last Used E-UTRAN PLMN ID is a field element without a length, in C and here. TS 48.008
3.2.3 says that field elements always have one, but the table in 3.2.2.58 gives this one 4
octets and refers to 3.2.2.127, whose layout has none. `gsm0808` also names the two MS
REGISTRATION ENQUIRY messages, which C doesn't know.

TS 48.008 V19.0.0 describes five more elements, in 3.2.2.133 to 3.2.2.137, but its table of
element identifiers gives them none, so neither C nor Rust defines them.

## BSSLAP

[bsslap.rs](bsslap.rs) holds BSSLAP, in which a BSC tells a Serving Mobile Location Centre
(SMLC) the timing advance of a mobile station and its channel (3GPP TS 48.071). BSSMAP-LE
carries the messages.

- **Messages:** `Message` has the TA Request, TA Response, Reject, Reset, Abort and TA Layer3,
  with their mandatory elements, and encodes and decodes them. A `BsslapError` has the LCS
  cause to answer with.
- **Causes:** a `Cause` keeps an octet that the specification doesn't assign, as C does, so
  that an Abort for a new reason is still an Abort.
- **Channels:** a Reset has a `gsm48::ChannelDescription` (3GPP TS 44.018 10.5.2.5).
- **Formats:** `BSSLAP_ELEMENTS` parses the optional elements, and the messages for the MS and
  U-TDOA positioning methods, for which neither C nor `Message` has anything else.

Results match C, with these differences. `compat::bsslap` keeps C's behavior for each of them,
apart from the bugs.

| Input | C | Rust |
| --- | --- | --- |
| A Location Area Code, TFI or Power-Up Starting Time | Read with a length octet they don't have, so nearly always -22 ([LB-100](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both read them |
| An RRLP element | Read with one octet of length instead of two, so nearly always -22 ([LB-101](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both read it |
| The names of the elements | Declared but not exported ([LB-102](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `ElementId::name` |
| A message with a mandatory element, but without any | "Failed to parse", with the cause "unspecified" ([TD-025](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | `BsslapError::Missing`; `compat` keeps C's result |
| A message type C doesn't have, to encode | -95, with its octet in the message ([TD-026](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | Can't be built; `compat` keeps C's result |
| The spare bits of a Channel Description | Kept | Ignored, and sent as 0; `compat` keeps them |

An element that the specification doesn't have makes a message an error in both, since
nothing says how long it is. Of repeated elements, the first counts.

## BSSMAP-LE

[bssmap_le.rs](bssmap_le.rs) holds BSSMAP-LE, in which a BSC asks an SMLC where a mobile
station is, on the Lb interface (3GPP TS 49.031).

- **Messages:** `Message` has the Reset, Reset Acknowledge, Perform Location Request, Response
  and Abort, and Connection Oriented Information, and encodes and decodes them with their
  BSSAP-LE header. Its text names the message, and the BSSLAP message inside.
- **Requests:** a `PerformLocationRequest` has the elements that C can send, with BSSMAP's
  `LocationType`, `LcsClientType` and `QualityOfService`. To encode one for the current
  location, it needs a client type. Its cell has to be a CGI or a LAC-CI.
- **Responses:** a `Result` with a `gad::Area` or an `LcsCause`. If a received one has both, the
  request failed.
- **Errors:** a `BssmapLeError` names the message and the element, and has the LCS cause to
  answer with.
- **Formats:** `BSSMAP_LE_ELEMENTS` parses the other elements, and the messages that neither C
  nor `Message` has.

Results match C, with these differences. `compat::bssmap_le` keeps C's behavior for each of
them, apart from the bugs. For BSSLAP messages, areas, cells and causes, see also their own
differences.

| Input | C | Rust |
| --- | --- | --- |
| A Reset with a cause that ends early or has a reserved first octet | 0, with the status code as the cause ([LB-103](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both return the error |
| Any error in a message | Only its text ([LB-104](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both have the message type, the element and the LCS cause |
| An IMSI or IMEI with another type of identity inside | -22 ([LB-105](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both ignore the type |
| A multilateration element without a length octet, such as Coverage Class | Read with one, so nearly always -22 ([LB-106](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both read it |
| An APDU with the spare bit of its protocol set | -22 ([LB-107](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both ignore it |
| Additional octets in an LCS Priority, LCS QoS or Geographic Location | -22 ([LB-097](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Both ignore them |
| The names of the elements | Declared but not exported ([LB-108](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `ElementId::name` |
| A reserved LCS Client Type | -22 ([TD-027](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | `LcsClientType` keeps it; `compat` returns -22 |
| The names of two message types | Misspelled and shortened ([TD-028](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | The specification's; `compat` has C's |
| A message of 256 or 257 octets, for its type | -1 ([TD-029](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | Both read it |
| Reserved values, any cell, or a request without a client type, to send | Sent ([TD-030](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | An error, or can't be built; `compat` sends them |
| Spare bits, and priorities over 1 | Kept | Ignored, and sent as 0 and 1; `compat` keeps them |

An element that the specification doesn't have makes a message an error in both. The figure of
the Cell Information List (10.35) has no length octet for the whole element, but table 9.14
says that it has one, so both read it with one.

## TLV

[tlv.rs](tlv/mod.rs) parses messages described by a `TlvDefinition` into a `TlvParsed`,
whose values borrow from the input. `encode` and the `Msgb` methods such as `put_tlv`
write elements back. `shift_*` functions take elements from the front of a slice, and
`TlvProtocol` checks mandatory elements and minimum lengths per message type.

Results match C, with these differences in the preferred API. `compat::tlv` keeps
C's behavior for each of them unless noted:

- **Lengths that don't fit:** `tlv_encode_one` truncates a length to its field
  ([LB-034](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)). Both APIs return `ValueTooLong`.
- **Lengths from `0x8000`:** C writes Tvlv and GAN lengths and GAN tags from `0x8000`
  whose high bit its parser reads as the other form ([LB-034](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)). Both APIs reject
  them, so whatever they write parses back.
- **No room:** `msgb_put` aborts in C. Rust returns an error and leaves the message
  unchanged. `encode` also undoes earlier elements, while `compat::tlv::tlv_encode`
  keeps them.
- **`osmo_tlvp_merge`:** C copies each value but leaves its length at zero
  ([LB-035](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)). `TlvParsed::merge` and `compat::tlv::osmo_tlvp_merge` keep the length.
- **`osmo_tlvp_copy`:** C copies no values, so every tag of the copy is absent with
  only its length set ([LB-036](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)). `compat::tlv::osmo_tlvp_copy` returns a full
  copy, as cloning a `TlvParsed` does.
- **Reading past the input:** C reads one byte past an exhausted buffer for an LV tag,
  and past a short value in `tlvp_val16_unal` and `tlv_encode_one` ([LB-038](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)). Rust returns an
  error or `None`, and an LV tag on an exhausted input gives C's status.
- **Logging:** C logs validation problems. Rust returns the first as an error naming
  its tag.

Rust keeps one C behavior that looks accidental: when both LV tags name the same tag,
the second replaces the first in the first `TlvParsed` rather than going in the next.
A `SingleTv` entry also takes priority over a tag's own entry, and `encode` shifts the
tag into the upper half, so a `0xN0` tag loses its bits as it does in C.

C's raw-pointer writers such as `tlv_put` have no Rust equivalent, because the `Msgb`
methods write the same bytes. `msgb_vtvlv_gan_put` returns a wrong pointer in C ([LB-037](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)), and
Rust returns nothing there.

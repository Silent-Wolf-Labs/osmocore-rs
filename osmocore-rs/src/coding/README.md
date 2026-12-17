# Channel coding

`coding` holds the counterpart of libosmocore's `src/coding`. [Library source guide](../README.md).

## GSM 05.03

[gsm0503](gsm0503/mod.rs) keeps one public path, `coding::gsm0503`. Its private files
split by channel where libosmocore keeps them all in `gsm0503_coding.c`:
[xcch.rs](gsm0503/xcch.rs) for xCCH, [codes.rs](gsm0503/codes.rs) for the
convolutional codes and the error-counting decoder the channels share,
[interleaving.rs](gsm0503/interleaving.rs), [mapping.rs](gsm0503/mapping.rs),
[parity.rs](gsm0503/parity.rs) and [tables.rs](gsm0503/tables.rs) for the puncturing
patterns and speech bit tables, [tch_fr.rs](gsm0503/tch_fr.rs) for TCH/F,
[tch_afs.rs](gsm0503/tch_afs.rs) and [tch_ahs.rs](gsm0503/tch_ahs.rs) for AMR on TCH/F
and TCH/H, with [amr.rs](gsm0503/amr.rs) and [amr_dtx.rs](gsm0503/amr_dtx.rs) for the AMR
types and DTX detection,
[tch_hr.rs](gsm0503/tch_hr.rs) for TCH/H, [csd.rs](gsm0503/csd.rs) for the circuit
switched data channels, [pdtch.rs](gsm0503/pdtch.rs) for GPRS,
[egprs](gsm0503/egprs/mod.rs) for EGPRS, and
[rach.rs](gsm0503/rach.rs) and [sch.rs](gsm0503/sch.rs) for the access and
synchronisation bursts. xCCH (SACCH, SDCCH and BCCH), TCH/F speech (FR, EFR and AMR),
FACCH/F, TCH/H speech (HR and AMR), FACCH/H, the CSD data channels (TCH/F14.4, F9.6,
F4.8, H4.8, F2.4 and H2.4), PDTCH CS-1 to CS-4, EGPRS PDTCH MCS-1 to MCS-9, RACH and
SCH have channel coding so far.

### xCCH

`xcch_encode` encodes a 23-byte L2 frame into four bursts of unpacked bits, and
`xcch_decode` decodes soft bits back into a frame with bit-error counts.

`xcch_decode` returns `data: None` where C returns -1. `bit_errors` and `total_bits`
are set either way. Slices are fixed-size arrays, so C's unchecked pointer lengths
have no equivalent, and the C option to pass null count pointers isn't kept.
`XCCH_STEALING_FLAG_OFFSETS` gives where the `hl` and `hn` flags sit in a burst, which
C leaves implicit in its burst mapping.

### TCH/F speech and FACCH/F

`tch_fr_encode` encodes a `TchFrFrame` (FR, EFR or a stolen FACCH block) into eight
bursts, and `tch_fr_decode` decodes soft bits back with the speech codec it is given.
`tch_fr_facch_encode` and `tch_fr_facch_decode` code FACCH/F on its own. The FR and EFR
bit orders come from [`codec`](../codec/README.md).

A TCH/F block takes half of each of its eight bursts, and the encoders write only those
positions and the stealing flags, as C does. The caller keeps one burst buffer and
encodes each block four bursts after the last. `tch_fr_interleave` writes half of its
destination in the same way.

Differences from C:

- C picks the frame type from the length, and returns -1 for any other length.
  `TchFrFrame` makes the type explicit, and `TchFrFrame::from_bytes` keeps C's length
  rule. C's zero-length frame, which makes the receiver see a bad frame, is `None`.
- `net_order` is `FrBitOrder`, and `TchFrCodec` combines it with `efr`, since only FR
  uses the bit order.
- `tch_fr_decode` returns `frame: None` where C returns -1, and adds `stolen`, which C
  shows only through `n_bits_total`: 456 for FACCH and 378 for speech. Speech bit errors
  count only the convolutionally coded bits. Decoded speech gets its codec's RTP
  signature, as in C.
- `tch_fr_facch_decode` returns `None` when the stealing flags don't mark FACCH. C then
  returns -1 and leaves the counts unset.
- `tch_burst_unmap` always returns the stealing flag and writes the data bits; C lets
  either pointer be null.

Every TCH/F encode, decode and FACCH/F call the harness records is compared with C,
including untouched burst positions, along with the interleaver, the burst mapping and
the bit orders. The FR parameter lengths are a rule rather than a list.

### TCH/H speech and FACCH/H

`tch_hr_encode` encodes a `TchHrFrame` (HR or a stolen FACCH block) into a TCH/H block,
and `tch_hr_decode` decodes soft bits back. `tch_hr_facch_encode` and
`tch_hr_facch_decode` code FACCH/H on its own. The HR bit orders come from
[`codec`](../codec/README.md); the frame's two mode bits pick the voiced or unvoiced
order.

A speech block takes the even data bits of its first two bursts and the odd data bits of
the next two. FACCH/H takes six bursts: the even data bits of the first two, all of the
middle two and the odd data bits of the last two. Neighbouring blocks start two bursts
apart, so the caller keeps one burst buffer and passes a six-burst window from each
block's first burst; the encoders write only the block's positions and stealing flags,
as C does. `TCH_HR_INTERLEAVING` is TS 45.003's TCH/HS interleaving table, which follows
no rule, and `tch_hr_interleave` writes only its half of the destination.

Differences from C:

- C picks the frame type from the length, and returns -1 for any other length.
  `TchHrFrame::from_bytes` keeps C's length rule: 14 bytes are HR, 15 bytes HR after
  RFC 5993's ToC octet, which is dropped unchecked as in C, and 23 bytes FACCH. C's
  zero-length frame, which makes the receiver see a bad frame, is `None`.
- `tch_hr_decode` is `gsm0503_tch_hr_decode2`. It returns `frame: None` where C
  returns -1, and adds `stolen`, which C shows only through `n_bits_total`: 456 for
  FACCH and 211 for speech. Speech bit errors count only the convolutionally coded
  bits.
- C's `odd` is `facch_start`, inverted; see the table below. Where a FACCH/H can't
  start, the block always decodes as speech, as in C, and the stealing flags are
  ignored. Rust reports the speech block's own four flags as `flags_stolen`, which C
  doesn't: they are set on both speech blocks a FACCH/H replaces.
- `tch_hr_facch_decode` returns `None` when the stealing flags don't mark FACCH. C then
  returns -1 and leaves the counts unset.

Every TCH/H encode, decode and FACCH/H call the harness records is compared with C,
including untouched burst positions, along with the interleaver, its table and both bit
orders. Upstream's `test_hr` and the FACCH/H half of `test_facch` are replayed.
`flags_stolen` is checked against the flags in each recorded input.

| Input or result | C | Rust |
| --- | --- | --- |
| Where a FACCH/H may start | `odd`, documented as an odd (1) or even (0) frame number, but meaning that no FACCH/H can start there ([TD-001](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | `facch_start`, for the TS 45.002 clause 7 table 1 positions |
| Second half of a FACCH/H, which can't start a FACCH/H | Decoded as speech with the stealing flags ignored. FACCH bits pass the 3-bit CRC about one time in eight | Decoded the same, with `flags_stolen` set |

C's decoding matches TS 45.003, so this is technical debt rather than a bug: the
documentation of `odd` is wrong, and the flags are left to the caller. Following it
misses FACCH/H on odd frames such as FN 17 of subchannel 0, and looks for it on even
frames where none can start, such as FN 4. osmo-bts-trx passes the start positions,
and after a decoded FACCH/H it reports the second block as bad without decoding it. When
the FACCH/H fails to decode, it decodes the second block as speech; `flags_stolen` lets
a Rust caller discard it.

### TCH/AFS (AMR on TCH/F) and its DTX

`tch_afs_encode` encodes a `TchAfsBlock` (an `AmrFrame` of any `AmrMode`, a bad frame or
a stolen FACCH block) into eight bursts with its in-band `AmrCodecId`, mapped like TCH/F.
`tch_afs_decode` decodes soft bits with the channel's `AmrCodecSet`, the
`AmrInBandPhase` that says whether the block carries a codec mode indication (CMI) or a
command or request (CMC or CMR), and the last CMI, which gives the mode in the request
phase. `TCH_AFS_IN_BAND` is TS 45.003's table of 8-bit in-band code words, and in-band
data is decoded as the nearest code word.

`AmrMode`, `AmrFrame` and `AmrSidFrame` come from [`codec`](../codec/README.md#amr) and
are re-exported here. `AmrFrame` holds the AMR core frame bits most important first, as
in C's RTP-style `tch_data`. `AmrSidFrame` is the 5-byte comfort noise frame of TS 26.101
4.2.3: 35 comfort noise bits, the SID type indicator and the mode indication, least
significant bit first.

With `dtx`, the kind of the last block, the decoder also recognises DTX blocks through
`detect_afs_dtx_frame`, C's `gsm0503_detect_afs_dtx_frame2`, and returns the kind of
this one as an `AmrDtxFrame`, whose values and names are C's. A SID_FIRST decodes to a
SID frame and its CMI or CMC/CMR. A SID_UPDATE spans two decodes, as in C: the marker
window gives its CMI, and the next window its CMC or CMR and its comfort noise, with a
14-bit CRC. An ONSET gives the CMI of the speech that follows. The detector compares the
marker or the repeated in-band data and accepts fewer than one wrong bit in eight, as C
does.

Differences from C:

| Input or result | C | Rust |
| --- | --- | --- |
| SID frame in-band data | Not read: no CMI, CMC or CMR, and the mode indication is the first codec, or `codec[*ft]` in the request phase ([LB-042](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `cmi` and `cmr`, and the indicated mode |
| ONSET in the request phase | Written to `*cmr` ([LB-043](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `cmi`, as TS 45.009 3.2.1.2 asks |
| ONSET id beyond the codec set | Written to `*ft`; the next decode in the request phase reads `codec[*ft]` past the set ([LB-044](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `cmi` beyond the set; a `last_cmi` beyond it decodes to no frame |
| In-band id beyond the codec set | Returns the id, leaves `ft` and `cmr` alone, 0 counts | `frame: None`, the id in `cmi` or `cmr`, 0 counts |
| Codec number above 7, empty or oversized codec set, `ft` or `cmr` above 3, wrong frame length | Encode returns -1; decode of an unknown codec returns -1 | Can't be expressed: `AmrMode`, `AmrCodecSet`, `AmrCodecId` and `AmrFrame::new` |
| Failed parity check | Returns -1, leaves `ft` and `cmr` alone | `frame: None`, no in-band data, with the counts |
| Spare bits of the last byte | Encode ignores them; decode writes 0 | `AmrFrame::new` clears them |
| `dtx` pointer null | No DTX detection | `dtx: None` |

C's `gsm0503_tch_afs_decode` is `gsm0503_tch_afs_decode_dtx` with a null `dtx`, so one
Rust function covers both. The deprecated `gsm0503_detect_afs_dtx_frame`, which has no
mode id, isn't ported; `detect_afs_dtx_frame` replaces it.

Every encode and decode the harness records is compared with C: every bit of a frame in
each mode, random frames, bad frames, FACCH, codec sets of one to four modes, both
phases, in-band ids beyond the set, and decodes with errors, erasures and noise. The DTX
cases build SID_FIRST, SID_UPDATE and ONSET blocks with every in-band id from TS
45.003 3.9 using C's own coding primitives, and record the ids as inputs; where C ignores
them, the Rust tests expect those ids. Upstream's `dtx_gsm0503_test` blocks for TCH/AFS
are replayed against its `.ok` output.

### TCH/AHS (AMR on TCH/H) and its DTX

`tch_ahs_encode` encodes a `TchAhsBlock` (an `AmrFrame`, a bad frame or a FACCH/H block)
into a TCH/H window of six bursts with its in-band `AmrCodecId`, mapped like TCH/HS:
speech on the even bits of the first two bursts and the odd bits of the next two, FACCH/H
on all six as `tch_hr_facch_encode` does. TCH/AHS carries the six modes up to 7.95 kbit/s;
a 10.2 or 12.2 kbit/s block returns `TchAhsModeError` and writes nothing. Each mode's
class 2 bits follow the convolutionally coded class 1 bits uncoded, as in TS 45.003
3.10.7. `TCH_AHS_IN_BAND` holds the 4-bit in-band code words.

`tch_ahs_decode` takes the window, `facch_start` as `tch_hr_decode` does, the codec set,
the `AmrInBandPhase` and the last CMI, and with `dtx` recognises the DTX blocks through
`detect_ahs_dtx_frame`. TCH/AHS DTX blocks differ from TCH/AFS ones (TS 45.003 3.10):

- A SID_UPDATE fills every data bit of its four bursts: the even and odd bits each hold
  half, the second half on the bursts swapped. It carries both its CMI and its CMC or
  CMR, so one decode returns the SID_UPDATE frame, as `AmrDtxFrame::AhsSidUpdateCn`, C's
  value for it.
- A SID_FIRST is sent in two parts: SID_FIRST_P1, with a marker, and SID_FIRST_P2 on the
  even bits of the next two bursts, its in-band data repeated. P1 gives the in-band data,
  P2 the SID_FIRST frame.
- When speech resumes after the first two bursts of a SID_FIRST_P1 or SID_UPDATE, the
  odd bits of the next two carry an INH block instead, with the inverse marker. The
  window then shows the inhibited frame's marker in its even bits and the inverse in its
  odd ones. Both carry the in-band data again, the SID_UPDATE_INH as a CMI.
- An ONSET's CMI is repeated in the odd bits of the two bursts before the first speech.

The detector checks the 212 marker bits, or the 114 repeated in-band bits of a
SID_FIRST_P2 or ONSET, and accepts fewer than one wrong bit in eight, as C does.

Differences from C:

| Input or result | C | Rust |
| --- | --- | --- |
| FACCH/H decision | Seven flags: `hl` of burst 5 is left out ([LB-045](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | All eight, as `tch_hr_decode` |
| Where a FACCH/H may start | `odd`, documented as a frame number ([TD-001](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | `facch_start`, and `flags_stolen` for the speech block's own flags |
| SID_FIRST_INH and SID_UPDATE_INH | Checked at the wrong bits, past the 228-bit block into memory the decoder never wrote; correctly sent blocks are missed and decode as speech ([LB-046](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Detected, with their in-band data |
| SID in-band data | Read only from SID_FIRST_P2; a SID_UPDATE's mode indication is the first codec, or `codec[*ft]` in the request phase ([LB-042](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `cmi` and `cmr` of every SID block, and the SID_UPDATE's own CMI as its mode indication |
| ONSET in the request phase | Written to `*cmr` ([LB-043](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `cmi` |
| ONSET or SID_FIRST_P2 id beyond the codec set | Written to `*ft`; SID_FIRST_P2 reads `codec[id]` past the set at once ([LB-044](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `cmi` or `cmr` beyond the set; no SID_FIRST frame |
| Codec 10.2 or 12.2 kbit/s in the set | Encode returns -1; decode returns -1 and counts 159 of 159 bits wrong | Encode returns `TchAhsModeError`; decode gives no frame, the in-band data and 0 counts |
| In-band id beyond the codec set | Returns the id; counts left alone, or 0 with DTX | `frame: None`, the id in `cmi` or `cmr`, 0 counts |
| Codec number above 7, `ft` or `cmr` above 3, wrong frame length | Encode returns -1; decode of an unknown codec returns -1 | Can't be expressed |

`gsm0503_tch_ahs_decode` is `_decode_dtx` with a null `dtx`, and C never reads the DTX
state it is given, so `dtx` is a `bool`. The deprecated `gsm0503_detect_ahs_dtx_frame`
isn't ported.

Every encode and decode the harness records is compared with C as for TCH/AFS, with
FACCH/H at and away from a start and stealing flags on which C's seven-flag decision and
the eight-flag one disagree; for those the harness also records C's speech decode of the
same window. The DTX cases build each TCH/AHS DTX block from TS 45.003 3.10 in a stream of
bursts, with every in-band id, and record the ids as inputs. C's detector is called with
the 228-bit block followed by zeros, and the harness clears the stack before each decode
so the bits LB-046 reads are always 0. Upstream's `dtx_gsm0503_test` TCH/AHS blocks are
replayed against its `.ok` output; its INH samples, which put the marker where C's checks
look, aren't INH blocks to the spec and Rust doesn't detect them.

### CSD data channels

`tch_csd_encode` and `tch_csd_decode` code the data channels TS 45.003 interleaves like
TCH/F9.6 (clause 3.3.4), named by `CsdRate`: TCH/F14.4 (290 data bits per block),
TCH/F9.6 (240), TCH/F4.8 (120), TCH/H4.8 (240, coded as TCH/F9.6) and TCH/H2.4 (144, two
72-bit halves each ending in tail bits). A `CsdFrame` holds a block's data bits unpacked
one to a byte, checked against the rate's length. Each block's 456 coded bits are spread
over 22 bursts, and a new block starts every fourth burst, so each burst carries bits of
six blocks. The encoder takes the 22 bursts from the block's first and writes only that
block's positions; the decoder reads them. `tch_f96_interleave` and
`tch_f96_deinterleave` are the interleaver on its own.

TCH/F2.4 is interleaved and mapped like TCH/FS, a block on the halves of eight bursts,
so `tch_f24_encode` and `tch_f24_decode` take 72 data bits and eight bursts.

FACCH steals data bits as TS 45.003 4.2.5 and 4.3.5 describe: encode the FACCH block
with `tch_fr_facch_encode`, or `tch_hr_facch_encode` on TCH/H4.8 and TCH/H2.4, before or
after the data blocks it overlaps. A data block encoded afterwards leaves the half
bursts whose stealing flag is set; one encoded before is overwritten there. Data decoding
doesn't read the flags, so stolen bits count as bit errors, as in C. Data channels have
no parity check: a block always decodes, with its bit error count.

Differences from C:

| Input or result | C | Rust |
| --- | --- | --- |
| Bursts that hold ones at the block's positions | ORed in, so stale bits stay set; documented as an output buffer ([TD-005](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | Written; the bursts needn't be cleared |
| Data bytes other than 0 and 1 | Passed to the convolutional encoder | `CsdDataError::NotABit` |
| Count pointers | `n_errors` and `n_bits_total` | `bit_errors` and `total_bits`, always 456 |

Every encode and decode the harness records is compared with C: each data bit of each
channel on its own, random blocks into cleared bursts and into bursts holding ones, set
stealing flags or random bits, streams of eleven blocks with and without a FACCH
encoded before or after a block, and decodes of stream windows at several amplitudes,
with erased bursts, bit flips, noise and erasures, beside a FACCH and on all-zero,
all-one and random soft bits. FACCH/F and FACCH/H decodes from those streams are
compared too. Upstream's `test_csd` is replayed, with and without FACCH, against
`coding_test.ok`. TCH/F9.6's and TCH/F14.4's puncturing is checked against the bit
lists in TS 45.003 3.3.3 and 3.8.3.

### PDTCH CS-1 to CS-4

`pdtch_encode` encodes a `PdtchBlock` into four bursts, every position written, with the
stealing flags of its `CodingScheme`. `pdtch_decode` picks the coding scheme whose flags
are nearest the received ones, the first on a tie, and decodes with it. CS-1 is coded
like xCCH, CS-2 and CS-3 use the punctured `Gsm0503Code::Cs2` and `Cs3` codes, and CS-4
has no convolutional code. The decoder returns the Uplink State Flag (USF) even when the
parity check fails; CS-2 to CS-4 take the nearest of the eight USF code words. The code
words are sums of the three that TS 45.003 gives for each USF bit, so only those are
kept.

Differences from C:

| Input or result | C | Rust |
| --- | --- | --- |
| CS-1 USF | `usf_p` gets the three bits reversed, so USF 1 reads as 4, unlike CS-2 to CS-4 and the decoded block's own first byte ([LB-041](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `usf` is the block's USF |
| Spare bits of the last byte (CS-2, CS-3, CS-4) | Left as they were in the caller's buffer | 0 |
| CS-4 counts | 0 bit errors, or all 444 when the parity check fails, and written even when the pointers are null, unlike CS-1 to CS-3 ([TD-004](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | The same values. There are no pointers |
| Block length | `l2_len` picks the scheme; any other length returns -1 | `PdtchBlock::from_bytes` keeps the rule |
| Failed parity check | Returns -1 and leaves the destination alone | `block: None`, with the scheme, USF and counts |

C's in-tree callers, osmo-bts and trxcon, pass no USF pointer, so the CS-1 USF doesn't
reach them.

Every encode and decode the harness records is compared with C: every bit of a block in
each scheme, each USF in each scheme, the eight GPRS blocks of upstream's `test_pdtch`,
and blocks with erased bursts, bit flips, noise, erasures and the stealing flags of each
scheme or none. On CS-1 the expected USF is C's with the bits put back in order; the
spare bits are compared under a mask.

### EGPRS PDTCH MCS-1 to MCS-9

As in C, only the network's direction is coded: `pdtch_egprs_encode` encodes a downlink
`EgprsDownlinkBlock` and `pdtch_egprs_decode` decodes uplink bursts. A downlink block's
length gives its `Mcs`: 27, 33, 42, 49, 60, 78, 118, 142 or 154 bytes. Its CPS field
gives the puncturing (TS 44.060 10.4.8a), and `from_bytes` refuses a CPS value that
names another MCS or none. MCS-1 to MCS-4 go on four GMSK bursts like GPRS, with the
CS-4 stealing flags and USF code words; MCS-5 to MCS-9 on four 8PSK bursts of 348 bits,
three to a symbol, as `EgprsBursts::as_slice` gives them. MCS-7 to MCS-9 carry two data
blocks, each punctured as the CPS field says. Puncturing, the MCS-5 interleaver and the
8PSK USF code words come from the rules and tables of TS 45.003 5.1.5 to 5.1.13, not
C's tables.

The decoder finds the header type from its parity check, not the stealing bits, the
MCS-5 and MCS-6 header first on 8PSK bursts, as C does. The CPS field then gives the
MCS. It returns the uplink block, 27 to 155 bytes, or, when a data block's parity check
fails, `block: None` with the MCS and counts. When the first data block of MCS-7 to
MCS-9 fails, the second isn't decoded and the counts are the first's.

Differences from C:

| Input or result | C | Rust |
| --- | --- | --- |
| MCS-5 to MCS-9 USF | Sent with its three bits reversed, so USF 1 goes out as 4 and 3 as 6 ([LB-047](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | The USF's code word |
| MCS-1 P1 | Sends coded bit 71 and leaves out 73 ([LB-048](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Sends 73 and leaves out 71 |
| `n_bits_total` | Every bit of the mother code, the ones puncturing leaves out included: 588 to 1836 a data block ([LB-049](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `total_bits`: the coded data bits sent, 372 for MCS-1 to MCS-4, 1248 for MCS-5 and MCS-6, 612 a data block for MCS-7 to MCS-9 |
| Spare bits of the last byte | Left as they were in the caller's buffer | 0 |
| Block length | `l2_len` picks the MCS; any other length returns -1 | `EgprsDownlinkBlock::from_bytes` keeps the rule |
| CPS values without an MCS, or of another type | `-1` on encode; `-EIO`, `-EINVAL` or `-ENOTSUP` on decode | `EgprsBlockError::Cps` and `EgprsDecodeError::Cps` |
| Burst length | `-EOVERFLOW` unless 464 or 1392 soft bits | `EgprsDecodeError::Length` |
| Failed data parity check | `-EFAULT`, with the counts | `block: None`, with the MCS and counts |

The MCS interleavers, burst maps and puncturing tables stay private: their split buffers
only make sense inside the block coder, and the encode and decode comparisons cover
every bit.

Every encode and decode the harness records is compared with C: each CPS value of each
MCS, each USF, every header bit and sampled data bits, invalid lengths; and uplink
blocks of each CPS value at several amplitudes, with erased bursts, bit flips, noise,
erasures, a lost header, lost data or half of it, inverted stealing bits, downlink
bursts, and all-zero, all-one and random soft bits. C has no uplink encoder, so the
harness codes uplink blocks from C's own primitives, the CRCs, codes, puncturing tables,
interleavers and burst maps, with MCS-1 P1 corrected as the specification gives it.
Upstream's EGPRS `test_pdtch` block is replayed against `coding_test.ok`. The expected
bursts take the LB-047 and LB-048 corrections: Rust's bursts for USF u are C's for USF
u reversed, and MCS-1 P1 bursts may differ at the two positions of coded bits 71 and
73. C counts two bit errors in a clean MCS-1 P1 uplink block coded as the
specification gives it; Rust counts none.

### RACH and SCH

`rach_encode` encodes an RA into a 36-bit access burst for the cell's `Bsic`, and
`rach_decode` decodes soft bits back with bit-error counts. `RachFormat` picks the 8-bit
RACH and packet access burst or the 11-bit extended packet access burst, whose code is
punctured to the same 36 bits. `sch_encode` and `sch_decode` code the 25 SCH information
bits in a 78-bit synchronisation burst.

The BSIC is added to the six parity bits, as 3GPP TS 45.003 4.6.1 and 5.3.2 specify, so
a burst for another cell fails the parity check. TS 45.003 numbers the information bits
d(0) onwards but leaves their link to the message octets to the layer 3 specifications.
The crate uses C's mapping, which osmo-bts and osmo-pcu use with real phones: the 8-bit
RA least significant bit first, and the 11-bit RA's upper eight bits the same way
followed by its lowest three bits. The six 11-bit bursts in upstream's `coding_test.c`
decode with it. SCH bit d(k) is bit `k % 8` of byte `k / 8`, from the least significant
bit.

Differences from C:

| Input or result | C | Rust |
| --- | --- | --- |
| BSIC above 63 | Uses its low six bits, so BSIC 64 codes like 0 | `Bsic::new` returns `None` |
| RA above 255 (8-bit) or 2047 (11-bit) | Uses its low bits, so 256 codes like 0, and returns 0 | `rach_encode` returns `None` |
| Failed RACH parity check | Returns -1, leaves the RA alone and sets the counts | `ra: None`, with the counts |
| SCH decode | Writes bit 0 of the last byte and leaves its other seven bits as they were | Returns four bytes with those seven bits 0 |
| SCH encode | Ignores the last byte's seven high bits | Ignores them too |
| Failed SCH parity check | Returns -1 and leaves the destination alone | `None` |

C encodes RA and BSIC values that are too large without an error, although its encoders
document a negative return for errors. Rust rejects them instead of sending a burst for a
different RA or cell. `rach_decode` always returns the counts, where C lets the count
pointers be null; like C's SCH decoder, `sch_decode` has no counts.

Every RACH and SCH encode and decode the harness records is compared with C: every RA
with three BSICs, as upstream's `test_rach` and `test_rach_ext` do, every BSIC, the 11-bit
bursts from `coding_test.c`, upstream's `test_sch` blocks, and bursts with errors,
erasures, noise, a wrong BSIC and the other format. With BSIC 63, an all-zero burst
passes the parity check as RA 0 in both C and Rust: all-zero parity plus the inverted
CRC remainder equals the BSIC.

### Convolutional codes and parity

`Gsm0503Code` has a variant for each of the 45 `gsm0503_*` codes, in libosmocore's
order. `c_name` gives the C name, and `code` gives a `ConvCode` for use with
`base::conv`, built from its generator polynomials on first use. C's descriptors are
generated tables; here the output and state tables, and the termination tables of the
recursive AMR codes, are derived from the polynomials. Regular puncturing patterns are
rules and the rest are listed. `xcch_code` returns `Gsm0503Code::Xcch.code()`.

The ten `gsm0503_parity` descriptors are constants on the `base::crc` code types, such
as `FIRE_CRC40` and `CS234_CRC16`.

All 45 descriptors, encodes and decodes, and the parity descriptors with their
compute, set and check results, are compared with C. Upstream's
`conv_gsm0503_test.ok` checks only input and output lengths, because its round trips
use random input, and those lengths are compared too.

### Soft bits

Decoding follows the C SSE and AVX decoders for -127 to 127, which is the documented
soft-bit range. All three C backends give identical results on the recorded frames.
It also accepts -128 without panicking, but that isn't compared with C, because the C
backends disagree there.

## Converted C APIs

C source/header paths are relative to the ignored `libosmocore/` checkout, as in the
[library source guide's API mapping](../README.md#converted-c-api-mapping).

- C sources: `src/coding/gsm0503_coding.c`, `gsm0503_amr_dtx.c`, `gsm0503_interleaving.c`, `gsm0503_mapping.c`, `gsm0503_parity.c`, `gsm0503_tables.c`, generated `src/gsm/gsm0503_conv.c`
- C headers: `include/osmocom/coding/gsm0503_*.h`, `include/osmocom/gsm/gsm0503.h`

- **xCCH:** `gsm0503_xcch_encode`, `gsm0503_xcch_decode`, `gsm0503_xcch_interleave`, `gsm0503_xcch_deinterleave`, `gsm0503_xcch_burst_map`, `gsm0503_xcch_burst_unmap`.
- **TCH/F speech and FACCH/F:** `gsm0503_tch_fr_encode`, `gsm0503_tch_fr_decode` (`net_order` as `FrBitOrder`, `efr` as `TchFrCodec`), `gsm0503_tch_fr_facch_encode`, `gsm0503_tch_fr_facch_decode`, `gsm0503_tch_fr_interleave`, `gsm0503_tch_fr_deinterleave`, `gsm0503_tch_burst_map`, `gsm0503_tch_burst_unmap`; `gsm0503_gsm_fr_map` and `gsm0503_gsm_efr_protected_bits` as private tables.
- **TCH/H speech and FACCH/H:** `gsm0503_tch_hr_encode`, `gsm0503_tch_hr_decode2` (as `tch_hr_decode`, `odd` as `facch_start`), `gsm0503_tch_hr_facch_encode`, `gsm0503_tch_hr_facch_decode`, `gsm0503_tch_hr_interleave`, `gsm0503_tch_hr_deinterleave`, `gsm0503_tch_hr_interleaving` (as `TCH_HR_INTERLEAVING`).
- **TCH/AFS:** `gsm0503_tch_afs_encode` (as `TchAfsBlock`, `codec` as `AmrCodecSet`, `ft` or `cmr` as the in-band `AmrCodecId`), `gsm0503_tch_afs_decode` and `gsm0503_tch_afs_decode_dtx` (as `tch_afs_decode`, `codec_mode_req` as `AmrInBandPhase`, `dtx` as `Option<AmrDtxFrame>`), `gsm0503_afs_ic_ubit` (as `TCH_AFS_IN_BAND`) and `_sbit`.
- **TCH/AHS:** `gsm0503_tch_ahs_encode` (as `TchAhsBlock`, returning `TchAhsModeError` for the modes TCH/AHS lacks), `gsm0503_tch_ahs_decode` and `gsm0503_tch_ahs_decode_dtx` (as `tch_ahs_decode`, `odd` as its inverse `facch_start`, `dtx` as `bool`), `gsm0503_ahs_ic_ubit` (as `TCH_AHS_IN_BAND`) and `_sbit`.
- **AMR DTX detection:** `gsm0503_detect_afs_dtx_frame2` (as `detect_afs_dtx_frame`), `gsm0503_detect_ahs_dtx_frame2` (as `detect_ahs_dtx_frame`, on the 228-bit block), `enum gsm0503_amr_dtx_frames` (as `AmrDtxFrame`), `gsm0503_amr_dtx_frame_name` and `gsm0503_amr_dtx_frame_names` (as `AmrDtxFrame::name`).
- **CSD data channels:** `gsm0503_tch_fr144_encode`, `gsm0503_tch_fr96_encode`, `gsm0503_tch_fr48_encode`, `gsm0503_tch_hr48_encode`, `gsm0503_tch_hr24_encode` (as `tch_csd_encode` with a `CsdFrame` of a `CsdRate`) and their `_decode` functions (as `tch_csd_decode`), `gsm0503_tch_fr24_encode` and `_decode` (as `tch_f24_encode` and `tch_f24_decode`), `gsm0503_tch_f96_interleave` and `_deinterleave`.
- **PDTCH CS-1 to CS-4:** `gsm0503_pdtch_encode`, `gsm0503_pdtch_decode` (as `PdtchBlock` and `PdtchDecoded`); `gsm0503_pdtch_hl_hn_ubit`, `_sbit`, `gsm0503_usf2six`, `gsm0503_usf2twelve_ubit` and `_sbit` as private tables or rules, and `gsm0503_puncture_cs2` and `_cs3` in `Gsm0503Code::Cs2` and `Cs3`.
- **EGPRS PDTCH MCS-1 to MCS-9:** `gsm0503_pdtch_egprs_encode` (as `EgprsDownlinkBlock`, the MCS as `Mcs`, returning `EgprsBursts`), `gsm0503_pdtch_egprs_decode` (as `EgprsDecoded` or `EgprsDecodeError`, `usf_p` dropped: uplink blocks carry no USF), `enum gsm0503_egprs_mcs` (as `Mcs`, without `EGPRS_MCS0`). Private, built from TS 45.003's rules, as the block coders' internals, because their split buffers only make sense inside the block coder and the encode and decode comparisons cover every bit: `gsm0503_mcs1_dl_interleave`, `gsm0503_mcs1_ul_interleave`, `gsm0503_mcs5_dl_interleave`, `gsm0503_mcs5_ul_interleave`, `gsm0503_mcs7_dl_interleave`, `gsm0503_mcs7_ul_interleave`, `gsm0503_mcs8_dl_interleave`, `gsm0503_mcs8_ul_interleave` and their `_deinterleave` inverses, `gsm0503_interleave_mcs5`, `gsm0503_mcs5_dl_burst_map`, `gsm0503_mcs5_ul_burst_map`, `gsm0503_mcs7_dl_burst_map`, `gsm0503_mcs7_ul_burst_map` and their `_unmap` inverses, `gsm0503_mcs5_burst_swap`, `gsm0503_mcs5_usf_precode_table`, `gsm0503_pdtch_edge_hl_hn_ubit` and `_sbit`, all 27 `gsm0503_puncture_mcs*` tables.
- **RACH and SCH:** `gsm0503_rach_ext_encode` (`is_11bit` as `RachFormat`), `gsm0503_rach_decode_ber`, `gsm0503_rach_ext_decode_ber`, `gsm0503_sch_encode`, `gsm0503_sch_decode`.
- **Convolutional codes:** All 45 `gsm0503_*` convolutional codes as `Gsm0503Code` (`gsm0503_xcch` also as `xcch_code`).
- **Parity:** The `gsm0503_parity` descriptors `gsm0503_fire_crc40`, `gsm0503_cs234_crc16`, `gsm0503_mcs_crc8_hdr`, `gsm0503_mcs_crc12`, `gsm0503_rach_crc6`, `gsm0503_sch_crc10`, `gsm0503_tch_fr_crc3`, `gsm0503_tch_efr_crc8`, `gsm0503_amr_crc6`, `gsm0503_amr_crc14` as constants.

Channels other than xCCH, TCH/F speech (FR, EFR and AMR), TCH/H speech (HR and AMR), the CSD data channels, FACCH/F, FACCH/H, PDTCH CS-1 to CS-4, EGPRS PDTCH MCS-1 to MCS-9, RACH and SCH aren't implemented yet.

### C APIs left out

These are in `gsm0503_coding.h`, `gsm0503_amr_dtx.h` or, for `egprs_get_cps`, `gsm_44_060.h`, and have no Rust equivalent.

| C API | Why it's left out |
| --- | --- |
| `gsm0503_rach_encode`, `gsm0503_rach_decode`, `gsm0503_rach_ext_decode` | Deprecated in the header. `rach_encode` and `rach_decode`, which cover `gsm0503_rach_ext_encode` and the `_ber` decoders, replace them |
| `gsm0503_tch_hr_decode` | Deprecated in the header. It returns `gsm0503_tch_hr_decode2`'s frame behind a ToC octet whose FT is always 0, which isn't true RFC 5993. `tch_hr_decode` covers `_decode2` |
| `gsm0503_detect_afs_dtx_frame`, `gsm0503_detect_ahs_dtx_frame` | Deprecated in the header; they are the `_frame2` detectors without the mode id. `detect_afs_dtx_frame` and `detect_ahs_dtx_frame` cover `_frame2` |
| `egprs_get_cps`, `struct egprs_cps` | In libosmogsm's `gsm_44_060.h`, not the coding headers: they parse an RLC/MAC header field and belong with an RLC/MAC port. The EGPRS coders keep TS 44.060's CPS tables privately, and `EgprsDownlinkBlock::from_bytes` and `pdtch_egprs_decode` report the values that have no MCS |

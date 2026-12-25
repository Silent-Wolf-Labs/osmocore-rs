# libosmocore bugs

Building osmocore-rs means recording what each libosmocore function returns for
thousands of inputs and checking it against the 3GPP specifications and libosmocore's
own documentation. This register lists the C bugs that work has found, so none gets
lost before it's reported upstream. Bugs with security impact are added, here and in the
subsystem guides, once they're fixed upstream. The [development approach](README.md#development-approach)
explains what counts as a bug and why Rust doesn't reproduce it.

Each row gives:

- **C:** what the C function does, at the reference revision in the
  [test guide](../osmocore-rs/tests/README.md) unless it says otherwise. For a bug fixed
  upstream, what it did before the fix.
- **Should:** what the specification or C's documented contract asks for.
- **osmocore-rs:** what the preferred API and `compat::` do. Where a C function has no
  error result to report bad input with, `compat` gives C's value and the preferred API
  rejects the input. LB-033 is the one bug both APIs still copy, until its own change.
- **Upstream:** unreported, reported (OS# is an [Osmocom issue](https://osmocom.org/projects/libosmocore/issues)),
  in review (a [Gerrit](https://gerrit.osmocom.org/q/project:libosmocore) change) or fixed
  (the libosmocore commit).

The subsystem guides hold the details and the evidence: the recorded C results in
`osmocore-rs/tests/compatibility/vectors/`, or a probe or sanitizer run where C crashes
or reads past its input. Fixtures keep what C did, including its bugs. Where C is wrong,
the Rust tests expect the value the specification or the contract gives.

A new bug gets the next id, a row here, and a row in its subsystem guide's table. When a
report or fix lands upstream, its row's upstream column changes. Ids aren't reused.

A bug is a result that breaks the specification or C's documented contract. Where C
behaves correctly but its documentation misleads or it leaves a known weakness to its
callers, that is technical debt, kept apart in the
[technical debt register](libosmocore-technical-debt.md). LB-003 and LB-017 turned out
to be technical debt and moved there as TD-002 and TD-003; their ids stay unused here.

## Upstream contributions

These have been reported upstream from this work so far, including one technical
debt entry:

| Entry | Report | Fix |
| --- | --- | --- |
| LB-001 TUAK resync with a 16-byte K | [OS#7119](https://osmocom.org/issues/7119) | [Gerrit 44088](https://gerrit.osmocom.org/c/libosmocore/+/44088), merged as libosmocore 99541457 |
| LB-002 `osmo_sai_name*` not exported | Gerrit only | [Gerrit 44100](https://gerrit.osmocom.org/c/libosmocore/+/44100), merged as c40749ee |
| TD-002 (was LB-003) TUAK test not run by `make check` | Gerrit only | [Gerrit 44092](https://gerrit.osmocom.org/c/libosmocore/+/44092), merged as 794590b5 |
| LB-004 BCD number encoders write one byte too many | [OS#7126](https://osmocom.org/issues/7126) | [Gerrit 44142](https://gerrit.osmocom.org/c/libosmocore/+/44142), merged as 9e62fa16, with osmo-sgsn [Gerrit 44150](https://gerrit.osmocom.org/c/osmo-sgsn/+/44150), merged as 88027e4ae |
| LB-005 NRI limit divides by zero | [OS#7146](https://osmocom.org/issues/7146) | [Gerrit 44187](https://gerrit.osmocom.org/c/libosmocore/+/44187), merged as d2886bf3. So that their libvlr copies check the result: osmo-msc [Gerrit 44220](https://gerrit.osmocom.org/c/osmo-msc/+/44220), merged as 2cff3b28, and osmo-sgsn [Gerrit 44223](https://gerrit.osmocom.org/c/osmo-sgsn/+/44223), merged as 0e4548a0 |
| LB-046 AHS INH frames missed, uninitialized bits read | Gerrit only | [Gerrit 44280](https://gerrit.osmocom.org/c/libosmocore/+/44280), merged as 95dddae3 |

## Authentication and ciphers

Details: [GSM guide](../osmocore-rs/src/gsm/README.md).

| Id | C function | C | Should | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| LB-001 | TUAK `gen_vec_auts` | Checks AUTS with all 32 bytes of the key buffer for a 16-byte K, so it rejects the USIM's AUTS | Use K as provisioned (TS 35.231) | Both use K as it is | Fixed, 99541457 |
| LB-006 | XOR-3G `gen_vec_auts` | Takes AK and MAC-S from the new RAND, not `rand_auts`, the RAND the AUTS was made for | Use the RAND of the failed challenge (TS 33.102 6.3.3, TS 34.108 8.1.2). Every AUTS the harness recorded was made for the new RAND, so C accepted them all | Both use `rand_auts` | Unreported |
| LB-007 | `osmo-auc-gen` | Shifts by the IND length, undefined from 31 bits | Reject lengths past the SQN | Example checks in 64 bits | Unreported |
| LB-008 | `osmo_a5` | A frame number from 1326 x 2^20 overflows an `int` shift | Defined result for any 32-bit count | Unsigned arithmetic | Unreported |
| LB-009 | `_kasumi_kgcore` | A bearer past 5 bits or direction past 1 bit is shifted into the neighbouring fields | Reject values outside the fields (TS 55.216) | Preferred: `Bearer::new` and `bool`. `compat`: panics, as the C function returns nothing | Unreported |
| LB-010 | `gprs_cipher_run` | A direction past 1 is shifted into the bearer bits | Reject it (TS 55.216) | Preferred: `Direction`. `compat`: -22 | Unreported |
| LB-011 | `gprs_cipher_gen_input_ui` | A SAPI from 16 on overflows an `int` | No overflow: SAPI is 4 bits, and the input is 32-bit arithmetic (TS 44.064 A.2.1) | Preferred: `None`. `compat`: 32-bit arithmetic | Unreported |

## Identities and numbers

Details: [GSM guide](../osmocore-rs/src/gsm/README.md).

| Id | C function | C | Should | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| LB-002 | `osmo_sai_name`, `_name2`, `_buf`, `_c` | Declared in `gsm23003.h`, missing from `libosmogsm.map`, so not exported | Exported | Not applicable | Fixed, c40749ee |
| LB-004 | `gsm48_encode_bcd_number` | Checks the length byte against `max_len` but writes one byte more, which libosmogsm's own callers size as the buffer; the length byte wraps modulo 256. ASan: 1-byte stack overflow, reached from osmo-msc with a 23-digit calling number | `max_len` is the buffer size | Preferred: `BcdNumber::encode` returns a `Vec`. `compat`: follows the fix | Fixed, 9e62fa16 |
| LB-012 | `osmo_gen_home_network_domain` | Documents a buffer of at least 33 bytes, writes 34 with the NUL. ASan: 1-byte heap overflow with 33 | Document 34 bytes | `compat` takes a 34-byte array | Unreported |
| LB-013 | `osmo_cgi_name_buf`, `osmo_cgi_ps_name_buf`, `osmo_sai_name_buf` | Format through the static `osmo_lai_name()` and `osmo_rai_name2()` buffers, overwriting a caller's earlier result | `_buf` variants use only the caller's buffer | No static buffers | Unreported |
| LB-014 | `osmo_cgi_name_c`, `osmo_cgi_ps_name_c`, `osmo_sai_name_c` | Don't check `talloc_size` for NULL, unlike the other `_c` variants | Return NULL on allocation failure | Not applicable | Unreported |
| LB-015 | `osmo_parse_home_network_domain`, `osmo_parse_mme_domain` | `sscanf` takes any suffix or none, short, signed and spaced fields and `0x`; `mnc-1` gives 65535; empty text returns -1 | Parse the TS 23.003 section 19 names, as documented | Preferred: `IdentityError::Domain`. `compat`: -22 with the output cleared | Unreported |
| LB-016 | `osmo_plmn_from_bcd`, `gsm48_decode_lai2` | Weighs a hex nibble by its decimal place, so `aaaaaa` gives 1110-1110 | Reject non-decimal digits (TS 24.008 10.5.1.3) | Preferred: `IdentityError::Bcd`. `compat`: C's value, since the C function returns nothing to report an error with | Unreported |
| LB-018 | `osmo_mobile_identity_cmp` | Returns `strncmp`'s result, a byte difference on glibc such as -55, though documented as -1, 0 or 1 | -1, 0 or 1 | Preferred: `Ord`. `compat`: -1, 0 or 1 | Unreported |
| LB-005 | `osmo_nri_v_limit_by_ranges` | Divides by zero (`SIGFPE`) when no range value fits the bit length; reachable from osmo-msc's VTY | Return an error | Preferred: `None`. `compat`: -1, as the fix does | Fixed, d2886bf3 |
| LB-019 | `osmo_nri_ranges_to_str_buf`, `_c` | Writes no commas: `23..42123..142` | `23..42,123..142`, as documented | Both write the commas | Unreported |
| LB-020 | `osmo_nri_range_overlaps_ranges` | A range whose first value is past its last overlaps a range holding one of its ends | `false`: C documents true only when a value of the range is in the list, and this range holds none | Preferred: can't be built. `compat`: `false` | Unreported |

## BSSMAP and the Global Call Reference

Details: [GSM guide](../osmocore-rs/src/gsm/README.md#bssmap).

| Id | C function | C | Should | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| LB-055 | `gsm0808_att_tlvdef` | Defines Connection Release Requested (0x36), LCLS-Correlation-Not-Needed (0x8c) and LCLS-Break-Request (0x8e) as tag and value, so a parser takes the next element's tag as the value, or fails with -2 when the flag is last. C's own `gsm0808_create_lcls_notification` with a break request and `gsm0808_create_ass2` without correlation end in the flag alone, so `osmo_bssap_tlv_parse` returns -2 for both messages | One octet, the tag alone (TS 48.008 3.2.2.3, 3.2.2.118, 3.2.2.120) | Both define them as tag only | Unreported |
| LB-056 | `gsm0808_att_tlvdef` | Gives Resource Available (0x03) 21 octets after its tag and Trace Reference (0x27) one, so parsing goes on from the wrong octet. A RESOURCE INDICATION fails with -2 and an MSC INVOKE TRACE with -3 | 20 and 2 octets (TS 48.008 3.2.2.4 and 3.2.2.39; their lengths of 21 and 3 in 3.2.1 count the tag) | Both use 20 and 2 | Unreported |
| LB-057 | `gsm0808_old_bss_to_new_bss_info_att_tlvdef` | Defines only the field elements it knows, so `tlv_parse` stops with -3 at any other and loses those after it | Skip an unknown field element and go on (TS 48.008 3.1.19.7), which the length in every field element allows (3.2.3) | Both define every unassigned identifier as tag, length and value | Unreported |
| LB-058 | `gsm0808_get_cause` | Returns -22 for a one-octet cause followed by more octets, and takes the first octet of a two-octet cause cut off after it as the cause | Ignore additional octets in an element with a length (TS 48.008 3.1.19.3). A first octet with the extension bit needs a second (3.2.2.5) | Both ignore additional octets. Preferred: `CauseError::Truncated` for a cut-off cause. `compat`: -74 | Unreported |
| LB-059 | `gsm0808_bssmap_name` | Names message 0x45 `CIRC GORUP BLOCK ACK` | `CIRC GROUP BLOCK ACK`, for CIRCUIT GROUP BLOCKING ACKNOWLEDGE | Both spell it right | Unreported |
| LB-060 | `osmo_dec_gcr` | Skips the node ID's length without checking it, so it decodes a reference whose node ID has any length as if it were 2 octets long. It does check the other two lengths | The node ID has 2 octets (TS 29.205 table B.2.1.9.1) | Preferred: `GcrError::NodeIdLength`. `compat`: -2, as for the call reference ID's length | Unreported |
| LB-061 | `gsm0808_enc_cell_id_list2` | Takes up to 127 cells of any kind, but counts them in one octet, which wraps past 255: 37 CGIs write 260 octets after a length octet of 4 (`list_encode`), and a parser takes the rest as other elements. Its `uint8_t` result wraps as well, so 127 LACs, which do fit, return 1 instead of 257 | Refuse a list its length octet can't count, and return the number of bytes appended, as documented | Preferred: `CellIdentifierError::TooLong`. `compat`: an error with nothing written, and a 16-bit result | Unreported |
| LB-062 | `gsm0808_enc_cell_id_list_segment` | Appends a whole Cell Identifier List element, with its identifier and length, after the sequence octet. Every segment has 0x1a and a length where the discriminator belongs, and C's own `gsm0808_dec_cell_id_list_segment` returns -22 for all of them (`segment_decode` with the source `encoder`) | The discriminator follows the sequence octet (TS 48.008 3.2.2.27a) | Both write the specified layout | Unreported |
| LB-063 | `gsm0808_enc_cell_id_list_segment`, `gsm0808_dec_cell_id_list_segment` | Treat the cells of a segment as those of a Cell Identifier List. The decoder reads the PLMN or LAI at the start of a LAC-CI or CI segment as cells, so one with CIs 5 and 6 gives CIs 25330, 9234, 13312 and 1280, and 6 is lost. The encoder leaves the PLMN or LAI out. Discriminator 7 gives -22 | LAC-CI cells follow a PLMN they share, CIs follow a LAI, and discriminator 7 is a list of PLMNs (TS 48.008 3.2.2.27a) | Preferred: `SegmentCells` holds each layout. `compat`: refuses these kinds, since C's struct has no room for the PLMN or LAI | Unreported |
| LB-064 | `gsm0808_enc_cell_id_list_segment` | Writes the sequence octet in all five elements it is documented for, so in 0x71 to 0x74 it takes the place of the discriminator | Only the element 0x6d has a sequence octet (TS 48.008 3.2.2.27a, against 3.2.2.27b to 3.2.2.27f) | Preferred: `CellIdentifierListSegment` has it, `SegmentCells` alone doesn't. `compat`: leaves it out of 0x71 to 0x74 | Unreported |
| LB-065 | `gsm0808_cell_ids_match`, `gsm0808_cell_id_matches_list` | Compare CGIs made from both identifiers, which have no SAC or RAC. Two SAIs with different SACs match, and so do two CGI-PSs with different RACs, also with `exact_match` | Documented: match if the common information does, and with `exact_match` only if the kinds and all values are identical | Both compare the SAC and the RAC | Unreported |
| LB-066 | `gsm0808_cell_id_list_add` | Finds duplicates by encoding both cells, and a CGI-PS is encoded without its RAC. One that differs from a cell in the list only in the RAC isn't added, and 0 is returned | Documented: 0 is returned when all entries already exist in the list, and this one doesn't | Both add it | Unreported |
| LB-067 | `gsm0808_dec_cell_id` | Decodes the element as a list and returns -22 unless that has one cell, so a CI followed by two more octets is refused, though one followed by a single octet isn't | Ignore additional octets in an element with a length (TS 48.008 3.1.19.3) | Both ignore them | Unreported |
| LB-068 | `GSM0808_DATA_RATE_NON_TRANSP_14k5` | 0x14, which asks for nothing the specification defines on one channel | 0x18: 14.5 kbit/s is coded 01 1000 (TS 48.008 3.2.2.11) | `NonTransparentRate::R14k5` is 0x18; `compat` has no such constant | Unreported |
| LB-069 | `gsm0808_dec_channel_type` | Takes the asymmetry preference from bits 2 and 1 of octet 5b, as `byte & 0x60 >> 5` shifts the mask and not the value. What C's own encoder writes for uplink or downlink decodes as not applicable | Bits 7 and 6 (TS 48.008 3.2.2.11) | Both read those | Unreported |
| LB-070 | `gsm0808_dec_channel_type` | Sets `perm_spch_len` to 10 when all nine speech versions say that another follows, though `perm_spch` has 9 entries. `gsm0808_channel_type_name` then reads past them, and `gsm0808_enc_channel_type` aborts | 9: octet 5h is the last (TS 48.008 3.2.2.11) | Both give nine versions | Unreported |
| LB-071 | `gsm0808_dec_channel_type` | Returns -22 for a value over 11 octets | Ignore additional octets in an element with a length (TS 48.008 3.1.19.3) | Both ignore them | Unreported |
| LB-072 | `gsm0808_dec_lcls` | Takes the spare bits of the Configuration and Connection Status Control for part of the value, so 0x11 isn't known and 0xff looks like a missing element | Bits 8 to 5 are spare (TS 48.008 3.2.2.116, 3.2.2.117) and to be ignored (3.1.19.3) | Both ignore them | Unreported |
| LB-073 | `gsm0808_enc_lcls` | For a Global Call Reference whose network ID isn't 3 to 5 octets long, leaves its tag and an unset length octet in the message, appends the other elements, and returns the length of those | Documented: returns 0 on error | Can't be built; `compat` returns 0 and writes nothing | Unreported |
| LB-074 | `osmo_lcls_dump_buf`, `osmo_lcls_dump_c`, `osmo_gcr_dump_buf`, `osmo_gcr_dump` | The first three write the caller's or a new buffer but return a static one, which has the text of an earlier call to `osmo_lcls_dump` or `osmo_gcr_dump`. `osmo_lcls_dump_c` so loses track of what it allocated. `osmo_gcr_dump` writes nothing without a reference, and returns the earlier text too | Documented: return the representation of the argument | `compat` returns a `String` with it, empty without a reference | Unreported |
| LB-075 | `gsm0808_sc_cfg_from_gsm48_mr_cfg` | Sets S8 to S10, S12 and S14 if the AMR configuration has any of their modes. 4.75 kbit/s alone gives all five, which say that up to 12.2 kbit/s is supported. Upstream's test records such results | Only configurations whose modes are all there (TS 28.062 table 7.11.3.1.3-2). C removes S1 for that reason, but none of the others | Both return those | Unreported |
| LB-076 | `gsm48_mr_cfg_from_gsm0808_sc_cfg` | Strips S8 to S15 as option bits. S8, S9, S10, S12 or S14 alone, which an MSC may choose, gives -22 | Each is a configuration with its own modes (TS 28.062 table 7.11.3.1.3-2) | Both give its modes. Next to S0 to S7 they still don't count, as in C | Unreported |
| LB-077 | `gsm0808_create_cipher_complete` | Puts the whole CIPHERING MODE COMPLETE of the mobile station into the Layer 3 Message Contents. osmo-bsc sends that, and osmo-msc expects it. Upstream's `test_create_cipher_complete` records it | Only its octets from the third (TS 48.008 3.1.14.1 and 3.2.2.35) | Preferred: `layer3_contents` is what the caller puts there, and `contents_of` takes it from a message. `compat` leaves out the first two octets, **which osmo-msc can't read** | Unreported |
| LB-078 | The `gsm0808_create_*` builders of BSSMAP messages, `gsm0808_create_dtap`, `gsm0808_prepend_dtap_header` | Return a message of over 255 octets with a length octet that has wrapped, so 256 octets look like none. `gsm0808_create_dtap`, the Layer 3 Information of `gsm0808_create_layer3_2` and the New BSS to Old BSS Information of `gsm0808_create_handover_command` are cut to that remainder, too, if they are over 255 octets | An error, as the header can't count more than 255 octets (GSM 08.06 6.3) | Preferred: `MessageError::TooLong`. `compat`: `None`, or an error that leaves the message as it was | Unreported |
| LB-079 | `gsm0808_create_paging` (deprecated) | Copies the LACs next to each other into an array of larger elements, so only the first is right. Most others are sent as 0 | Documented: "Cell Identity List (where to page)" | Left out; `gsm0808_create_paging2` replaces it | Unreported |
| LB-080 | `gsm0808_create_lcls_notification` | Sends the LCLS-BSS-Status also with an LCLS-Break-Request | Only one of them (TS 48.008 3.2.1.93 note 1) | Preferred: an enum of the two. `compat` sends only the request | Unreported |
| LB-081 | `gsm0808_create_common_id` | Cuts an IMSI of over 15 digits to 15, and so names another subscriber. It refuses other invalid IMSIs | Documented: NULL if encoding failed. An IMSI has up to 15 digits (TS 23.003 2.2) | Preferred: can't be built. `compat` returns `None` | Unreported |
| LB-082 | `gsm0808_create_handover_complete`, `gsm0808_create_handover_failure` | Write the RR Cause with a length octet. `gsm0808_att_tlvdef` and the assignment builders have none, so a receiver reads a cause of 1 and takes the cause for the next element's identifier | An identifier and one octet (TS 48.008 3.2.2.22) | Both write that | Unreported |
| LB-083 | `gsm0808_create_handover_request` | Writes Classmark Information Type 1 with a length octet, and `gsm0808_att_tlvdef` has none. osmo-bsc reads it with that table, so it takes a classmark of 1 and goes on at the wrong octet. Only for a mobile station without a known Classmark 2 | An identifier and one octet (TS 48.008 3.2.2.30) | Both write that | Unreported |
| LB-084 | `gsm0808_create_handover_request_ack` | Drops its `chosen_channel`, since it doesn't set `chosen_channel_present` for `gsm0808_create_handover_request_ack2` | Documented: the same as the `ack2` variant with fewer parameters, and this is one it has | `compat` sends the channel. The preferred API has one message | Unreported |
| LB-085 | `gsm0808_create_handover_complete` | Never sends `chosen_channel`, which osmo-bsc sets | The Chosen Channel between the encryption algorithm and the LCLS-BSS-Status (TS 48.008 3.2.1.12) | Both send it | Unreported |
| LB-086 | `gsm0808_create_vgcs_vbs_area_cell_info` | Sends the message type of a VGCS/VBS ASSIGNMENT REQUEST, 0x07 | 0x3c, VGCS/VBS AREA CELL INFO (TS 48.008 3.2.2.1) | Both send 0x3c | Unreported |
| LB-087 | `gsm0808_create_vgcs_sms` | Writes no message type, and gives the SMS the identifier of the VGCS/VBS Cell Status, 0x70, which a receiver takes for the message type | Message type 0x61, then the SMS to VGCS with the identifier 0x6e (TS 48.008 3.2.1.81) | Both write that | Unreported |
| LB-088 | `gsm0808_create_vgcs_vbs_assign_fail` | Writes the Circuit Pool List if `circuit_pool_present` is set, and never looks at `cpl_present`. So a list alone is dropped, and a pool alone gets a list | Both elements are optional on their own (TS 48.008 3.2.1.55), and each has its flag in the struct | Both send the list if it's there | Unreported |
| LB-089 | `gsm0808_create_uplink_request` | Writes the Mobile Identity without its identifier and length, so a receiver takes its first octet for an element's identifier | An identifier, 0x29, a length and the identity (TS 48.008 3.2.2.41) | Both write that | Unreported |
| LB-090 | `gsm0808_dec_msisdn` | Takes the number of octets from the one before `elem`, and uses its argument `len` only for the result. If `elem` isn't right after its length octet, it reads past the element or cuts the number | Reads the `len` octets of `elem`, as the other decoders do | Preferred: `BcdNumber::decode` takes a length and its octets. `compat` goes by the slice | Unreported |
| LB-091 | `gsm0808_dec_group_callref`, `gsm0808_dec_priority`, `gsm0808_dec_vgcs_feature_flags`, `gsm0808_dec_talker_identity` | Return -22 for an element with more octets than they know | Ignore additional octets in an element with a length (TS 48.008 3.1.19.3), as `gsm0808_dec_data_identity` does | Both ignore them | Unreported |
| LB-092 | `osmo_gad_enc_lat`, `osmo_gad_enc` | Gives 90 degrees the code 2^23 without its top bit, so the poles become the equator: 0 for the north, 0x800000 for the south | The last code, 2^23 - 1, whose range includes the pole (TS 23.032 6.1) | Both give that | Unreported |
| LB-093 | `osmo_gad_enc_lon`, `osmo_gad_enc` | Rounds negative longitudes toward 0, so most get the code one step, 21.5 micro-degrees, too far east | N <= 2^24 / 360 X < N + 1 (TS 23.032 6.1) | Both give that | Unreported |
| LB-094 | `osmo_gad_raw_read`, `osmo_gad_raw_write`, `gsm0808_create_perform_location_response` | `struct gad_raw_ha_ell_point_unc_ell` has 3 octets of altitude, so a high accuracy point with uncertainty ellipse is read and written with 16 octets, and a right one is refused | 13 octets, without an altitude (TS 23.032 7.3.3a) | Both have 13 | Unreported |
| LB-095 | `osmo_gad_dec` | Returns -22 if the spare bit of the uncertainty code is set | Ignore spare bits (TS 48.008 3.1.19.3, TS 49.031 10) | Both ignore it | Unreported |
| LB-096 | `osmo_bssmap_le_ie_dec_location_type` | Leaves the location information, and an unknown method, in `lt` after an error | `lt` is cleared on error, as its documentation says | `compat` clears it. Preferred: an error has no value | Unreported |
| LB-097 | `osmo_bssmap_le_ie_dec_location_type`, `osmo_lcs_cause_dec`, and `osmo_bssap_le_dec` for an LCS Priority, LCS QoS or Geographic Location | Return -22 for an element with more octets than they know | Ignore additional octets in an element with a length (TS 48.008 3.1.19.3) | Both ignore them | Unreported |
| LB-098 | `osmo_bssmap_le_ie_dec_location_type` | Returns -22 for the positioning methods 4 and 5, assisted GANSS without and with assisted GPS | Both are assigned (TS 49.031 10.18) | Both read them | Unreported |
| LB-099 | `osmo_gad_enc` | Returns the size of a pointer, so 4 where pointers have 32 bits. Found by reading: the 64-bit records have 8 | The 8 octets it wrote, as its documentation says | `compat` returns 8 | Unreported |

## BSSLAP

Details: [GSM guide](../osmocore-rs/src/gsm/README.md).

| Id | C function | C | Should | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| LB-100 | `osmo_bsslap_dec` | Reads the Location Area Code, TFI and Power-Up Starting Time as elements with a length octet, so it returns -22 for nearly every Reset that has one: of 256 location area codes ending in 0x17, only 0x0117 is read | A value of 2, 1 and 2 octets right after the identifier (TS 48.071 5.19, 5.31, 5.32) | Both have the specification's formats | Unreported |
| LB-101 | `osmo_bsslap_dec` | Reads the RRLP element with a length of one octet, so it returns -22 for a message that has one, unless its octets happen to look like other elements, as those of a length of 1 do | Two octets of length (TS 48.071 5.16). The MS Position messages that carry it aren't in C's decoder | Both have two | Unreported |
| LB-102 | `osmo_bsslap_iei_names`, `osmo_bsslap_iei_name` | Declared in `bsslap.h`, missing from `libosmogsm.map`, so a program that uses them doesn't link | Exported | `ElementId::name` | Unreported |

## BSSMAP-LE

Details: [GSM guide](../osmocore-rs/src/gsm/README.md#bssmap-le).

| Id | C function | C | Should | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| LB-103 | `osmo_bssap_le_dec` | Returns 0 for a Reset whose cause it can't read, with -22 or -74 as the cause: it looks for a negative number in an enum without a sign | -22, as the error after that check says | Both return the error | Unreported |
| LB-104 | `osmo_bssap_le_dec` | Never sets `bssmap_le_err` in its error, so the message type, the element, the LCS cause and the BSSLAP error that it found are lost, but for the text | The error of the BSSMAP-LE message, for which `struct osmo_bssap_le_err` has the field | `compat` sets it. Preferred: `BssmapLeError` | Unreported |
| LB-105 | `osmo_bssap_le_dec` | Returns -22 for an IMSI or IMEI element whose value has another type of identity | The receiver ignores that type (TS 49.031 10.11, 10.29) | Both ignore it | Unreported |
| LB-106 | `osmo_bssap_le_dec` | Reads ten multilateration elements, such as Coverage Class and Random ID, as elements with a length octet, so it returns -22 for nearly every message that has one | One octet right after the identifier, two for Multilateration Timing Advance and Random ID, and 18 for Random ID Set (TS 49.031 10.34, 10.36 to 10.39, 10.41 to 10.45). Tables of clause 9 call some of them TLV, but with a length that has no room for the octet | Both have the formats of the figures | Unreported |
| LB-107 | `osmo_bssap_le_dec` | Returns -22 for an APDU whose protocol ID has the spare bit set | The receiver ignores spare bits (TS 49.031 10, 10.3) | Both ignore it | Unreported |
| LB-108 | `osmo_bssmap_le_iei_names`, `osmo_bssmap_le_iei_name` | Declared in `bssmap_le.h`, missing from `libosmogsm.map`, so a program that uses them doesn't link | Exported | `ElementId::name` | Unreported |

## GSM 05.02 and GSM utilities

Details: [GSM guide](../osmocore-rs/src/gsm/README.md).

| Id | C function | C | Should | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| LB-021 | `gsm0502_hop_seq_gen` | Divides by zero for an empty mobile allocation | Return an error | `HopError::EmptyAllocation` | Unreported |
| LB-022 | `gsm0502_hop_seq_gen` | Reads past RNTABLE for an HSN above 63 | Reject it: HSN is 6 bits (TS 45.002 6.2.3) | `HopError::InvalidHsn` | Unreported |
| LB-023 | `gsm0502_calc_paging_group` | Takes the -1 that `rsl_ccch_conf_to_bs_cc_chans` returns for a reserved `CCCH_CONF` code as a channel count, so the arithmetic wraps | Reject it (TS 44.018 10.5.2.11) | Preferred: `None`. `compat`: C's value, since the C function returns an unsigned count with no error value | Unreported |
| LB-024 | `gsm0502_get_n_pag_blocks`, `gsm48_number_of_paging_subchannels` | `BS_AG_BLKS_RES` above 2 on a combined channel wraps the block count | Reject it (TS 45.002 7, table 5) | Preferred: `None`. `compat`: C's value, since the C functions return an unsigned count with no error value | Unreported |
| LB-025 | `gsm_rfn2fn` | Aborts for an RFN of 42432 or more | Return an error | `None` | Unreported |
| LB-026 | `dbm2rxlev` | Overflows an `int` for dBm within 110 of `INT_MAX` | RxLev 63 | 63 | Unreported |
| LB-027 | `gsm_fn2gsmtime` | Keeps a frame number past the hyperframe, and `t1` truncates | Frame numbers are below 2715648 (TS 45.002 4.3.3) | Preferred: `None`. `compat`: C's value, since the C function has no error result | Unreported |
| LB-028 | `gsm_gsmtime2fn` | T1, T2 or T3 out of range reduce the result | Reject them | Preferred: `None`. `compat`: C's value, since the C function has no error result | Unreported |
| LB-029 | `osmo_dump_gsmtime` | Prints `(uint8_t)fn % 52`, the low byte modulo 52, so the last field is wrong from frame 256 on | `fn % 52` | Both print `fn % 52` | Unreported |
| LB-030 | `gsm_septet_pack` | Padding above 7 shifts by a negative amount. Upstream 09eaddbb (OS#7059) fixed only the output overflow | Reject it | Preferred: `None`. `compat`: -22 | Unreported |
| LB-031 | `gsm_7bit_encode_n` and friends | Byte 0xff reads past the conversion table | Treat it as a byte with no septet | No septet | Unreported |
| LB-032 | `gsm_7bit_decode_n_hdr` | A header longer than the message wraps the septet count in 8 bits and reads on | Decode no septets | Preferred: `None`. `compat`: empty text | Unreported |
| LB-033 | 7-bit default alphabet | One table holds both directions and the extension characters, so accented letters, `§`, `¿`, Greek letters, `€`, escapes and form feed don't follow the standard | TS 23.038 6.2.1 and 6.2.1.1 | Both copy C (to fix, separate change) | Unreported |

## TLV

Details: [GSM guide](../osmocore-rs/src/gsm/README.md#tlv).

| Id | C function | C | Should | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| LB-034 | `tlv_encode_one` and the Tvlv and GAN writers | Truncate a length to its field; write Tvlv and GAN lengths and GAN tags from `0x8000` that parse back as the other form | Reject what the field can't hold | Both return `ValueTooLong` or `TagTooLarge` | Unreported |
| LB-035 | `osmo_tlvp_merge` | Copies each value but leaves its length 0 | Keep the length | Both keep it | Unreported |
| LB-036 | `osmo_tlvp_copy` | Copies no values, only lengths | Copy the values | Preferred: `Clone`. `compat`: a full copy | Unreported |
| LB-037 | `msgb_vtvlv_gan_put` | Returns a wrong pointer | Point after the element written | Returns nothing | Unreported |
| LB-038 | `tlv_parse_one` and friends, `tlvp_val16_unal`, `tlv_encode_one` | Read one byte past an exhausted buffer for an LV tag, and past a short value | Stay within the input | Error or `None` | Unreported |

## Speech codecs

Details: [codec guide](../osmocore-rs/src/codec/README.md).

| Id | C function | C | Should | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| LB-050 | `osmo_amr_rtp_dec` | Reads a SID frame's mode indication from bits 3 to 1 of the payload's seventh byte with bit 3, d(36), as the most significant bit. TS 26.101 4.2.3 sends it least significant bit first, so modes 1 and 4, and 3 and 6, are returned as each other (`sid` records). Upstream's test only uses mode 2, whose bits read the same both ways. osmo-bts writes this `cmi` into the L1 payload as the mode of a SID frame (`common/msg_utils.c`) | The mode indication mi(0) to mi(2) with d(36) as mi(0), the least significant bit | `AmrSidFrame::mode_indication`; `compat` returns the indicated mode | Unreported |
| LB-051 | `osmo_amr_rtp_dec` | Checks the payload length against the frame's length without the 2-byte header, so it accepts a payload one or two bytes short and returns a length past its end (`length` records for frame types 0 to 8). For a 5- or 6-byte SID payload it reads the mode indication and STI from the seventh byte, past the payload (`sid_short`) | Reject a payload shorter than the header and its frame | `amr_rtp_decode` returns `TooShort`; `compat` returns -95 | Unreported |
| LB-052 | `osmo_amr_s_to_d`, `osmo_amr_d_to_s` | Document `n_bits` as the number of bits in both buffers and accept any `n_bits` up to the mode's length, returning it. With fewer, `osmo_amr_s_to_d` reads input positions past `n_bits` and `osmo_amr_d_to_s` writes output positions past it: 47 past `n_bits` 122 for 12.2 kbit/s (`n_bits_half`). No Osmocom caller passes a partial frame | Stay within the `n_bits` positions documented; since a partial frame can't be reordered within them, reject it | `AmrMode::s_to_d` and `d_to_s` take whole frames; `compat` returns -22 for an `n_bits` other than 0 and the mode's length | Unreported |
| LB-053 | `osmo_fr_check_sid`, `osmo_efr_check_sid` | Read `rtp_payload[0]` for the signature before looking at `payload_len`, so with `payload_len` 0 they read a byte past the payload. They return `false` either way | Stay within the `payload_len` bytes given, as `osmo_hr_check_sid` does | The frame functions take whole frames; `compat` returns `false` without reading an empty payload | Unreported |
| LB-054 | `osmo_ecu_frame_in`, `osmo_ecu_frame_out` (`fr_ecu_input`) | On an invalid SID frame, only resets the lost SID count and keeps its state. If comfort noise is being muted, muting goes on to silence (`invalid_sid_in_muting`), and if it already fell silent it stays silent (`invalid_sid_after_muting`). After speech, the old speech frame is repeated and muted as if speech frames were lost (`invalid_sid_after_speech` and two more). osmo-bts doesn't show it, as it takes no ECU output during a DTX pause, which an invalid SID frame starts (`common/l1sap.c`) | Substitute the last valid SID frame and apply the procedure for valid SID frames (TS 46.031 6.1.2): comfort noise at its level until the second lost SID frame. Its note also allows the last good speech frame after a speech burst | `FrEcu` and `compat` give comfort noise from the last valid SID frame, or the last good speech frame if there was none | Unreported |

## Channel coding

Details: [channel coding guide](../osmocore-rs/src/coding/README.md).

| Id | C function | C | Should | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| LB-039 | `gsm0503_rach_ext_encode`, `gsm0503_rach_encode`, the decoders and SCH | Use the low bits of an RA above 255 or 2047 and of a BSIC above 63, and return 0 though documented to return a negative value on error | Return an error | `Bsic::new` and `rach_encode` return `None` | Unreported |
| LB-041 | `gsm0503_pdtch_decode` | For CS-1, returns the USF through `usf_p` with its three bits reversed: d(0) as the most significant bit, so USF 1 reads as 4 and 3 as 6. CS-2 to CS-4, the encoder and the decoded block's own first byte take d(0) as the least significant bit | The block's USF, as for CS-2 to CS-4 | `PdtchDecoded::usf` is the block's USF | Unreported |
| LB-042 | `gsm0503_tch_afs_decode_dtx`, `gsm0503_tch_ahs_decode_dtx` | Reads no in-band data from most SID frames. TCH/AFS: a SID_FIRST reports no CMI, CMC or CMR, and a SID_UPDATE neither its CMI nor its CMC or CMR. TCH/AHS: only a SID_FIRST_P2 reports its in-band data; a SID_UPDATE, SID_FIRST_P1, SID_FIRST_INH and SID_UPDATE_INH report none. A SID_UPDATE's mode indication, and on TCH/AFS a SID_FIRST's, is the first codec of the set when CMI is expected, otherwise the mode of `*ft`, though a TCH/AHS SID_UPDATE carries its own CMI | Report the CMI or CMC/CMR a SID_FIRST, SID_FIRST_P1, SID_FIRST_P2 or SID_FIRST_INH carries, the CMI and CMC/CMR of a SID_UPDATE and the CMI of a SID_UPDATE_INH, and give the frame the indicated mode (TS 45.009 3.2.1.2, TS 45.003 3.9.1, 3.9.2 and 3.10.1 to 3.10.5, TS 26.101 4.2.3) | `tch_afs_decode` and `tch_ahs_decode` report them in `cmi` and `cmr` and use the CMI for the mode indication | Unreported |
| LB-043 | `gsm0503_tch_afs_decode_dtx`, `gsm0503_tch_ahs_decode_dtx` | When a CMC or CMR is expected, writes an ONSET's CMI to `*cmr` as a request | An ONSET carries the CMI of the speech that follows, whatever the phase (TS 45.009 3.2.1.2) | `cmi` | Unreported |
| LB-044 | `gsm0503_tch_afs_decode_dtx`, `gsm0503_tch_ahs_decode_dtx` | Writes an ONSET's id, and on TCH/AHS a SID_FIRST_P2's, to `*ft` without checking it against `codecs`; the next decode that expects a CMC or CMR reads `codec[*ft]` past the active codec set. A TCH/AHS SID_FIRST_P2 in the CMI phase reads `codec[id]` past the set at once for its mode indication (`sid_first_p2_small_acs` gets the byte after a 2-codec set) | Keep the frame type within the active codec set it indexes | A `last_cmi` beyond the `AmrCodecSet` decodes to no frame, and so does a SID_FIRST_P2 whose id is beyond it | Unreported |
| LB-045 | `gsm0503_tch_ahs_decode`, `gsm0503_tch_ahs_decode_dtx` | Decides FACCH/H from seven of its eight stealing flags: `hu` of bursts 0 to 3 and `hl` of bursts 2 to 4, leaving out `hl` of burst 5. `gsm0503_tch_hr_decode2` sums all eight. So a speech block whose own four flags are set, with clear flags after it, decodes as a failed FACCH/H instead of speech (`speech_*_stealing_flags_0`), and a FACCH/H can be lost when burst 5's flag outweighs the others | Decide from all eight flags that mark a FACCH/H (TS 45.003 4.3.5) | `tch_ahs_decode` sums all eight, as `tch_hr_decode` does | Unreported |
| LB-046 | `gsm0503_detect_ahs_dtx_frame2`, `gsm0503_tch_ahs_decode_dtx` | The SID_FIRST_INH and SID_UPDATE_INH checks compare every other bit from c(33) to c(455) with the marker restarted at c(33). An INH block puts its marker in the odd bits c(17) to c(227) of the 228-bit block as IM(k - 16), next to the inhibited frame's marker in the even bits, so correctly sent INH blocks are missed; only upstream's own samples, laid out to match, are detected. `gsm0503_tch_ahs_decode_dtx` passes its 228-bit block, so the checks read 114 soft bits it never wrote: the same block decodes as SID_FIRST_INH or as speech depending on what was on the stack (`run_tch_ahs_vector.sh --uninitialized`). A missed INH block decodes as speech and can pass the 6-bit CRC (`sid_update_inh_1` gives a 13-byte frame) | Compare c(16) to c(227) with the inhibited frame's marker at the even bits and the inverse at the odd ones, and read only the block (TS 45.003 3.10.2 and 3.10.5) | `detect_ahs_dtx_frame` takes the 228-bit block and checks both markers | Fixed, 95dddae3 |
| LB-047 | `gsm0503_pdtch_egprs_encode` | For MCS-5 to MCS-9, indexes `gsm0503_mcs5_usf_precode_table` by the USF value, but the table's rows are in the order of TS 45.003 5.1.9.1.2.1, d(0)d(1)d(2) read with d(0) as the most significant bit. d(0) is the USF's least significant bit (TS 44.060 10.0b.3.2), so USF 1 and 4, and 3 and 6, are sent as each other. The MCS-1 to MCS-4 table, `gsm0503_usf2twelve_ubit`, is indexed correctly | The code word of the block's USF | `pdtch_egprs_encode` sends the USF's code word | Unreported |
| LB-048 | `gsm0503_puncture_mcs1_p1` | Marks coded bit 71 sent and 73 left out. TS 45.003 5.1.5.1.4 sends 73, which is 10 past 63 like 136, 199 and every other bit in the 63-bit pattern; C's row for 63 to 83 clears offset 8 instead. C's decoder counts two bit errors in a clean block coded as the specification gives it (`cps_type3_11`) | Send C(73), leave out C(71) | Sends C(73) | Unreported |
| LB-049 | `gsm0503_pdtch_egprs_decode` | Counts every bit of the data block's mother code in `n_bits_total`, the bits puncturing leaves out included: 588 for MCS-1 to 1836 for MCS-6, and per data block for MCS-7 to MCS-9, while `n_errors` counts only bits that were sent. The ratio understates the bit error rate | The coded data bits sent, as other decoders count | `total_bits` counts the bits sent | Unreported |

## Packed bits

Details: [base guide](../osmocore-rs/src/base/README.md#packed-bits-and-cursor-based-bit-vectors).

| Id | C function | C | Should | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| LB-040 | `osmo_pbit2ubit` | With zero bits, reads `in[0]`, writes its top bit to `out[0]` and returns 1 | Read and write nothing and return 0 | `unpack_into` returns 0 and touches neither slice | Fixed, 36e92721 (OS#7052, not from this work) |

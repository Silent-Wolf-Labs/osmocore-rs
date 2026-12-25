# libosmocore technical debt

This register lists weaknesses in libosmocore that porting has found and that aren't
bugs: C gives the results the specification asks for, but its documentation misleads,
or it leaves a known weakness for every caller to handle. The
[bug register](libosmocore-bugs.md) holds the bugs, where results break the
specification or C's documented contract.

Rust gives the same results as C for these wherever C is used as intended, and documents
the difference in its API where it adds something, such as a clearer parameter or extra
information for the caller. Where the weakness is a precondition C leaves to its callers,
the Rust API may remove it instead (TD-005); its tests then take the expected value from
C used as intended. Fixtures are unaffected.

Each row gives:

- **C:** what the C function does and what its documentation says, at the reference
  revision in the [test guide](../osmocore-rs/tests/README.md).
- **Debt:** what makes it hard to use correctly.
- **osmocore-rs:** what the Rust API does about it.
- **Upstream:** unreported, reported, in review or fixed, as in the bug register.

A new entry gets the next `TD-` id, a row here, and a mention in its subsystem guide.
Ids aren't reused. An entry moved from the bug register keeps its old `LB-` id in its
row.

## Authentication and ciphers

Details: [GSM guide](../osmocore-rs/src/gsm/README.md).

| Id | C function | C | Debt | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| TD-002 (was LB-003) | `tests/testsuite.at` | Builds `tuak_test` but never runs it. TUAK's results were correct | `make check` didn't cover TUAK, so a regression there would have gone unnoticed | Not applicable | Fixed, 794590b5 |

## Identities and numbers

Details: [GSM guide](../osmocore-rs/src/gsm/README.md).

| Id | C function | C | Debt | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| TD-003 (was LB-017) | `osmo_mobile_identity_decode` | A failure returns an error and zeroes the struct, so the TMSI is 0. The documentation promises both all-zero digits and `tmsi == GSM_RESERVED_TMSI`, which share a union and can't both hold; `_from_l3_buf` leaves `GSM_RESERVED_TMSI` when its own checks fail | A caller that tests the TMSI against `GSM_RESERVED_TMSI` after a failure, as documented, doesn't see it; the documentation should match the union | Preferred: error only. `compat`: zeroes, as C does | Unreported |

## BSSMAP

Details: [GSM guide](../osmocore-rs/src/gsm/README.md#bssmap).

| Id | C function | C | Debt | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| TD-011 | `gsm0808_get_cause` | Documented to return the "Cause value". For a two-octet cause it returns only the second octet, which is for national use (TS 48.008 3.2.2.5). Upstream's `test_create_cipher_reject_ext` expects that, so it's intended | A caller can't tell a national cause from the one-octet cause with the same number: `80 41` and `41`, GERAN Iu-mode failure, both give 0x41. `gsm0808_cause_class` of the result isn't the cause's class either. `gsm0808_enc_cause` takes both octets, so the two aren't inverses | Preferred: `Cause` keeps the class and tells the two apart. `compat`: C's value | Unreported |
| TD-012 | `gsm0808_dec_cell_id_list2` | Decodes a list that ends before its first whole cell as an empty list, and returns 1. Only LAC-CI gives -22. `gsm0808_enc_cell_id_list2` writes such lists too | The layouts in TS 48.008 3.2.2.27 have one cell or more, so the element is too short, but a caller must check `id_list_len` itself to see it | Preferred: `CellIdentifierError::Truncated`, and `NoCells` when encoding. `compat`: C's results | Unreported |
| TD-013 | `gsm0808_cell_ids_match` | Documented to return false always for `CELL_IDENT_NO_CELL` and `CELL_IDENT_BSS`. It returns true for two of the same kind. Upstream's `test_gsm0808_cell_id_to_from_cgi` expects that for NO-CELL, so it's intended | A caller who relies on the documentation to treat BSS apart takes two BSS identifiers, perhaps of different BSSs, as a match | Both match them, and the documentation says so | Unreported |
| TD-014 | `gsm0808_cell_id_from_cgi` | Makes a SAI with SAC 0 and a CGI-PS with RAC 0, since a CGI has neither, and doesn't document it | A caller can't tell a made-up 0 from a real one | Preferred: `CellIdentifier::from_cgi` returns `None` for these kinds. `compat`: C's values | Unreported |
| TD-015 | `gsm0808_enc_encrypt_info`, `gsm0808_enc_channel_type` | Write Encryption Information without an algorithm or with a key that isn't 8 octets long, and a Channel Type without speech versions. C's own decoders refuse all three. An asymmetry preference without allowed rates is left out without a word | TS 48.008 3.2.2.10 and 3.2.2.11 don't allow these elements, as a FIXME in C says of the key. A caller has to check its values, since the result looks like success | Preferred: errors, or can't be built. `compat`: C's results | Unreported |
| TD-016 | `gsm0808_enc_speech_codec2`, `gsm0808_enc_speech_codec_list2` | On an error, leave the element's tag, an unset length and the codecs written so far in the message | A caller that goes on with the message sends a broken element. The documentation doesn't say to discard it | Both write nothing on an error | Unreported |
| TD-017 | `gsm48_mr_cfg_from_gsm0808_sc_cfg` | Gives S1 the 12.2 kbit/s mode for half rate too, where the configuration doesn't have it (TS 28.062 table 7.11.3.1.3-2). It isn't told the rate, and doesn't say so | A caller must take the mode out for HR_AMR itself | Preferred: `AmrConfigurations::active_set` takes the codec type. `compat`: C's results | Unreported |
| TD-018 | `gsm0808_create_cipher2`, `gsm0808_create_classmark_update`, `gsm0808_create_lcls_conn_ctrl_ack`, `gsm0808_create_lcls_notification`, `gsm0808_create_handover_request`, `gsm0808_create_handover_request_ack2`, `gsm0808_create_handover_complete`, `gsm0808_create_handover_performed`, and the builders with a `uint8_t` cause | Don't check their arguments: they permit A5/4 without a Kc128, write classmarks of any length, also 0, take `GSM0808_LCLS_STS_NA` for a status and send it as 0xff, write a cause of 0x80 or more as if it had one octet, and leave out the mandatory classmark of a HANDOVER REQUEST and Layer 3 Information of its acknowledge if they aren't given | TS 48.008 3.2.1.30, 3.2.1.29, 3.2.2.119, 3.2.2.5, 3.2.1.8 and 3.2.1.10 don't allow these, and the documentation doesn't say that a caller has to check | Preferred: errors, or can't be built. `compat`: C's results | Unreported |
| TD-019 | `gsm0808_create_paging2`, `gsm0808_create_handover_request` | Don't check the IMSI. A character that isn't a hex digit counts as 0, the 17th and later ones are ignored, and an empty one is sent. Over 32 characters abort. `gsm0808_create_common_id` refuses most such IMSIs | A caller that passes on a broken IMSI pages or hands over another subscriber, and sees no error | Preferred: `Imsi` has 6 to 15 decimal digits. `compat`: C's results, and `None` where C aborts | Unreported |
| TD-020 | `gsm0808_create_notification_data`, `gsm0808_create_uplink_reject_cmd`, `gsm0808_enc_talker_identity`, and the builders of group call messages with a talker priority, cell status, assignment requirement, DTX flag or VSTK_RAND | Don't check their arguments. An MSISDN that can't be encoded is left out, and the message is sent without it; application data can have under 9 octets; the rejected talker priority can be sent without the current one, though both have the same identifier; a talker identity can have 0 bits; and unknown codes and spare bits are sent | A caller sees no error. A receiver takes a rejected priority that's alone for the current one, and can't read the others (TS 48.008 3.2.1.61, 3.2.2.91 and 3.2.2.98) | Preferred: errors, or can't be built. `compat`: C's results | Unreported |
| TD-021 | `osmo_gad_enc_lat`, `osmo_gad_enc_lon` | Add nearly a micro-degree, away from 0, before they look for the code, so that decoded coordinates get their code again. The documentation doesn't say so | The code of exact micro-degrees can be one too high | Both do the same, and say so. Negative longitudes don't need it (LB-093) | Unreported |
| TD-022 | `osmo_gad_enc_unc` | Rounds down, and the documentation in `gad.h` has 18'000'000 mm as the largest uncertainty, though it's 1'806'627'477 | The circle sent can be smaller than the one given, and a caller may limit it to 18 km | Preferred: `Uncertainty::from_millimeters` rounds up. `compat`: C's results | Unreported |
| TD-023 | `osmo_gad_raw_read` | Refuses an area with octets after its end | A receiver has to ignore additional octets in an element (TS 48.008 3.1.19.3), so a caller has to cut them off first | Preferred: `Area::decode` ignores them. `compat`: C's results | Unreported |
| TD-024 | `gsm0808_create_perform_location_request`, `gsm0808_create_perform_location_response`, `osmo_bssmap_le_ie_enc_location_type`, `osmo_lcs_cause_enc` | Don't check their arguments. An identity that isn't an IMSI and a diagnostic of another cause are left out, reserved location types are sent, and a response can have an estimate and a cause. A request for a location can't have the LCS Client Type and LCS QoS | A caller sees no error. TS 48.008 3.2.1.71 wants both elements in such a request, and 3.2.1.72 a cause only after a failure | Preferred: errors, or can't be built. `compat`: C's results | Unreported |

## BSSLAP

Details: [GSM guide](../osmocore-rs/src/gsm/README.md).

| Id | C function | C | Debt | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| TD-025 | `osmo_bsslap_dec` | Reports a message without any element as "failed to parse TLV structure", with the LCS cause "unspecified" and no element. If another element is there, the missing one is named, with the cause "data missing" | A caller that answers with the cause, or logs the error, gets the less useful one for the emptiest message | Preferred: `BsslapError::Missing`. `compat`: C's results | Unreported |
| TD-026 | `osmo_bsslap_enc` | For a message type it doesn't have, such as MS Position Command, returns -95 and leaves the type's octet in `msg`. The documentation doesn't say so | A caller that goes on with the message sends that octet | Preferred: can't be built. `compat`: C's results | Unreported |

## BSSMAP-LE

Details: [GSM guide](../osmocore-rs/src/gsm/README.md#bssmap-le).

| Id | C function | C | Debt | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| TD-027 | `osmo_bssap_le_dec` | Returns -22 for a Perform Location Request with an LCS Client Type that TS 49.031 10.14 reserves | An SMLC can't tell where a mobile station is because it doesn't know who asks, once a release assigns another type | Preferred: `LcsClientType` keeps the octet. `compat`: C's results | Unreported |
| TD-028 | `osmo_bssmap_le_msgt_names` | Has "CONNECTION ORIENTED INFORMATON" and "PERFORM LOCATION INFO" for the names in TS 49.031 table 10.1 | A search of the logs for the message's name finds nothing | Preferred: the specification's names. `compat`: C's | Unreported |
| TD-029 | `osmo_bssmap_le_msgt` | Takes the length of the message, which can be 257 with its header, as a `uint8_t` | The length of a message of 256 or 257 octets becomes 0 or 1, and the result -1 | `compat` takes a slice. Preferred: `Message::decode` | Unreported |
| TD-030 | `osmo_bssap_le_enc` | Doesn't check what it's given. It leaves out an identity of another type than its element's, and sends reserved values, any kind of cell, a response with an estimate and a cause, and a request for a location without a client type | A caller sees no error. TS 49.031 9.1 wants the client type and a CGI or LAC-CI, and 9.2.4 no estimate with a cause | Preferred: errors, or can't be built. `compat`: C's results | Unreported |

## Speech codecs

Details: [codec guide](../osmocore-rs/src/codec/README.md).

| Id | C function | C | Debt | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| TD-006 | `osmo_amr_rtp_dec`, `osmo_amr_rtp_enc` | Call the Q bit `bfi`, documented as the "Bad Frame Indicator", though it holds the Q bit (`AMR_GOOD`, 1, for a good frame). `osmo_amr_rtp_dec` documents `sti` as the SID type indicator but gives 0 or 16, the bit in place. `osmo_amr_rtp_enc` shifts any `bfi` into the ToC unchecked, so 2 or 3 sets the frame type's low bit (`bfi` records) | Callers must know that `bfi` is the inverse of a bad frame indicator and that `sti` is only true or false. osmo-bts tests `sti` for truth, which works | `AmrRtpFrame::good` and `AmrSidFrame::is_update`; `compat` keeps C's values | Unreported |
| TD-007 | `osmo_amr_rtp_dec`, `osmo_amr_rtp_enc` | Encode and decode frame types 9 to 14 as frames with no data. RFC 4867 4.3.2 says the EFR comfort noise types 9 to 11 MUST NOT be used and a receiver SHOULD discard a packet with 9 to 14 | Each caller must check the frame type before using the frame | `amr_rtp_decode` returns `FrameType`, and `AmrRtpPayload` can't express them; `compat` keeps C's results | Unreported |
| TD-008 | `osmo_efr_check_sid`, `osmo_fr_check_sid` | Check `payload_len` only through the positions of the SID field. The EFR field ends in byte 28, so a 29- or 30-byte payload with the code word passes (`length` records); FR's reaches the last byte, so FR needs all 33. `osmo_hr_check_sid` rejects a payload shorter than its frame | Callers must check an EFR payload's length themselves before treating it as a SID frame | `efr_check_sid` takes a 31-byte frame; `compat` keeps C's result | Unreported |
| TD-009 | `osmo_ecu_frame_in`, `osmo_ecu_frame_out` | Have no time alignment flag (TAF), which TS 46.031 6.1 uses to tell when a SID frame is due. The FR ECU counts `osmo_ecu_frame_out` calls instead and mutes from the 48th since the last SID frame, which a comment in `ecu_fr.c` explains but `ecu.h` doesn't | The first SID frame of a pause needn't be aligned, so the second one due can come up to 23 frames before the 48th and muting starts that much late. The count also only runs if the caller asks for a frame every 20 ms | `FrEcu` counts as C does, and its documentation says so | Unreported |
| TD-010 | `osmo_ecu_frame_out` | TS 46.011 clause 6 chooses the grid positions of muted speech randomly. The FR ECU draws them from PRBS-15, which always starts at register value 1, so each new ECU's first 64 positions are the same and 43 of them are 0; position 1 first comes in the 27th muted frame | Early muted frames, the most common ones, hardly vary their grid position. The clause is guidance, so this breaks no requirement | `FrEcu` draws the same positions, so its frames equal C's | Unreported |

## Channel coding

Details: [channel coding guide](../osmocore-rs/src/coding/README.md).

| Id | C function | C | Debt | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| TD-001 | `gsm0503_tch_hr_decode2`, `gsm0503_tch_ahs_decode`, `gsm0503_tch_ahs_decode_dtx` | Takes `odd`, documented as an odd (1) or even (0) frame number. It means that no FACCH/H can start with the block's first burst (TS 45.002 clause 7 table 1), which is what osmo-bts-trx passes. There the stealing flags are ignored and the block decodes as speech | A caller following the documentation misses FACCH/H on odd frames, such as FN 17 of subchannel 0, and looks for one on even frames where none can start, such as FN 4. When a FACCH/H fails to decode, the second speech block it replaced still holds FACCH bits, and those pass the 3-bit speech CRC about one time in eight (the 6-bit AMR CRC one time in 64); nothing returned shows the block was stolen | `tch_hr_decode` and `tch_ahs_decode` take `facch_start`, and `flags_stolen` reports the speech block's own stealing flags | Unreported |
| TD-004 | `gsm0503_pdtch_decode` | For CS-4, reports 0 bit errors when the parity check passes and all 444 when it fails, and writes both counts without the null checks CS-1 to CS-3 make | CS-4 has no code to count errors against, but `n_errors` is documented as detected bit errors, so a caller's BER jumps between 0 and 100%. A caller passing null counts, which CS-1 to CS-3 accept, crashes on a CS-4 block | The same values, documented on `PdtchDecoded::bit_errors`; no pointers | Unreported |
| TD-005 | `gsm0503_tch_fr144_encode`, `gsm0503_tch_fr96_encode`, `gsm0503_tch_fr48_encode`, `gsm0503_tch_hr48_encode`, `gsm0503_tch_hr24_encode` | Document `bursts` as an output buffer for 22 bursts. They OR the block's coded bits into it, and skip each half burst whose stealing flag in it is set. Into cleared bursts, with a new block every fourth burst, the result is the one TS 45.003 3.3.4 and 3.1.4 specify, as each burst position belongs to one block | A caller must clear each burst before the first block that reaches it and keep the rest from block to block, which the documentation doesn't say. Stale ones from an earlier use of the buffer stay set and corrupt the block | `tch_csd_encode` writes the block's positions, still leaving stolen halves alone, so the bursts needn't be cleared; it never writes the stealing flags | Unreported |

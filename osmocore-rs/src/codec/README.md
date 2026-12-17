# Speech codecs

`codec` holds the counterpart of libosmocore's `src/codec` (libosmocodec).
[Library source guide](../README.md).

It has the frame sizes and bit orders that GSM 05.03 channel coding needs for FR, EFR
and HR; their silence and decoder homing frames and comfort noise (SID) frame handling;
error concealment for FR; and AMR's frames, bit orders, codec parameters, decoder homing
frames and RTP payloads. The group is complete: every libosmocodec API is implemented or
listed under [Left out](#left-out).

## FR, EFR and HR bit orders

- `GSM_FR_BYTES` and `GSM610_BITORDER` for full rate (GSM 06.10), from `gsm610.c`.
- `GSM_EFR_BYTES` and `GSM660_BITORDER` for enhanced full rate (GSM 06.60), from
  `gsm660.c`.
- `GSM_HR_BYTES`, `GSM620_UNVOICED_BITORDER` and `GSM620_VOICED_BITORDER` for half
  rate (GSM 06.20), from `gsm620.c`.

Each bit order maps channel-coding order to codec order. In `GSM610_BITORDER`, entry
`i` is the serial position of the `i`th bit channel coding takes. In
`GSM660_BITORDER`, entry `i` is a position among the 260 bits after GSM 05.03's CRC
and repetition, not in the 244-bit serial frame. The HR orders map the same way over
the 112 bits of a frame: unvoiced for mode 0 and voiced for modes 1 to 3. Both put
the two mode bits at entries 93 and 94, so the decoder can read the mode before picking
an order. The values are spec tables, so they carry over from C, and all four are
compared with C.

`FrField` names each field of an FR frame in RTP format, the signature, LARc, and per
subframe Nc, bc, Mc, Xmaxc and the 13 RPE pulses, with its offset and width, and reads
and writes it. It takes the place of C's `enum gsm610_rtp_bit_offsets` in
`gsm610_bits.h`, which names every bit; two of C's names are misspelt, `GSM610_RTP_XMAX15`
and `GSM610_RTP_XCM12_2`.

## Silence and homing frames

- `GSM611_SILENCE_FRAME`: the FR silence frame of 3GPP TS 46.011 table 1, which the RX DTX
  handler feeds the decoder once muting is complete.
- `GSM660_HOMING_FRAME` and `GSM620_HOMING_FRAME`: the EFR and HR decoder homing frames,
  from the GSM 06.60 and 06.20 reference code (3GPP TS 46.053 `d_homing.c` and TS 46.006
  `homing.c`).
- `GSM620_SILENCE_FRAME`: an HR frame of silence. No specification defines one; libosmocore
  documents it as what the GSM 06.06 reference encoder gives for all-zero input. Its
  parameters match that description.

The tests check each frame's parameters against its source, and the frames against C.

## Comfort noise (SID) frames

During discontinuous transmission the encoder sends SID frames, which carry comfort
noise parameters and a SID code word: 95 bits of 0 for FR, 95 bits of 1 for EFR and 79
bits of 1 for HR, in the SID field (GSM 06.12, 06.62 and 06.22). `SidClass` is the
receiver's ternary SID flag: speech, invalid SID or valid SID.

- `fr_check_sid`, `efr_check_sid` and `hr_check_sid` accept only a perfect SID frame,
  with the RTP signature for FR and EFR (ETSI TS 101 318 5.1.2, 5.3.2 and 5.2.2).
- `fr_sid_classify` and `efr_sid_classify` count the bits that differ from the code
  word, n, as GSM 06.31 and 06.81 6.1.1 do: valid for n < 2, invalid for n < 16, speech
  otherwise. They don't look at the signature.
- `hr_sid_classify` is for the element that channel-decodes TCH/HS. GSM 06.41 sets no
  counting rule, so it follows ETSI's recommended `swSidDetection` in the GSM 06.06
  reference code: zeros among the class 1 bits of the SID field decide valid, all zeros
  invalid, with a higher limit and a bad frame indication (`bfi_from_bci`) when the BCI
  flag is set. A frame reordered as unvoiced is never valid.
- `fr_sid_reset`, `efr_sid_reset` and `hr_sid_reset` restore a SID frame before it is
  passed on. FR clears everything but the LARc and block amplitudes, as GSM 06.12 5.2
  makes a fresh SID frame. EFR and HR set the SID field to 1; like C, EFR leaves the 91
  bits that GSM 06.62 5.3 sets to 0 alone.
- `fr_sid_preen` and `efr_sid_preen` keep a speech frame, restore a valid SID frame and
  reject an invalid one.

The SID fields are computed from the specifications: FR's from GSM 05.03's class I bits
of `GSM610_BITORDER`, EFR's from GSM 06.62 table 1, and HR's classification masks from
the two HR bit orders. All match C's tables, and the HR classifier matches ETSI's.

The frame functions take arrays of the frame's length. `compat::codec` keeps C's checks
that take a payload of any length.

Differences from C:

| Input or result | C | Rust |
| --- | --- | --- |
| FR or EFR SID check of an empty payload | `osmo_fr_check_sid` and `osmo_efr_check_sid` read the signature in the payload's first byte before they look at its length ([LB-053](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | The frame functions take whole frames; `compat` returns `false` without reading |
| EFR SID check of a 29- or 30-byte payload | Passes, as the SID field ends in byte 28 ([TD-008](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | `efr_check_sid` takes 31 bytes; `compat` keeps C's result |

## Error concealment

`FrEcu`, from `ecu.c` and `ecu_fr.c`, substitutes lost full rate frames as 3GPP TS 46.011
(GSM 06.11) asks. `frame_in` takes each good frame, `frame_out` gives a substitute for
each missing or bad one, and `is_dtx_pause` tells whether the last good frame was SID.

- **Lost speech:** the last good frame, then that frame with its block amplitudes lowered
  by 4 each time and random grid positions, then `GSM611_SILENCE_FRAME`: the example
  solution of TS 46.011 clause 6. The loudest frame is silent after 16 muted frames, the
  320 ms limit of 5.2.
- **DTX pause:** the last valid SID frame, with the block amplitude of its last subframe,
  unchanged for 47 frames. A SID frame is due every 24 frames, so the 48th is where the
  second lost one belongs, and muting starts there (5.4).
- **Invalid SID frame:** comfort noise starts or continues from the last valid SID frame
  (3GPP TS 46.031 6.1.2), or if there was none from the last good speech frame, which the
  clause's note allows. With neither, silence continues. The invalid frame itself isn't
  repaired: the caller still has to replace it, as C's comments also say.

The grid positions come from C's generator, PRBS-15, so the frames equal C's.

Differences from C:

| Input or result | C | Rust |
| --- | --- | --- |
| Frames lost after an invalid SID frame, unless unmuted comfort noise was under way | `fr_ecu_input` only resets the lost SID count, so muting goes on to silence, silence stays, and after speech the old speech frame is repeated and muted ([LB-054](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Comfort noise, also in `compat` |
| Input with `bfi` set, or of another length | `osmo_ecu_frame_in` ignores it and returns 0 | `FrEcu::frame_in` takes whole good frames; `compat` is as C |
| Frame without the `0xd` signature | Ignored, returning 0 | Ignored, returning `false`; `compat` is as C |
| When the second SID frame counts as lost | Counted in substituted frames, as the API has no time alignment flag ([TD-009](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | The same |
| First grid positions of each ECU | Mostly 0 ([TD-010](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | The same |
| Output buffer shorter than 33 bytes | Not checked | Returns the frame; `compat` returns -22 |

## AMR

From `gsm690.c` (GSM 06.90). `AmrMode` is one of the eight speech modes and
`AmrFrameType` a frame type of 3GPP TS 26.101 table 1a: speech, AMR comfort noise (SID),
the three EFR comfort noise types or no data. `AmrFrame` holds a speech frame's core
frame bits d(0) onwards, packed most significant bit first, and `AmrSidFrame` a comfort
noise frame: 35 parameter bits, the SID type indicator and the mode indication, least
significant bit first. `coding::gsm0503` re-exports `AmrMode`, `AmrFrame` and
`AmrSidFrame` for TCH/AFS and TCH/AHS.

- **Bit order:** the speech encoder produces s-bits; the core frame carries them as d-bits,
  most important first. `AmrMode::s_to_d` and `d_to_s` reorder a whole frame, one bit
  per byte, with the mode's table of TS 26.101 annex B (`AmrMode::bit_order`, also
  `GSM690_4_75_BITORDER` to `GSM690_12_2_BITORDER`).
- **Codec parameters:** the TS 26.073 reference code groups the s-bits into 16-bit
  parameters. `AmrParamSet` (a speech mode or SID) gives each parameter's width, and
  `to_s_bits` and `from_s_bits` convert a whole frame.
- **Decoder homing frames:** `AmrMode::decoder_homing_frame`, also `AMR_DHF_4_75` to
  `AMR_DHF_12_2`, gives the parameters of TS 26.073 tables 9a to 9h.
- **RTP:** `amr_rtp_decode` decodes, and `AmrRtpFrame::encode` encodes, an
  octet-aligned RFC 4867 payload with one frame: the codec mode request (`AmrCmr`), the
  Q bit and the frame. Interleaving, frame CRCs and the bandwidth-efficient mode aren't
  supported, as in C.

The bit orders and homing frames were generated from the specification documents, the
parameter widths from TS 26.073's reference code. All match C's tables.

Differences from C:

| Input or result | C | Rust |
| --- | --- | --- |
| SID mode indication from an RTP payload | `osmo_amr_rtp_dec` reads its three bits most significant first, so modes 1 and 4, and 3 and 6, come out as each other ([LB-050](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Least significant bit first, as TS 26.101 4.2.3 asks: `AmrSidFrame::mode_indication`, and `cmi` in `compat` |
| RTP payload one or two bytes shorter than its frame | `osmo_amr_rtp_dec` leaves the header out of its length check, accepts it and returns a length past the payload; a 5- or 6-byte SID payload reads its mode indication and STI from past the end ([LB-051](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | `TooShort`; `compat` returns -95 |
| Partial frame: `n_bits` between 0 and the mode's length | `osmo_amr_s_to_d` reads, and `osmo_amr_d_to_s` writes, positions past `n_bits`, which the documentation gives as both buffers' size ([LB-052](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-bugs.md)) | Whole frames only; `compat` returns -22 |
| STI and Q bit names | `sti` is 0 or 16, and the Q bit is called `bfi` though 1 means a good frame; `osmo_amr_rtp_enc` shifts any `bfi` into the frame type field ([TD-006](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | `AmrSidFrame::is_update` and `AmrRtpFrame::good`; `compat` keeps C's values |
| Frame types 9 to 14 in an RTP payload | Encoded and decoded with no frame data ([TD-007](https://github.com/Silent-Wolf-Labs/osmocore-rs/blob/main/docs/libosmocore-technical-debt.md)) | `amr_rtp_decode` returns `FrameType`, as RFC 4867 4.3.2 asks; `AmrRtpPayload` can't express them. `compat` keeps C's results |
| Reserved CMR values 8 to 14 | Passed through | Passed through; `AmrCmr::mode` gives `None` |
| Padding bits after the frame | Not looked at | Cleared |
| Wrong buffer length | Not checked | `AmrLengthError`; `compat` returns -22 |

Like C, `to_s_bits` uses the low bits of a parameter wider than its field.
`AmrFrameType::core_bits` gives no length for the three EFR comfort noise types, which
belong to their own codecs; C's `gsm690_bitlength` gives 0, which `compat` keeps.

## Converted C APIs

- **Bit orders and sizes:** `gsm610_bitorder`, `gsm660_bitorder`,
  `gsm620_unvoiced_bitorder`, `gsm620_voiced_bitorder`, `GSM_FR_BYTES`, `GSM_EFR_BYTES`,
  `GSM_HR_BYTES`.
- **FR field layout:** `enum gsm610_rtp_bit_offsets` as `FrField`.
- **Silence and homing frames:** `osmo_gsm611_silence_frame`, `osmo_gsm620_silence_frame`,
  `osmo_gsm620_homing_frame`, `osmo_gsm660_homing_frame`.
- **SID frames:** `enum osmo_gsm631_sid_class` as `SidClass`, `osmo_fr_check_sid`,
  `osmo_efr_check_sid`, `osmo_hr_check_sid`, `osmo_fr_sid_classify`,
  `osmo_efr_sid_classify`, `osmo_hr_sid_classify`, `osmo_fr_is_any_sid` and
  `osmo_efr_is_any_sid` as `SidClass::is_sid`, `osmo_fr_sid_preen`, `osmo_efr_sid_preen`,
  `osmo_fr_sid_reset`, `osmo_efr_sid_reset`, `osmo_hr_sid_reset`.
- **Error concealment:** `osmo_ecu_init` as `FrEcu::new`, `osmo_ecu_frame_in`,
  `osmo_ecu_frame_out`, `osmo_ecu_is_dtx_pause`, and `osmo_ecu_destroy` as dropping the
  `FrEcu`. `enum osmo_ecu_codec` is in `compat::codec` only.
- **AMR:** `enum osmo_amr_type` as `AmrFrameType`, `enum osmo_amr_quality` as
  `AmrRtpFrame::good`, `osmo_amr_type_names` and `osmo_amr_type_name` as
  `AmrFrameType::name`, `osmo_amr_is_speech`, the eight `gsm690_*_bitorder` tables,
  `gsm690_bitlength`, `osmo_amr_sbits_per_mode`, `osmo_amr_params_per_mode`,
  `osmo_amr_s_to_d`, `osmo_amr_d_to_s`, `osmo_amr_param_to_sbits`,
  `osmo_amr_sbits_to_param`, the eight `osmo_amr_dhf_*` homing frames,
  `osmo_amr_rtp_enc` and `osmo_amr_rtp_dec`.

`compat::codec` has each function and table under its C name, except the bit offsets.

## Left out

- `osmo_ecu_register` and `struct osmo_ecu_ops`: a table that lets another library add
  an ECU when it loads. C only has the FR one, and Rust callers choose an ECU by its type.
- `osmo_ecu_fr_reset`, `osmo_ecu_fr_conceal` and `struct osmo_ecu_fr_state`
  (`ecu_fr_old.c`): deprecated in C in favor of the ECU API.

## Validation

`tests/codec/` compares the functions, frames and tables with
`amr_vectors.ndjson`, `sid_vectors.ndjson` and `ecu_vectors.ndjson` in
`tests/compatibility/vectors/codec/`, recorded by `gsmtap-rs/reference/codec/`. The
recordings include libosmocore's own `codec_test.c` AMR and SID cases, the inputs of its
FR, EFR and HR SID classifier tests and the ECU sequences of its `codec_ecu_fr_test.c`.
Where C is wrong, the tests take the expected value from the specification.

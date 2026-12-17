# Speech codecs

`codec` holds the counterpart of libosmocore's `src/codec` (libosmocodec).
[Library source guide](../README.md).

It has the frame sizes and bit orders that GSM 05.03 channel coding needs for FR, EFR
and HR; their silence and decoder homing frames and comfort noise (SID) frame handling;
and AMR's frames, bit orders, codec parameters, decoder homing frames and RTP payloads.
The error concealment units aren't implemented yet (see
[Not yet implemented](#not-yet-implemented)).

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
- **AMR:** `enum osmo_amr_type` as `AmrFrameType`, `enum osmo_amr_quality` as
  `AmrRtpFrame::good`, `osmo_amr_type_names` and `osmo_amr_type_name` as
  `AmrFrameType::name`, `osmo_amr_is_speech`, the eight `gsm690_*_bitorder` tables,
  `gsm690_bitlength`, `osmo_amr_sbits_per_mode`, `osmo_amr_params_per_mode`,
  `osmo_amr_s_to_d`, `osmo_amr_d_to_s`, `osmo_amr_param_to_sbits`,
  `osmo_amr_sbits_to_param`, the eight `osmo_amr_dhf_*` homing frames,
  `osmo_amr_rtp_enc` and `osmo_amr_rtp_dec`.

`compat::codec` has each function and table under its C name, except the bit offsets.

## Not yet implemented

The error concealment units are still to come: the ECU API of `ecu.h` and its FR
implementation.

## Validation

`tests/codec/` compares the functions, frames and tables with
`tests/compatibility/vectors/codec/amr_vectors.ndjson` and `sid_vectors.ndjson`, recorded
by `gsmtap-rs/reference/codec/`. The recordings include libosmocore's own `codec_test.c`
AMR and SID cases and the inputs of its FR, EFR and HR SID classifier tests. Where C is
wrong, the tests take the expected value from the specification.

# Speech codecs

`codec` holds the counterpart of libosmocore's `src/codec` (libosmocodec).
[Library source guide](../README.md).

It has the frame sizes and bit orders that GSM 05.03 channel coding needs for FR, EFR
and HR, and AMR's frames, bit orders, codec parameters, decoder homing frames and RTP
payloads. The FR, EFR and HR comfort noise helpers and the error concealment units aren't
implemented yet (see [Not yet implemented](#not-yet-implemented)).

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
- **AMR:** `enum osmo_amr_type` as `AmrFrameType`, `enum osmo_amr_quality` as
  `AmrRtpFrame::good`, `osmo_amr_type_names` and `osmo_amr_type_name` as
  `AmrFrameType::name`, `osmo_amr_is_speech`, the eight `gsm690_*_bitorder` tables,
  `gsm690_bitlength`, `osmo_amr_sbits_per_mode`, `osmo_amr_params_per_mode`,
  `osmo_amr_s_to_d`, `osmo_amr_d_to_s`, `osmo_amr_param_to_sbits`,
  `osmo_amr_sbits_to_param`, the eight `osmo_amr_dhf_*` homing frames,
  `osmo_amr_rtp_enc` and `osmo_amr_rtp_dec`. `compat::codec` has each function and
  table under its C name.

## Not yet implemented

These libosmocodec APIs are still to come:

- **FR, EFR and HR comfort noise:** `osmo_fr_check_sid`, `osmo_efr_check_sid`,
  `osmo_hr_check_sid`, `osmo_fr_sid_classify`, `osmo_efr_sid_classify`,
  `osmo_hr_sid_classify`, `osmo_fr_is_any_sid`, `osmo_efr_is_any_sid`,
  `osmo_fr_sid_preen`, `osmo_efr_sid_preen`, `osmo_fr_sid_reset`, `osmo_efr_sid_reset`,
  `osmo_hr_sid_reset`, `enum osmo_gsm631_sid_class`, the silence and homing frames
  `osmo_gsm611_silence_frame`, `osmo_gsm620_silence_frame`, `osmo_gsm620_homing_frame`
  and `osmo_gsm660_homing_frame`, and `gsm610_bits.h`'s `enum gsm610_rtp_bit_offsets`.
- **Error concealment:** the ECU API of `ecu.h` and its FR implementation.

## Validation

`tests/codec/` compares the functions and tables with
`tests/compatibility/vectors/codec/amr_vectors.ndjson`, recorded by
`gsmtap-rs/reference/codec/`. It also replays libosmocore's own `codec_test.c` AMR
cases. Where C is wrong, the tests take the expected value from the specification.

# Speech codecs

`codec` holds the counterpart of libosmocore's `src/codec` (libosmocodec).
[Library source guide](../README.md).

So far it has only what GSM 05.03 channel coding needs:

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
compared with C. The other libosmocodec tables, the AMR bit orders, ECUs, silence and
homing frames and SID helpers, aren't implemented.

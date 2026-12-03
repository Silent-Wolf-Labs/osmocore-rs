# libosmocore technical debt

This register lists weaknesses in libosmocore that porting has found and that aren't
bugs: C gives the results the specification asks for, but its documentation misleads,
or it leaves a known weakness for every caller to handle. The
[bug register](libosmocore-bugs.md) holds the bugs, where results break the
specification or C's documented contract.

Rust gives the same results as C for these and documents the difference in its API
where it adds something, such as a clearer parameter or extra information for the
caller. Fixtures and tests are unaffected.

Each row gives:

- **C:** what the C function does and what its documentation says, at the reference
  revision in the [test guide](../osmocore-rs/tests/README.md).
- **Debt:** what makes it hard to use correctly.
- **osmocore-rs:** what the Rust API does about it.
- **Upstream:** unreported, reported, in review or fixed, as in the bug register.

A new entry gets the next `TD-` id, a row here, and a mention in its subsystem guide.
Ids aren't reused.

## Channel coding

Details: [channel coding guide](../osmocore-rs/src/coding/README.md).

| Id | C function | C | Debt | osmocore-rs | Upstream |
| --- | --- | --- | --- | --- | --- |
| TD-001 | `gsm0503_tch_hr_decode2` | Takes `odd`, documented as an odd (1) or even (0) frame number. It means that no FACCH/H can start with the block's first burst (TS 45.002 clause 7 table 1), which is what osmo-bts-trx passes. There the stealing flags are ignored and the block decodes as speech | A caller following the documentation misses FACCH/H on odd frames, such as FN 17 of subchannel 0, and looks for one on even frames where none can start, such as FN 4. When a FACCH/H fails to decode, the second speech block it replaced still holds FACCH bits, and those pass the 3-bit speech CRC about one time in eight; nothing returned shows the block was stolen | `tch_hr_decode` takes `facch_start`, and `TchHrDecoded::flags_stolen` reports the speech block's own stealing flags | Unreported |

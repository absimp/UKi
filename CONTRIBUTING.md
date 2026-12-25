# Contributing

## Reporting a wrong picture

Open an issue with:
- the character JSON (or the Kisekae code),
- UKi's picture and KKL 108.1's picture of the same character, side by side,
- which library and engine you use (C#, Python or JS; Godot, Ren'Py, web...).

## Changing code

1. Build: `cd uki && cargo build --release`.
2. Run the picture test after any engine or rule change. It draws over 1,500 stored characters and compares each
   with its stored hash, so it lists exactly which pictures a change touched:
   `UKI_PACK=path/to/kkl.ukpack cargo test --release -p uki-engine --test regression`.
   A refactor must change no pictures. A fix that changes pictures on purpose: check them against KKL, then
   accept them with `UKI_BLESS=1`.
3. Rules are data, not code. What Kisekae does for a combination of settings (a skirt over a pose, a hat over
   bangs) goes into the rule files in `data/` as tables or formulas (`docs/PACK_DATA.md`). The engine stays free
   of Kisekae part names.
4. Never commit Kisekae art, a pack, or Kisekae's decompiled code.

## Licence of contributions

Unless you say otherwise, anything you contribute is under the BSD Zero Clause License (0BSD), like the rest of the
code.

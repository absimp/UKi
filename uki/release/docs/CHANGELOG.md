# Changelog

## 0.1.0 beta 2 (2026-11-28): readable names and speed

### Breaking
- **Readable names.** Tabs, sliders, settings and accessory families now have readable English names in every
  library (`Jacket`, `Ribbon`, `RightArmFrame`; Left/Right is the character's own side), taken from
  KisekaeImporter. Character JSON written for beta 1 needs its names updated. `REFERENCE.md` lists every name, and
  `all_options.json` holds the same data for programs.
- Packs from beta 1 don't load: make the pack again with the Pack Maker.

### New
- **Layers are now the recommended output.** They're fast enough to use by default (below), and the web editor
  starts with layers on.
- **Raw pixels for layers:** the option `pixels: "rgba"` (C# `Pixels = "rgba"`) returns each layer as straight RGBA
  instead of a PNG. That's much faster per frame.
- **Packs are gzipped:** 86 MB down to about 5 MB, read as they are by every library.
- **Twine on phones:** the Twine demo asks for `kkl.ukpack` once and keeps it in the browser.
- **Accessory gallery:** `gallery.py kkl.ukpack Ribbon` (also `Hairpiece`, `Belt`, `Mark`).
- **Docs:** what each accessory attach point means (`GUIDE.md` section 6), every per-tab setting
  (`REFERENCE.md`), and a walkthrough of the demos (`DEMOS.md`).

### Faster
- A layered render went from about 230 ms to 9-25 ms. The first one after a clothing change went from about 850 ms
  to 10-30 ms.
- Building a character is about a third faster, which speeds up every render on every platform.
- See-through renders are twice as fast.
- The web editor with layers on is about twice as fast.

### Fixed
- Pictures were very slightly different on machines with different numbers of CPU cores. Now every machine,
  including the browser build, draws exactly the same pixels.
- SVG export: a clip nested inside another one was drawn as a visible shape (a blue rectangle under some bras).
- Many accuracy fixes against Kisekae (skirts, belts, ribbons, real character codes, KKL's built-in presets).

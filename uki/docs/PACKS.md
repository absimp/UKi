# Packs (plain-language overview)

Agreed with the user on 2026-10-31. **This is the design, not the current state.** Today there is exactly one pack: the `.ukpack` file the converter builds from a KKL install, and the engine loads one pack at a time. Stacking, the loose-folder form, the merge tool and splitting by category belong to milestone 4 and are not built. What a pack holds now: `ITEM_FORMAT.md`.

## Plugin and packs

- **The UKi plugin** is the engine: code that reads packs and draws characters. It contains no art. There is one version per platform (C#, Python, JS/WASM...), and they all read the same packs.
- **A pack** is content: shapes, colours, and the rules for what each option shows, hides or changes.
- What the plugin draws (a PNG, a head-only portrait, SVG, or draw data for the GPU) is a third choice, made by the game when it asks for a character.

Comparison: Creation-engine games (Skyrim, Fallout). The plugin is the game engine, the KK pack is the base game file (.esm), and custom packs are mods (.esp).

## Packs stack

- There is no separate "mod" format. Everything is a pack.
- The plugin loads several packs in load order. A later pack can add items or change items from the packs below it.
- The KK pack is just the usual base. A game with fully custom art uses only its own packs.
- Why stacking instead of one big merged pack:
  - Creators can share their items without sharing the KK art.
  - New items need no rebuild.
  - Packs from different creators can be combined.
  - Removing one is deleting a file.
  - A new KKL version only means rebuilding the KK pack.
- A merge tool can still combine packs into one file for a game that wants that.

## Two forms: loose folder and packed file

The same content can exist in two forms (like Bethesda's loose files vs .bsa archives). One tool converts in both directions, and the plugin reads both.

| | Loose folder | Packed file |
|---|---|---|
| Contents | Readable item data + SVG art | One file holding everything |
| Good for | Making, editing, testing, git | Shipping in a game, web games |
| Editing | Open and change any file | Not edited by hand (convert to loose, edit, pack again) |
| Size | Larger | Compressed (the KK pack: 83 MB, 4.4 MB gzipped) |
| Loading | Slower | Fast |

Why packed files load faster (mostly not because of compression; compression mainly saves space and download time):
- One file instead of thousands: opening many small files is slow, and on the web every file is a separate download request.
- Shapes are stored ready to draw, while loose SVG has to be read and converted at load time.

Packed files can also be split by category, so a web game downloads hair art only when the player opens the hair menu.

Rule of thumb: loose while making things, packed when it goes into a game.

## Art and distribution

- The format is ours but open: documented and MIT-licensed. It is not proprietary.
- UKi ships with no Kisekae art. The converter builds the KK pack on the developer's machine from their own KKL folder. (Planned, not built: a setup step that downloads KKL from the SPNATI repo.)
- A game that ships the KK pack is distributing the art itself; that is the game maker's decision. A pre-built KK pack from UKi would need Pochi's permission. Pochi's terms, in short: pictures made with Kisekae may be used anywhere, games and commercial use included; the app and its files (swf, air, exe) may not be redistributed without permission (root `README.md`, "Not for distribution").
- Size, measured: the full KK pack is 83 MB, 4.4 MB gzipped, plus 1.4 MB for the web engine.

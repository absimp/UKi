# UKi pack format

What a `.ukpack` holds today, and what is planned so that people can make their own items. The exact fields are the
`Pack` struct in `uki/crates/uki-format/src/pack.rs`; where each rule file comes from is in `docs/PACK_DATA.md`.

The first draft of this file (2026-10-09: bones, slots, named layers, one JSON file per item) was never built and
has been removed; it is in git history.

## 1. What is in a pack now

A pack is one file: the text `UKIPACK0` followed by the `Pack` struct in postcard encoding. The format still changes
often and there is no version handling: an old pack does not load, rebuild it.

- **Art** (`shapes`, `sprites`). Vector shapes and bitmaps read from the user's Kisekae install. A sprite is a small
  timeline: each frame lists which shapes or sprites it shows and where.
- **Part tree** (`base`). The default character as a tree of named parts, the same tree Kisekae builds. A part has a
  place (position, rotation, scale), a tint, shown or hidden, an optional mask, a blend mode, and either children,
  one shape, or a sprite at a frame. A part is named by its path, for example `chara/head/Hat`.
- **Tabs** (`tabs`). One per Kisekae tab (Hair, Eye, Skirt...). Each option of a tab is a short list of edits to the
  tree: set a part's properties, replace a part, set or reorder a part's children. A tab also holds:
  - up to 3 colour slots, and for each option which parts follow which slot (plain, or through a shade table);
  - parts shown only when two of its colours differ (two-tone hair);
  - the option's own default colours;
  - a worn switch, for tabs that can be taken off;
  - variants: edits that replace an option's own while another tab has a given option (a shoe on a boot shaft).
- **Shade tables** (`shades`). Colour -> shade colour, copied from Kisekae, for shadows and highlights.
- **Sliders** (`sliders`, `inputs`, `computed`). Body shape, pose and expression. A slider holds recorded keys (tree
  edits at chosen values) and the engine blends between them. An input is a number only rules read (forearm angle); a
  computed slider takes its value from rules (stage `sliders`: the arm frame from upper arm and forearm).
- **Accessories** (`accessories`, `default_copies`). Items a character can wear several copies of: ribbons,
  hairpieces, belts, marks. Each family has options, attach points and its own sliders.
- **Rules.** Everything Kisekae decides in code when two or more settings meet. Each kind is a table the engine
  applies after the tabs and sliders. The general kind is `option_sets`: while a condition holds, one property of one
  part (x, y, scale, frame, mask, mirror) = base + scale x table[a tab's option or setting], or a formula. The special kinds are
  listed in `docs/PACK_DATA.md` (draw order, hides, swaps, skirts against legs, arms, chest, masks...). New rules
  should use the general kind; the special ones are to be folded into it.
- **Code tables** (`code_tables`). What reading and writing Kisekae character codes needs.

A **character** is plain JSON: an option per tab, worn switches, colours, slider values, per-tab settings, accessory
copies, and frames of self-moving parts. It is described in `uki/release/docs/README.md`.

### Where this falls short for modders
- Parts, tabs and sliders carry Kisekae's Japanese names (`Tsyatu`, `Zubon`, `chara/mune`). The plan is one rename
  map applied by the converter.
- Rules name parts by path, so a rule written for one item does not apply to a new item by itself.
- There are over 30 rule kinds, many shaped after one Kisekae class.
- A pack can only be made by the converter. There is no way to add an item to one.

## 2. Planned: custom items (milestone 4, not started)

Agreed with the user on 2026-10-10 and 2026-10-31. None of this exists yet.

- **IDs.** Every item and part gets a stable, readable ID, used by save files, mods and the editor.
- **Tags.** Items carry tags such as `shorts`, `jacket`, `long-sleeves`. Rules point at tags, not at single items, so
  a custom item works with converted ones without new rules.
- **Attachment points.** An item can offer named spots (`shorts.leg_hem_left`) that other items attach to. The
  attached item follows the spot, and is not drawn when nothing offers it.
- **Three rule kinds on top of tags:**
  1. *needs*: only appears if something with tag X is worn (or attachment point Y exists).
  2. *borrows*: takes a colour or another value from whatever has tag X.
  3. *changes-when*: if something with tag X is worn, hide a part or use another variant.
- **Dependants** (the reverse lookup) are worked out at load time, for the editor and the engine.
- **Sprite-shaped items.** An item is sprites with frames and named parts plus small overrides, not a recorded list
  of edits, so an asset editor can show and change it.
- **Asset editor.** Needed before modding is practical.
- **Packs that stack** and a loose-folder form: see `PACKS.md`.

Rules can already carry a small formula (a condition and a value, arithmetic only) instead of a table: see
"Formulas" in `docs/PACK_DATA.md`. That is the form the special rule kinds are to be folded into, and the form
custom items will use once formulas can also read tags.

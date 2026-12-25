# UKi pack format

What a `.ukpack` holds today, and what is planned so that people can make their own items. The exact fields are the
`Pack` struct in `uki/crates/uki-format/src/pack.rs`; where each rule file comes from is in `docs/PACK_DATA.md`.

The first draft of this file (2026-10-09: bones, slots, named layers, one JSON file per item) was never built and
has been removed; it is in git history.

## 1. What is in a pack now

A pack is one file: the text `UKIPACK1` followed by the `Pack` struct in postcard encoding. The format still changes
often and there is no version handling: an old pack does not load, rebuild it.

- **Art** (`shapes`, `sprites`). Vector shapes and bitmaps read from the user's Kisekae install. A sprite is a small
  timeline: each frame lists which shapes or sprites it shows and where.
- **Part tree** (`base`). The default character as a tree of named parts, the same tree Kisekae builds. A part has a
  place (position, rotation, scale), a tint, shown or hidden, an optional mask, a blend mode, and either children,
  one shape, or a sprite at a frame. A part is named by its path, for example `chara/head/Hat`.
- **Tabs** (`tabs`). One per Kisekae tab (Hair, Eye, Skirt...). Each option of a tab is a short list of edits to the
  tree: set a part's properties, replace a part, set or reorder a part's children. A tab also holds:
  - its colour slots (Kisekae's tabs have up to 3; an add-on item can have more), and for each option which parts follow which slot (plain, or through a shade table);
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
- All rules are one general kind now (formulas and tables in stages); the stage order and what piece names mean are
  pack data (`stages.json`, `conventions.json`), so the engine has no Kisekae names.

## 2. Custom items: built so far (milestone 4, started 2026-12-03)

Crate `uki-items`: `add_folder(&mut pack, dir)` adds a loose folder's items to a loaded pack; build the engine
afterwards. The folder holds `items.json` and SVG art:

```json
{ "id": "my-items", "items": [
  { "id": "cone-hat", "tab": "Hat", "label": "Cone hat", "part": "chara/head/Hat", "art": "cone.svg",
    "origin": [40, 80], "place": { "x": 0, "y": -60, "scale": 1 } }
] }
```

- Each item is a new option of an existing tab (`tab`). Choosing it replaces the part `part` with the item's art.
  The part keeps the place the pack's rules give it (a hat follows the head as Kisekae's hats do); the SVG point
  `origin` lands on the part's origin, moved by `place` (pack units: 1 = one pixel at scale 1).
- Every drawn SVG element is one piece. Its name gives its colour role (since 2026-12-18, English):

  | Name | Role |
  |---|---|
  | `fill1`, `fill2`, `fill3`, `fill4`... | takes the item's colour 1, 2, 3, 4... (as many as you like) |
  | `shade1`, `shade2`, `shade3`... | that colour through a shade table: the item's `"shade"` (index into the pack's shades), else the one the tab's own options use most |
  | `line` | an outline (the line colour) |
  | a name from the item's `color_names` | takes that colour: `laces-front` the one named Laces, `laces-shade` its shade |
  | anything else | keeps its own colour |

  A suffix after `-`, `_`, `.` or a space keeps names unique (`fill1-sleeve`, `line-2`); case does not matter. The
  name is the element's Inkscape label (Layers and Objects panel) if that is a role name, else its id; an element
  without a role takes its nearest group's (Inkscape gives every path an id), else an unnamed one takes the
  nearest named group's name. Inside, the pack keeps its own role names (`conventions.json`: KKL's `color<slot>_<n>`,
  `kage<slot>_<n>`, `sen`, slots from 0; slots past the third are marked, `color3u_<n>`); the importer turns English names into them (`uki_items::english_role`), the
  asset editor's downloads turn them back, and old files with the pack's names still load. The art colour of a slot's
  first piece is the item's default for that slot.
- `"color_names": ["Cloth", "Trim", "Lining", "Laces"]` names the item's colours, in order. The editors show the names,
  `info.items` lists them, and pieces can be named after them (table above). Kisekae codes hold the first three colours
  only; saved characters keep them all.
- Linear and radial gradients draw as gradients at the art colours; a slot with a custom colour paints its pieces
  flat (the first stop's colour is the slot's default). Cubic curves become two quadratics each (the art format has
  quadratics). Text and `<image>` elements inside an SVG are skipped.
- `"art"` may be a PNG instead: one piece at the bitmap's own size (top left at 0, 0; no colour slot). In a bundle
  it is a data URL (`data:image/png;base64,...`); the wrappers' folder readers do that.
- Check: `cargo test --release -p uki-items` (test item in `crates/uki-items/tests/fixture`); pictures:
  `cargo run --release -p uki-items --example itemcheck -- <pack> <folder> <out prefix>`.

Effects (`items.json` `"effects"`, add-on packs): `{"id": "puff", "label": "Puff", "frames": ["effects/puff_1.svg",
"effects/puff_2.svg", ""], "frame": 2, "place": "Mouth", "color_names": ["Smoke"]}`. One SVG or PNG file per frame, in
order (a file may come more than once, `""` = nothing shown); the middle of the file (of its `viewBox`) sits on the place.
`frame` = shown when a character picks none (left out: the last); `place` = one of `info.effect_places`. Pieces take the
effect's colours by the names in the table above; without a colour of the character's they keep the art's.

Add-on packs (`PACKS.md`, "Stacking design") use the same item entries under `add`, plus `change` and `override`.

## 3. Tags and other items

An item can say what it is and react to what else is worn. All of it is optional and goes into the item's entry in
`items.json` (`add` and `override` alike; an `override` of the game's own item can set tags too). The asset editor has fields
for it under "Tags and other items".

```json
{ "id": "tail-coat", "based_on": "kk:Jacket/2",
  "tags": ["jacket", "long-sleeves", "covers-chest"],
  "needs": ["shirt"],
  "when": [ { "tag": "belt", "hide": ["chara/..."] },
            { "tag": "high-collar", "slots": { "chara/...": { "1": "low_lapel.svg" } } } ],
  "borrows": [ { "slot": 1, "from": "pants", "color": 0 } ],
  "points": { "lapel": { "part": "chara/...", "x": 4, "y": 60, "depth": "over" } } }
```

- **`tags`**: what it is, in free words. Left out: the tags of the item it is `based_on`. Given: exactly these.
- **`needs`**: tags that other worn items must have, every one of them; else the item is not drawn, and its own tags don't
  count either. The saved character keeps it: it is back as soon as the need is met.
- **`when`**: while another worn item has `tag`, the parts in `hide` are not drawn and `slots` replaces drawings (same form as
  the item's own `slots`; parts and frames not listed stay). Several can hold at once: the later one in the list wins. At most
  6 entries can have `slots`.
- **`borrows`**: colour `slot` (from 0) is colour `color` of the first other worn item tagged `from`, until the character sets
  its own. Nothing worn has the tag, or items borrow in a circle: the item's own default.
- **`points`**: named places accessories can sit on: a part, `x` and `y` in the part's own units (those of its art files), and
  `depth` `over` (default) or `under` what the part draws. A base pack can offer places on the body (`Stack::points`).
- **`attach`** (items of accessory families only): the place it sits on. It follows that part, and is not drawn while nothing
  worn offers the place. Two items offer it: the one drawn on top.

An item never answers its own `needs`, `when` or `borrows`. Part names are the slot paths of section 2; parts of an accessory
start with `~`.

Rules (`docs/PACK_DATA.md`, "Formulas") can read tags: `tag('jacket')` is 1 while anything worn has the tag,
`tag(Seihuku, 'long-sleeves')` asks one tab or accessory family (the pack's own name of it).

### Common tags
The game's items have these, so use the same words where they fit. The list is not closed: any word works.

| Tag | Items |
|---|---|
| `jacket`, `sweater`, `shirt`, `undershirt`, `skirt`, `pants`, `pantyhose`, `socks`, `shoes`, `gloves`, `hat`, `belt` | everything in that tab or family |
| `long-sleeves`, `elbow-sleeves`, `short-sleeves`, `sleeveless` | sleeves of jackets, sweaters, shirts, undershirts |
| `high-collar` | turtlenecks and standing collars |
| `covers-chest` | tops, unless they are open or pulled up |
| `covers-hips` | pants, skirts (not the loincloth-like flaps), tops long enough to cover the hips |
| `covers-feet` | closed shoes, socks and pantyhose with feet (not sandals or nets) |
| `covers-hair` | hats over the top of the hair (not crowns, hairbands or small hats) |

Sleeves, a top's length, its chest and a shirt's collar are items of their own in the game, and carry their own tags. A sailor
shirt draws its own collar, but the collar chosen for other shirts still counts, so `high-collar` can be wrong there.

The game's own rules don't use tags; an add-on item that replaces a jacket keeps following the rules of the item it is
`based_on`.

# Packs (plain-language overview)

Agreed with the user on 2026-10-31. Built 2026-12-03: add-on packs stacking on a base pack, loose and packed forms, the merge tool ("Stacking design" below says what is in). Not built: splitting a pack by category, a base pack that is itself loose (only add-ons have the loose form). What a pack holds now: `ITEM_FORMAT.md`.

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

- The format is ours but open: documented and under the 0BSD licence. It is not proprietary.
- UKi ships with no Kisekae art. The converter builds the KK pack on the developer's machine from their own KKL folder (the Pack Maker, which can also download KKL from the SPNATI repo).
- A game that ships the KK pack is distributing the art itself; that is the game maker's decision. A pre-built KK pack from UKi would need Pochi's permission. Pochi's terms, in short: pictures made with Kisekae may be used anywhere, games and commercial use included; the app and its files (swf, air, exe) may not be redistributed without permission (root `README.md`, "Not for distribution").
- Size, measured: the full KK pack is 83 MB, 4.4 MB gzipped, plus 1.4 MB for the web engine.

## Shapes of the base pack

An item often starts from one of the base pack's: the same drawing with a colour changed or a button added. Its file keeps
only what is new. A stretch of outline that is the base pack's own is written as a reference inside the SVG's path data
(`uki-items`, `refs.rs`):

- `d="{812.0 5f0c2a91de 0-14}L3 4Z"`: strokes 0 to 14 of path 0 of the base's shape 812, then a line of the item's own.
- `14~3` runs the outline backwards, `3@0.25:1` is a part of one stroke, `*a,b,c,d,e,f` places it.
- `5f0c2a91de` is a checksum of the path: a base pack that numbers its shapes otherwise is searched for it, and a file whose
  shape is missing is left out and named in the stacking report.

The asset editor does this by itself: opening a pack puts the outlines back, saving takes them out. The exact same numbers
come back, so an item draws the same. For a loose folder: `uki-pack refs <base.ukpack> <folder>` (in place), and
`uki-pack fill <base.ukpack> <folder> <out>` to get plain SVG files to edit.

## Stacking design (agreed with the user 2026-12-03; built the same day)

Code: `uki-items` (`stack.rs`: `AddOn`, `load_stack`, `read_folder`), the `uki-pack` tool (pack, unpack, needs,
merge, set-id), C ABI `uki_add_packs` / `uki_add_packs_folder` and the wrappers (`AddPacks`, `add_packs`,
`addPacks`). Stacking again for editors: `uki_restack` / JS `restack` (`uki-ffi` `restack`): `uki_items::Pristine`
keeps the tabs, base rig and stack data as they were before any add-on; `Report::tabs` says which tabs the last
stacking wrote to; those are put back, shapes and sprites cut back to the base's count (stacking only adds them),
the add-ons applied again, and the new engine reuses the base shapes' drawing preparation
(`Engine::with_shapes_kept`). Test `uki-items --test restack`: A then B = B on a fresh copy, and back to the base. Check: `cargo test --release -p uki-items`. The header and named items of a stacked pack are kept after
the pack's own bytes (`Pack::stack`), so older readers' packs load unchanged. Item colours an add-on `change`s act
as the colour a character gets when it sets none (the art keeps its own). Open: a packed add-on still holds its SVG
as text (converted at load, not ahead); full packs found in a packs folder are left out.

**Pack header.** Every pack, loose or packed, starts with a small `pack.json`:
`{ "id": "jane.summer-hats", "version": "1.2.0", "needs": ["kk"], "label": "...", "author": "..." }`.
`id` is unique and never changes (author prefix by convention). `needs` lists the pack ids it builds on, with an
optional lowest version (`"kk>=108"`). The tools fill `needs` from what the pack actually references (another pack's items, art, shade tables); a pack with only its own art needs nothing. A pack whose needs are missing is not loaded; the reason is reported (the
other packs still load).

**Stable IDs.** Everything a save or another pack can point at gets a name: `<pack id>:<item id>`
(`kk:Hat/12`, `jane.summer-hats:cone-hat`). The KK pack names its options `<Tab>/<number>` once, so today's numbers
keep working. Characters store names for items from add-on packs and may keep plain numbers for the base pack, so
old saves and Kisekae codes still load. An item whose pack is missing falls back to the tab's default and is
reported, not an error.

**What an add-on pack can do**, one list per kind in `items.json`:
- `add`: new items (from a template, see milestone 4 step 3), new colour shade tables, new art. Never touches
  anything else. This is the normal case.
- `change`: edit named fields of another pack's item (label, default colours, tags, one state's art). Only the
  listed fields change.
- `override`: replace another pack's item as a whole.
Rules belong to items (needs / borrows / changes-when, step 4); a pack cannot edit the base pack's stage rules.

**Load order.** Packs load after everything in their `needs`. Among the rest: the optional `load-order.txt` in the
packs folder (one id per line), else alphabetical by id, so the result is the same on every machine. When two
packs `change` or `override` the same item, the later one wins and both are reported as a conflict (the editor
shows these).

**Where packs come from.** The engine takes a packs folder (every `.ukpack` file and every folder with a
`pack.json` in it) and/or an explicit list. Loose folder = packed file: `uki-pack pack <folder>` and
`uki-pack unpack <file>` round-trip exactly; the art inside a packed add-on is already converted.

**Merge.** `uki-pack merge` writes one file from a stack for games that want one pack; the result has every id
unchanged.

Decided 2026-12-03: an item from a missing pack falls back to the tab's default; without `load-order.txt` packs
load alphabetically by id.

## Asset editor outline (user, 2026-12-03; more tweaks as it takes shape)

Built 2026-12-03 (second version, after the user's feedback and layout draft): its own page, **UKi Asset Editor**
(`apps/UKi.EditorWeb/assets.html`; `build.py` makes it next to the editor; the character controls are shared:
`chara_ui.js`). Columns: pack tree (+ Add pack) | item details (parts, frame with "shown now", import / download,
copy / paste frame, use on all frames, drawing tools, pieces with role, colour, gradient, order) | stage | character
controls. The stage shows `a * whole + (1 - a) * item` (engine request `isolate`: the item's own pieces and the whole
character; "Rest of character" sets `a`): evenly see-through, no seams, the item solid, what covers it see-through over
it. Vector editor on the stage: Select (move, resize, turn), Points (drag points and curve handles, double-click adds,
Delete removes), Pen (corners and curves), Rectangle, Ellipse, undo / redo, arrows, Ctrl+D; a new item shows its
source frame faintly as a guide; edits are saved into the pack 0.7 s after the last change (restack ~0.3 s). An
item's single pieces are one part (however Kisekae grouped them); sprites are parts with frames. Check: `node
apps/UKi.EditorWeb/asset_drive.js <msedge.exe> "_work/editor_test/UKi Asset Editor.html" <outdir>` (draws with the
mouse). Later the same day (user feedback): standard shortcuts only, taken before the browser (Ctrl+Z / Ctrl+Y /
Ctrl+Shift+Z, Ctrl+C / Ctrl+V a piece, Ctrl+S, Delete, arrows, Esc, Enter; V / A / P / R / E tools as in Illustrator);
`UKi Asset Editor.bat` (made by `build.py`) opens it as an Edge app window, without browser tabs and their keys.
Choosing a frame poses the character so the frame shows (engine request `frame_poses`: one input at a time, then
pairs of the inputs that changed a frame; ~5 s per part, once, in the worker; skirt 5: 16-17 of 22 frames found, the
rest are left to draw by number). What covers the edited item is taken off in the view only (engine request `covering`: where the item is with all clothes off, a worn layer item counts when taking it off changes the picture there; peeled in rounds; small pictures, ~1-2 s; body items such as the chest included; a switch turns it off). Parts have readable names (`Stack::part_names`, made by `tools/kkl_part_names.py` from `uki-items --example partpaths`, into `data/part_names.json`; the converter reads it, `uki-pack set-part-names` patches a pack). Choosing a part that is hidden now sets up what shows it, as frames do: a covering item the view took off is kept on (the bra for its parts), else the engine's search (frame_poses; a tab tried is also put on) changes the setting that shows it (the undershirt's pocket). "Shown" means the node and everything above it visible (`uki_engine::shown_frame`). Clicking a pack shows its details (name, title, author, version, what it needs, its
contents; save, read-only, close). No loose-folder save in the editor (proposed to the user 2026-12-03, not yet confirmed:
packs are what people share; a developer who wants files uses `uki-pack unpack`). Not yet: patterns, editing gradients beyond a two-colour
top-to-bottom one.
- **Export all art / Import all art** (2026-12-21, on every item): a .zip with one SVG per drawing (a folder per part;
  frames that show the same drawing share a file; pose symbols as "pose n"), `art.json` (each file's part, frames and
  checksum) and a READ ME. Import takes the .zip, its unpacked folder or single files, uses only the files that changed,
  keeps the piece names, and can be undone; a file named "frame 4.svg" next to them gives one frame its own drawing.
  Parts are ticked before the export (off: parts the item only carries along). Every SVG names its part on its root
  (`data-uki-part`, `data-uki-frames`), so it is known again under any file name. Check: `art_drive.js <msedge.exe>
  <UKi Asset Editor.html> <outdir> <UKiAddons.ukpack>`.
- A pack opened with the id of one already stacked (the built-in UKiAddons) replaces its items in place, same numbers.
- Open or create a pack; open packs are listed on the left as a tree: pack > tab > sub-category > items
  (KKL > Tops > Vests). The editor can also write a new `.ukpack` from scratch.
- Right click a category: new item there (from the category's template). Click an item: duplicate it (same pack),
  or copy it and paste it into another category or pack.
- A pack can be set read only. Edits to a read-only pack are kept as a diff; right click > "Save changes as new
  pack" writes them as an add-on pack (`needs` the original; `change` / `override` entries). Example: open the KKL
  pack, set it read only, edit a haircut, save the diff as a new pack.
- Patterns get their own tab in the editor (patterns are pack content; see docs/PLAN_HISTORY.md, milestone 4 step 5). Built so far
  (2026-12-04): items.json `"patterns": [{"id", "label", "width", "height", "art"}]` -> `Stack::patterns`
  (`PatternDef`: tile pieces + repeat size); a character's `patterns` (`PatternUse`: tab, slot, pattern, scale,
  angle, x, y); engine `patterns.rs` puts the tiles after each piece the item binds to that slot, clipped by a hidden
  copy of the piece. PNG tiles work (bitmap art, own colours). Games add tiles straight from files too (`uki_add_pattern`, 2026-12-05; no pack). Since 2026-12-05 (user): tiles are masks the layer's colour multiplies (white = the colour), layers stack, `curve` bends tiles over `Stack::curves` (breasts); built-in add-on UKiAddons (`uki/addons/UKiAddons`, 12 presets) is baked into the libraries (`uki-ffi/build.rs`) and stacked at `uki_load` (`uki_load_bare` skips it); the character editor has a Patterns page. Asset editor (2026-12-12): a Patterns entry per pack in the tree (new from blank or a built-in tile, import, SVG text with a live preview, repeat size, duplicate / copy / paste / delete, try on the character; check `node apps/UKi.EditorWeb/tile_drive.js <msedge> <page> <out>`). Tiles are drawn on the stage with the editor's vector tools (12-12). Not yet: per-frame offset / angle tables, item defaults.

## Item templates (agreed with the user 2026-12-03; engine side built)

What a KKL item is, measured on the pack (`cargo run --release -p uki-engine --example itemshape -- <pack> <tab>
<option>`): a few **slots**, each a place in the body tree, each holding art with a fixed number of **frames**. A
skirt has two slots (`skirt0`, `skirt1`) of 22 frames; an undershirt has a body slot (19 frames), a chest slot (131
frames: breast sizes and shapes) and line slots, plus switches on existing parts (sleeve pieces shown at frame 1). A
hairstyle is one slot of single pieces. The pack's rules pick the frame by number from the pose, breast size and so
on; the frames carry no names.

So a new item fits the existing rules when it has the same slots and the same frame count per slot. That is the
template:
- **Made from the tab, not written by hand.** The editor reads the tab's options: the slots they use, each slot's
  frame count, its piece roles (colour slot / shade / line), the colour slots and the switches. Every tab has one
  template, KKL's and a free base pack's alike, with nothing to maintain.
- **New item from scratch:** every frame of every slot starts empty. A frame left empty falls back to the nearest
  filled frame (draw frame 0 only and the item works in every pose, just without the per-pose changes).
- **New item based on an existing one:** starts as a reference to that item's frames; each frame you change
  becomes the new item's own art, the rest stay references (the pack `needs` the source pack, and shares none of its
  art).
- Every new item uses its tab's template; "from scratch" and "based on" are only the two ways of filling it
  (empty frames, or an existing item's frames).
- **Preview (user, 2026-12-03):** the item being edited is drawn solid in the colours set for it; the rest of the
  character is drawn see-through. The item's own settings (colours, its tab settings) and the character's (pose,
  sliders) are tweakable in the editor's built-in character editor, to check colours and fit live.
- **Seeing what a frame is for:** the frames have no names, so the editor shows each frame on a live character in a
  pose that uses it (found by trying the pack's poses once per template), with the source item's frame as a faint
  guide underneath.

Measured 2026-12-03 (`cargo run --release -p uki-items --example tplsurvey -- <pack> <tab>`): a tab has several
**kinds** of item, each with its own slots and frame counts (Skirt: 21 long skirts with 22 frames per half, 12 short
ones with 4, 8 short ones with 4 plus a mask; tops and trousers vary too). So a template is the tab's list of kinds;
"from scratch" picks a kind, "based on" takes its source's. An item made this way reads the rules as its source item
(`Stack::rule_as`: tables and formulas indexed by option), and draws its own art.

Left / right items (shoes, socks, gloves, earrings, sleeves: KKL keeps a tab per side, joined by a Link switch in
the menu): `"pair": "<other item's id>"` on an item names the same item for the other side. The stacker only reports
it (`Report::pairs`, the stack report's items get `"pair"`), so editors and games can put the pair on both sides:
the editors' Link switch maps a paired item to its partner's option (KKL's own items pair by number; an add-on item
with no pair leaves the other side as it was). Each side's art is in the limb's own space and the limb mirrors it, so
the asset editor's "Copy to other side" copies the drawings to the matching parts (the two tabs' template parts,
kind by kind) and pairs the two; again later, it updates the pair. Only between tabs of the same shape (Bra /
Panties is a link too, not two sides). Check: asset_drive.

In the add-on's `items.json` (frames are numbered from 1, as KKL's rules number them; slot = its rig path):
`{"id", "based_on": "kk:Skirt/5", "slots": {"<slot path>": {"1": "a.svg", "7": "b.svg"}}}` (other frames stay
skirt 5's), `"scratch": true` with `based_on` (only its kind; frames not drawn take the nearest drawn frame;
a pose's or length's own symbol without art shows the item's drawing that fits best, stretched; slots
not drawn are empty), or `"tab"` without `based_on` (scratch, the tab's most common kind). Pieces are named by role
(`fill1`, `shade1`, `line`: ITEM_FORMAT.md; the pack's own `color0_0`, `kage0_0`, `sen` still load). Code: `uki-items` `template.rs` (`template`, `put_slots_item`); test
`tests/template.rs`.
Parts drawn per leg pose (socks, shoes, pantyhose: each pose brings its own symbol of the piece): the key
`"<slot path>@<sprite name>"` holds the art of that pose's symbol (`uki-items` `slot_key` gives the key for the
character shown; the editor saves under it). The item gets a copy of that symbol, and `Stack::sprite_swaps`
(tab, option, pose symbol, copy) makes the engine show the copy while the item is worn. Art saved under the plain
slot path does the same for the symbol the default pose uses. Check: `uki-items --example posecheck`. The asset editor's "Use in every pose" writes one drawing to every pose's key, scaled from the shown pose's art box onto each one's (op `pose_symbols` finds the poses; check: `uki-ffi --example poseall`).
The same key holds the art of a part another setting swaps: a shirt's, sweater's or undershirt's body has one symbol per
length (Shirt Length and so on; all dress lengths share one). Such a copy shows on that part only. New pieces in such art take
the item's colours by their names; pieces the symbol already had keep the colour they have there. Check: `uki-items
--example lengthcheck`.
Parts another tab draws (a glove's hand: KKL keeps the hand shapes as options of a tab of their own and a glove only
colours them): `Stack::shared_parts` (pack data, `shared_parts.json`: `{"tab", "path", "by"}`) lists which tab's items
may draw them. To the item such a part is a slot whose frame n is option n - 1 of the other tab; frames not drawn keep the
other tab's art. Pieces named `skin` / `skin-shade` follow the body's skin colour. A held item is cut out where
the usual hand's fingers cross in front of it, and those fingers' outline is part of the item. Pieces of the hand with the
word `front` in their name (`fill1-front`, `line-front`, `skin-front`) go over the item instead, and the cut-out and its
outline are not drawn; with nothing held they are plain pieces (asset editor: "Over held item" under each piece of the hand). Items KKL draws over the whole hand stay over it. Stored as the item's edits while that
option shows (`Tab::variants`). Not for the tab's first item (make a new one from it). An item in the hand picks one of the
same hand shapes (rule field `option`), whatever shape is chosen: the art and colours follow the shape drawn (the node's
frame says which). `"note"` tells people drawing it what the frames are. Code: `uki-items` `shared.rs`.
Clips whose frames the rules pick, not the recording (the penis and the balls: one clip holds every shape, foreskin
and size as a frame of its own, and a formula works out which): `Stack::item_clips` (pack data, `item_clips.json`:
`{"tab", "path", "note"}`) says which tab's item owns such a clip. It is one part of that item with the clip's own
frames; inside an item clip nothing is a part of its own, so a clip nested in a frame is that frame's art (the penis
shaft hangs in a clip of its own per drawing). A redraw is kept as the item's copy of the whole clip, shown in place of
the base's while the item is worn (`Stack::sprite_swaps`, with no `swap_paths` entry: the rig holds the genitals twice).
`"note"` tells people drawing it what the frames are. Check: `uki-items --example clipcheck <pack> <tab> <option>
@<args file>` (every frame exported, written back at once, the picture compared).

The older one-piece form (`part`, `art`) stays for simple items (hats, held items).
Accessory families (hairpieces, ribbons, belts, marks: items worn as many placed copies) take items in the same
form, named by family: `{"id", "based_on": "kk:HairEx/48", "slots": {"~HairEx/HairEx0": {"1": "bun.svg"}}}`. A
family's parts sit under `~<copy_id>`, which stands for the copy (on the character: the family's first worn copy).
The art drawn is the side a single copy shows (side 1); the other side follows it as the source item's two sides
differ (mirrored where the source mirrors). The item's rule formulas read it as its source (`rule_as`).
Code: `uki-items` `family.rs`; test `tests/family.rs`. The asset editor lists families as tree categories; the
root part `~<copy_id>` ("Attach points") holds only placing marks. Not done: what covers a copy (op `covering`
answers none for families).
Rule-only tabs (Tan: each item only switches body pieces on, no art of its own) take
`{"id", "based_on": "kk:Tan/1", "zones": ["chara/ashi0/thigh/actual/thigh/color0", ...]}`: the pieces it switches
on, each zone's edit and colour binding taken from the source item or else the first item that has it
(`template.rs` `zone_paths`, `put_zones_item`; asset op `zones`; check: `--example zonecheck`).

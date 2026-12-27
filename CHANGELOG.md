# Changelog

## Next release

Nothing yet.

## UKiAddons 0.1.2 (2026-12-27, add-on pack only)

- UKiAddons: the Godette sleeves, left out of 0.1.1 by mistake, are back (the Godette demo character wears them).

## UKiAddons 0.1.1 (2026-12-27, add-on pack only)

Only `UKiAddons.ukpack` is new (version 0.1.1): open it in place of the old one. The libraries, editors and demos are
those of 1.0.0, with the older copy built in.

- UKiAddons: torn hems as extra lengths for shirts, sweaters and undershirts ("Torn 2" to "Torn 38"), and torn sleeves in three lengths, those of jackets too ("Torn 6", "Torn 12", "Torn 18").

## 1.0.0 (2026-12-25)

### Breaking
- Packs from beta 2 don't load: make the pack again with the Pack Maker.

### Changed
- UKi's own code is now under the 0BSD licence (was MIT / Apache-2.0): no credit needed.

### New: the editors
Both are web pages that run on your own computer (download `UKi-Editors`). They hold no pack: open your `kkl.ukpack` in them.
- **Character editor.** Dress and pose a character with every control the pack has, sorted into pages and titled sections,
  with a search box and left / right linking. Opens and saves characters and outfits, reads and writes Kisekae codes, and
  exports pictures (PNG, SVG).
- **Asset editor.** Make your own items and packs. New items can start from an existing one or from nothing; draw them right
  on the character (pen, shapes, points, colours, gradients) or in Inkscape and import the SVG. Every frame, leg pose
  and hand shape of an item can have its own drawing. Also makes pattern tiles and effects. Saves `.ukpack` add-ons.

### New: custom content
- **Add-on packs.** Packs stack on top of the base pack: an add-on adds new items, changes existing ones or replaces them,
  as a folder or one `.ukpack` file. Items have stable names (`"you.hats:cone"`) that saved characters keep.
  `AddPacksFolder` / `add_packs_folder` / `addPacks`; README "Add-on packs".
- **Custom items** from SVG or PNG art, as new options of the existing tabs, with any number of named colours. Shapes named
  `fill1`, `shade1`, `line`... take the item's colours, shades and outline. README "Custom items", `ITEM_FORMAT.md`.
- **Items that react to each other.** An item can carry tags (`jacket`, `long-sleeves`; the game's items have them too),
  appear only while something with a tag is worn, hide parts or show other art then, take over another item's colour,
  and offer places for accessories.
- **UKiAddons,** our own add-on pack, is built into every library: 12 pattern tiles, horns, hooves, fingerless gloves
  with painted nails, a belt bag, a snake and the clothes of Godot's mascot Godette. It is also a file of its own, to open in the editors.

### New: characters
- **Patterns.** Any number of pattern layers, each a tile on one item's colour area with its own colour, scale, offset,
  turn and mirroring. They follow the limbs and body in any pose and can bend over the breasts. Use the 12 built-in
  tiles or your own SVG / PNG (`AddPattern`). README "Patterns".
- **Tan lines.** Tan in the shape of any item, worn or not, by an amount, layered:
  `"tan_lines": [{"tab": "Bra", "option": 14, "amount": 60}]`.
- **Paint.** The same with a colour of your choice: `"paint": [{"tab": "RightGlove", "option": 3, "color": "301010"}]`.
- **Body parts in their own colour.** `"part_colors": [{"part": "RightArm", "color": "5A7FD0"}]`.
- **Effects.** Tears, eye shine, swirl, heart and star eyes, breath and ten emotion marks, any number at once, each where
  it belongs or on one of 20 body parts. Add-on packs can bring their own. README "Effects".
- **Hide, flip and free body parts.** The head, neck, body, arms, hands, legs and feet can be hidden, forearms and hands
  flipped, and an elbow turned to any angle, as in Kisekae. README "Hiding and flipping body parts".
- **Overlay.** One colour over the whole character: a silhouette, a night tint, a hit flash. README "Overlay".
- **Leg in front, eyes apart:** which leg is in front when standing (`RightLegPose`, `flip`), and eyes that look opposite
  ways (`RightLookX`, `flip`), as in Kisekae.
- **Pockets** (not in KKL): the chest and lower pockets of every top have their own side, turn, size and position.
- **Sweaters can be tucked in** (not in KKL): skirts and pants can go over the sweater and under the jacket.
- **Characters and outfits as files.** A character saves as a picture (PNG) that opens again as that character, or as
  JSON. An outfit is a thing of its own: take it off one character and put it on another, replacing what they wear or
  adding to it. Opening a file says which packs are missing and works without them. `Outfit`, `Wear`, `SavePng`,
  `SaveJson`, `Open` in every library; README "Saving characters and outfits".

### New: engines and drawing
- **Godot without .NET.** A GDExtension for Godot 4.7: load packs, render to `Image` / `ImageTexture` and layers, and
  read and write codes, all from GDScript. `godot.md`; demo: Mall Day (GDScript).
- **Graphics card.** C#, Python and Godot can draw on the card (`Gpu.TryOpen`, `Gpu.open`, `use_gpu`) and redraw a
  character's layers at other opacities in 1.5-3 ms (`Mix`). Web pages can do it with WebGL2 (`uki_webgl.js`).
- **Draw lists.** `DrawList` / `draw_list` / `drawList` give the picture as drawing commands and `PathMesh` turns each path into
  triangles, for games that draw on their own graphics card.
- `Character` in C# and Python keeps everything its JSON has.

### Faster
- Changing only sliders or the pose on the same outfit is about 20% faster (the dressed character is kept for the last 4
  outfits).

### Fixed
- See-through colours on pieces that several tabs colour (the chest part of a top) faded several times over: the opacity
  now counts once.
- Thin seams between touching pieces: pictures are now drawn at twice the size and averaged down by default (layers too).
- Exported SVGs no longer show light lines in browsers where pieces meet (sleeves, chest, elbows, knees). Option
  `seam_fix`; off by default for SVGs with `layers`.
- Outlines of slanted belts and ribbons are as thin as in Kisekae (some came out three times too thick).
- Sliders and settings that did nothing now work: nipple size and offsets, muscle definition, tail and wing poses, the
  sweater's chest pocket. A chest pocket no longer goes missing at other breast sizes.
- Lace, bows and strings of underwear at the hip are no longer cut off with a leg raised.
- Ribbons on hairpieces show on both sides and on all five hairpieces, at the right height.
- Soft or no hair outline also applies to hairpieces, and the outline settings of ears, animal ears and tails work.
- Lower lashes show on the default eye shape, and with the first lash design every eye shape keeps its own eye white.
- Special eyes that cover one eye, when flipped, keep the character's own other eye.
- The tongue no longer changes shape when the mouth is flipped.
- The first headphones, set to sit on the neck, are no longer drawn on the head as well.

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

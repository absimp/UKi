# UKi (Universal Kisekae) 1.0.0

UKi draws Kisekae-style characters inside your own game. You describe a character (which hair, clothes, colours,
pose...) as plain data, ask UKi for a picture, and show that picture however your engine shows images. UKi draws
single frames only: animation is your game asking for a new frame with different values.

Found a wrong picture? Please report it (a screenshot plus the character JSON helps most).

## Beyond Kisekae

UKi draws what KKL draws. These are UKi's own additions, which KKL does not have:

| Feature | What | See |
|---|---|---|
| Layers | the picture as separate layers per clothing item, belt, ribbon and held item, for damage, wet or dirty effects your game draws | "Layers" below |
| SVG | the picture as vector paths, sharp at any size and zoom | "SVG" below |
| See-through items | whole items see-through, showing what they hide, without layers | "See-through items" below |
| See-through colours | any colour slot as `RRGGBBAA`: just that part of an item becomes see-through | "The character" below |

| Tan lines, paint, body part colours | skin coloured in the shape of any item, or part by part | "The character" below |
| Patterns | tiles on an item's colour areas | "Patterns" below |
| Characters and outfits as files | a picture that opens again as the character; outfits to put on others | "Saving characters and outfits" below |
| Add-on packs and custom items | your own items on top of the pack | "Add-on packs" below |

Kisekae codes cannot hold them: a written code drops colour alpha (layers are a way of drawing, not part of the
character).

## Documentation

| File | What |
|---|---|
| `GUIDE.md` | start here: how a character works, a worked outfit-and-skin example, colours, sliders, framing |
| `REFERENCE.md` | every tab, slider and accessory with its range, default and readable name |
| `API.md` | every function and render option in C#, Python and JavaScript |
| `godot.md` | UKi in plain Godot 4.7 (GDScript), no .NET |
| `DEMOS.md` | how the Mall Day demos use UKi: loading, layers, see-through, photos, animation |
| `python/gallery.py` | a picture page of every design of a tab, to choose option numbers by eye; also what each colour slot paints (`--slots`) and every setting value (`--settings`) |

This file covers installing, layers, SVG, codes and known problems.

## What is in this folder

| Folder | What | For |
|---|---|---|
| `csharp/` | `Uki.cs` + `runtimes/win-x64/uki.dll` | Godot (.NET), Unity, .NET 6+, .NET Framework 4.6.2+ |
| `python/` | `uki.py` + `uki.dll` | Ren'Py 8, Python 3 |
| `js/` | `uki.js` + `uki.wasm` | browsers (Twine/SugarCube, web games), Node |
| `godot/` | `bin/uki_godot.dll` + `bin/uki.gdextension` | Godot 4.7 with GDScript (no .NET) |

Separate downloads: the **UKi Pack Maker** builds the art pack the libraries draw with, and **UKi Editors** are the character
editor and the asset editor (web pages, with a few demo characters).

All the libraries are thin wrappers over the same engine, so they draw the same pictures. Windows x64 builds only
for now (the C# and Python libraries load `uki.dll`; the JS one runs anywhere WebAssembly runs).

## 1. Make the art pack (once)

UKi does not ship Kisekae art. The pack (`kkl.ukpack`) is built on your machine from Kisekae Local (KKL) 108.1.
In the UKi Pack Maker folder, double-click `make-pack.bat`: it downloads KKL 108.1 from the SPNATI repository
(44 MB) and writes `kkl.ukpack` next to itself, in about a minute. Already have KKL 108.1 unpacked? Run
`make-pack.bat "C:\path\to\kkl"` (the folder holding `kkl.exe`) instead. Details: the Pack Maker's README.

## 2. Use the pack in your game

The pack is an ordinary data file (about 5 MB: it comes gzipped, and every UKi library reads it as is). Put it in your game's files and give its **bytes or path** to the
engine when your game starts. Load one engine and keep it for the whole game (loading takes about 0.3 s).

| Engine | Where to put the files | Load |
|---|---|---|
| **Godot 4 (.NET)** | `Uki.cs` in the project; `uki.dll` and `kkl.ukpack` in the project folder | `Uki.Native.LibraryPath = ProjectSettings.GlobalizePath("res://uki.dll");` then `new Uki.Engine(Godot.FileAccess.GetFileAsBytes("res://kkl.ukpack"))` |
| **Unity** | `Uki.cs` under `Assets/`; `uki.dll` under `Assets/Plugins/x86_64/`; `kkl.ukpack` under `Assets/StreamingAssets/` | `new Uki.Engine(File.ReadAllBytes(Path.Combine(Application.streamingAssetsPath, "kkl.ukpack")))` |
| **Other .NET** | `Uki.cs` in the project; `uki.dll` and `kkl.ukpack` next to the exe | `new Uki.Engine(File.ReadAllBytes("kkl.ukpack"))` |
| **Ren'Py 8** | `uki.py` in `game/python-packages/`; `uki.dll` and `kkl.ukpack` in `game/uki/` | `uki.Engine(renpy.loader.transfn("uki/kkl.ukpack"), renpy.loader.transfn("uki/uki.dll"))` in `init python` |
| **Python 3** | `uki.py` and `uki.dll` together; the pack anywhere | `uki.Engine("path/to/kkl.ukpack")` |
| **Web / Twine** | `uki.js`, `uki.wasm` and the pack beside your page | `await UKI.Engine.create(await (await fetch("uki.wasm")).arrayBuffer(), await (await fetch("kkl.ukpack")).arrayBuffer())` |

Notes:
- **Godot export:** files inside the project end up in the game's `.pck`, which is fine for the pack. `uki.dll`
  must sit beside the exported exe instead: exclude it from the export (`*.dll` in the export filter), copy it next
  to the exe, and set `Uki.Native.LibraryPath` to that path when not running in the editor (`OS.HasFeature("editor")`).
  The Mall Day Godot demo does this for the pack too, reading it from beside the exe.
- **Web:** a page opened straight from disk (`file://`) cannot `fetch`. Serve the folder over HTTP, or turn the
  pack into a script (`window.UKI_PACK_B64 = "<base64>"`) and pass that string to `Engine.create`, as the
  Mall Day Twine demo does (`pack-to-js.ps1`).
- **Licensing:** don't upload a pack, or a game with a pack inside, to public sites. Let your players build theirs
  with the Pack Maker (Mall Day's `Play Mall Day.bat` shows how to check for it and say where it goes).

## 3. Draw a character

Python (Ren'Py):
```python
import uki
engine = uki.Engine("kkl.ukpack")              # 0.3 s
png = engine.render_png({"options": {"Hair": 3}, "colors": {"Hair": ["E04080", None, None]}}, scale=0.5)
```
C#:
```csharp
var engine = new Uki.Engine(File.ReadAllBytes("kkl.ukpack"));
byte[] png = engine.RenderPng("{\"options\":{\"Hair\":3}}", new Uki.RenderOptions { Scale = 0.5f });
```
JavaScript:
```js
const engine = await UKI.Engine.create(wasmBytes, packBytes);   // pack may be gzipped
const png = engine.renderPng({ options: { Hair: 3 } }, { scale: 0.5 });
```

**Layers are the recommended way for games.** The same call with layers gives each clothing item as its own picture
(see "Layers" below), so your game can fade, tear or recolour an item without asking UKi again. It costs only
about 1.2-1.5 times a single picture. A single PNG (above) or raw pixels (`render_rgba`) is the faster option when
you never touch items one by one.

```python
layers = engine.render_layers(character, scale=0.5, pixels="rgba")   # raw pixels per layer: no PNG packing
```

## The character (JSON, the same in every language)

Anything left out keeps the pack's default (a girl in a school uniform).

```json
{
  "options":  { "Hair": 3, "Skirt": 5 },                 // option per tab (tab names: engine info, below)
  "worn":     { "Jacket": false, "Undershirt": true },      // take items off / put them on
  "colors":   { "Skirt": ["D23C3C", null, null], "Shirt": ["FFFFFF80"] },   // up to 3 slots per tab, RRGGBB or RRGGBBAA (see-through)
  "sliders":  { "Height": 700, "RightShoulder": 60 },     // body shape, pose, expression
  "settings": { "Bangs": { "layer": 1 } },               // extra per-tab settings
  "copies":   [ { "family": "Hairpiece", "option": 48 } ],  // ribbons, hairpieces, belts, marks (several each)
  "frames":   [ ["chara/mune/mune0/mune", 6] ],          // frame of a self-moving part at one moment
  "tan_lines": [ { "tab": "Bra", "option": 14, "amount": 60 } ],   // tan in an item's shape (0-100)
  "part_colors": [ { "part": "RightArm", "color": "5A7FD0" } ],    // a body part in its own skin colour
  "paint": [ { "tab": "RightGlove", "option": 3, "color": "301010", "amount": 100 } ],   // skin in an item's shape, in a colour
  "patterns": [ { "tab": "Skirt", "slot": 0, "pattern": "me.prints:dots", "scale": 1, "angle": 0, "x": 0, "y": 0 } ]
}
```
Leave out `copies` to keep the default accessories (a ponytail and a bow). Useful tabs: `Hair`, `Bangs`,
`BackHair`, `RightSidelock`, `LeftSidelock`, `Jacket` (blazer), `Shirt`, `Undershirt` (T-shirt), `Sweater`, `Skirt`,
`Pants`, `RightSock`, `LeftSock`, `RightShoe`, `LeftShoe`, `Hat`, `Glasses`, `Bra`, `Panties`, `Skin` (skin colour),
`Tan`, `Breasts`, `Mouth`. Sliders: `Height`, `LegLength`, `HeadScale`, `RightShoulder`, `LeftShoulder`,
`RightElbow`, `LeftElbow`, `RightEyeOpen`, `LeftEyeOpen` (89 open, 40 closed: blinking).
Left and right are the character's own sides: her right arm is on the viewer's left.

`paint` colours the skin in the shape of an item (worn or not, its own art's fading included) towards `color` by
`amount` (0-100), keeping the skin's shading and outlines. It is on the skin, so every item is drawn over it (a
gradient glove as paint, a real glove on top); entries go on in order, after tan lines and body part colours.

`part_colors` gives body parts their own skin colour, shaded like the skin; `info.body_parts` lists them (`Head`,
`Neck`, `Torso`, `Chest`, `RightBreast`, `RightArm` (whole), `RightShoulder`, `RightUpperArm`, `RightForearm`,
`RightHand`, `RightLeg` (whole), `RightThigh`, `RightLowerLeg`, `RightFoot`, and the Left ones). Later entries win
where parts overlap: a blue `RightArm`, then a white `RightHand`. To leave a part out of the picture, see
`hide_nodes` below.

`engine.info` (Python `engine.info`, C# `engine.Info`, JS `engine.info`) lists every tab (option count, colour
slots, worn switch), slider (range, default) and accessory family of your pack.

### Colour slots and settings

Kisekae's items have up to three colour slots (add-on items can have more, with names: `info.items[i].color_names`); what each one paints differs per item (a skirt's body, its pleat lines, its
check pattern). `python gallery.py <pack> Skirt --slots` draws every option three times, slot 1 red, 2 green, 3
blue, the others grey: a slot that changes nothing on an item stays grey.

`settings` are small per-tab switches, `"settings": {"Shirt": {"style": 1, "top": 2}}`. `info.tabs[i].settings`
lists each one's values and default; `python gallery.py <pack> Shirt --settings` draws every value on every option.
The settings of the KKL pack:

| Setting | Tabs | What it does |
|---|---|---|
| `layer` | Bangs, sidelocks, Eyes, Eyebrows, Skirt, Pants, Pantyhose, Panties, Headband, Choker, Necklace... | draw order step (in front of / behind neighbours) |
| `flip` | Hair, Bangs, Nose, Mouth, EyeHighlight, EyeExpression, Tail, Wings, Hat, Glasses | mirrored |
| `flip` | RightLegPose | which leg is in front when both feet are on the ground: 1 = left (default), 0 = right |
| `flip` | RightLookX | 1 = both eyes look the same way (default), 0 = opposite ways |
| `gravity` | BackHair, sidelocks | how the hair hangs when the head turns (KKL's turn switch) |
| `open` | Jacket | closed to wide open |
| `bottom`, `top` | Shirt, Sweater, Undershirt | variants of the hem (`bottom`) and of the neck opening (`top`) |
| `style` | Shirt, Glasses, Headphones | a variant of the design |
| `side` | pocket tabs | 0 both, 1 her left only, 2 her right only |
| `turn`, `size`, `x`, `y` | pocket tabs | *UKi only.* The pocket's turn in degrees, its size in percent and its place (half pixels; `x` towards the middle, `y` down) |
| `rotation` | lower pocket tabs | KKL's combined turn-and-size number (0-14); `turn` and `size` replace it |
| `layer` 0-4 | Skirt, Pants | what is tucked in: 0 nothing, 1 the T-shirt, 2 and the shirt, 3 as 2 but loose, 4 (*UKi only*) and the sweater. A jacket is never tucked in |
| `piece` | Bra | which pieces of the bra are drawn |
| `length` | Tie | tie length |
| `chain` | Choker | chain variant |
| `pose`, `rightPose`, `leftPose` | Tail, Wings | one of two poses |
| `overHat` | AnimalEars | ears over or under a hat |
| `showBangs`, `showBackHair`... | Hat | which hair parts a hat leaves visible |

### Hiding and flipping body parts

These switches are settings too, each under its own name (`Right` = the character's own right; all have a `Left` twin):

| Name | Setting | What it does |
|---|---|---|
| `HeadVisible`, `NeckVisible`, `UpperBodyVisible`, `LowerBodyVisible` | `visible` 0 | the part is not drawn |
| `RightShoulderVisible`, `RightUpperArmVisible`, `RightForearmVisible`, `RightHandVisible` | `visible` 0 | the same, per arm part |
| `RightThighVisible`, `RightButtockVisible`, `RightLowerLegVisible`, `RightFootVisible` | `visible` 0 | the same, per leg part |
| `RightForearmFlip`, `RightHandFlip` | `check` 1 | mirrored |
| `RightElbowFree` | `check` 1 | `RightElbow` is the angle as it is; without it the elbow takes the nearest angle the shoulder allows |

```json
"settings": {"RightForearmVisible": {"visible": 0}, "RightHandVisible": {"visible": 0}, "LeftElbowFree": {"check": 1}}
```

Clothes drawn on a hidden part (a sleeve, a sock) go with it, as in Kisekae.

## Overlay (a colour over the whole character)

```json
"overlay": {"mode": "mix", "color": "203080", "amount": 60}
```

It covers everything she wears and her outlines. Per colour channel, with `c` hers, `o` the overlay's and `a` the
amount (0-100 as 0-1):

| `mode` | Result | For |
|---|---|---|
| `mix` | `c * (1 - a) + o * a` | a tint; at 100 a silhouette |
| `dim` | `(c + o) * a` | coloured and darker |
| `light` | `c * a + o` | a flash of light |
| `invert` | `o - c * a` | a negative |

Glasses lose their lens tint under an overlay, as in Kisekae. Kisekae's body opacity is not read: fade the finished
picture instead.

## Effects (tears, sparkles, emotion marks)

A character can show any number of effects at once, each with its own place, size and frame:

```json
"effects": [
  {"effect": "kk:tears", "frame": 4},
  {"effect": "kk:anger-mark", "place": "Hand", "sides": 0, "scale": 0.8},
  {"effect": "you.pack:puff", "x": 10, "y": -5, "opacity": 0.6, "colors": ["88CCFF"]}
]
```

| Field | Meaning |
|---|---|
| `effect` | its id; `info.effects` lists them all with label, number of `frames` and colours |
| `frame` | the moment shown, 1 to `frames`. **UKi draws single pictures, so your game animates an effect by raising this number** and drawing again. Left out: the frame it rests at |
| `place` | the body part it sits on and moves with (`info.effect_places`). Left out: where the effect belongs |
| `sides` | at a part on both sides (`pair` in `info`): 1 her right, 2 her left, 0 both; elsewhere: 1 as drawn, 2 mirrored, 0 both |
| `x`, `y`, `scale`, `angle` | shift in art pixels, size (1 = as drawn), turn in degrees |
| `opacity` | 0 to 1 |
| `behind` | `true`: under the body part instead of over it (at a place) |
| `colors` | its colours, for effects that take any (add-on ones) |

Only `effect` is needed. Kisekae's own: `kk:eye-shine`, `kk:tears`, `kk:swirl-eyes`, `kk:heart-eyes`, `kk:breath`, `kk:star-eyes`, `kk:sweat-drop`, `kk:anger-mark`, `kk:surprise`, `kk:notice`, `kk:excited`, `kk:nervous-sweat`, `kk:gloom-lines`, `kk:bubbles`, `kk:sparkles`, `kk:soft-glow`.

Places: `Head`, `BesideHead`, `AboveHead`, `Eye`, `Pupil`, `UnderEye`, `Brow`, `Mouth`, `Bangs`, `BackHair`, `SideLock`, `Chest`, `Torso`, `UpperArm`, `Forearm`, `Hand`, `Thigh`, `LowerLeg`, `Foot`, `Figure`. An effect on a part she does not have (`BackHair` on a character without back hair) does not show.

Kisekae codes carry Kisekae's own effects where Kisekae draws them; others, and moved ones, have no code form. Add-on
packs bring new ones (`ITEM_FORMAT.md`, or draw them in the asset editor). Characters saved with the older
`Tears` / `EmotionIcons` options still load.

## Render options

| Option | Meaning |
|---|---|
| `scale` | 1.0 = art pixels (a standing girl is about 380 px tall at 1.0) |
| `padding` | transparent border around the trimmed picture |
| `canvas: {width, height, x, y}` | fixed picture size with her feet at (x, y): sprites that do not jump when poses change |
| `focus: {node, size, dx, dy}` | only a square around one part, e.g. `{"node": "chara/head", "size": 170}` for a portrait |
| `hide: ["Tab", ...]` | take items off for this picture only (the character is not changed) |
| `hide_nodes: ["path", ...]` | leave single pieces out, e.g. the face pieces for a faceless mannequin |
| `alpha: {"path": 0.5, ...}` | make single pieces see-through for this picture (0 = invisible, 1 = solid) |

A character can also carry `"alphas": {"path": 0.5}` itself, so the opacity stays with her.

## See-through items

*UKi only (not in KKL).*

The option `see_through: {"Jacket": 0.3, "Belt:0": 0.5}` (C# `SeeThrough`) makes whole items see-through in a
normal picture (PNG or raw pixels): what they hide shows through (skin, a vest under a jacket, underwear under a
skirt), and each item fades evenly. UKi draws the picture with and without each item and mixes them, so each item
costs one more render; at most 4 items. Per-piece `alpha` and `RRGGBBAA` colours are cheaper but fade each piece on
its own and show nothing an item hides.

## Layers (clothing as separate pictures)

*UKi only (not in KKL).*

For clothing damage, wet or dirty effects your game draws itself: `RenderLayers` (C#), `render_layers` (Python),
`renderLayers` (JS) give the picture as layers, bottom first, all in one frame (`width` x `height`; `canvas` and
`focus` work as for a normal picture). Each layer:

| Field | Meaning |
|---|---|
| `owner` | the item whose pieces these are: a tab (`"Shirt"`), or `"Belt:0"` for the first belt copy; `null` = body |
| `png`, `x`, `y`, `width`, `height` | the layer's picture, cropped, and where it sits in the frame |
| `rgba` | with the option `pixels: "rgba"` (C# `Pixels = "rgba"`): raw straight-alpha RGBA8 instead of `png`. Much faster per frame: no PNG packing in UKi, no unpacking in your game |
| `blend` | `null`, or `"multiply"` / `"screen"`: composite it with that blend mode |
| `under` | not null: pieces these items hide while worn (a bare foot under a sock). Not part of the normal picture: draw it only when one of them is see-through, torn or gone |

Drawing every layer without `under` in order gives the normal picture. One item can be several layers (a shirt
under the arms and over the chest), so edit all layers with its `owner`. To fade an item evenly, mix the picture
with it and without it (`a * with + (1 - a) * without`) rather than fading each of its layers, which shows lines
where its own parts overlap. The body under the clothes keeps its dressed shape (a bra holds the breasts): when an item is
gone for good, take it off the character (`worn`) and render the layers again, and the body settles.
Which items get layers is the pack's list (`engine.info` `layer_items`: clothing, held items, belts, ribbons);
the option `layers: ["Tab", "Family", ...]` picks others.

## SVG (vector pictures)

*UKi only (not in KKL).*

`RenderSvg` (C#), `render_svg` (Python), `renderSvg` (JS) give the picture as SVG text with the same options,
size and anchor as the PNG (`scale` only sets the nominal size: the paths stay sharp when zoomed). Use it in a web
page as an `<img>` or inline, or open it in a vector editor. Groups carry `data-node="<rig path>"`.
With the option `layers` (`true` or a list, as for layers) the SVG has one group per layer instead, bottom first:
`<g data-layer="3" data-owner="Shirt">`; groups with `data-under` (pieces a worn item hides) are written with
`display="none"`. Bitmap parts of
the art (a few patterns) are embedded as PNG.

Browsers smooth the edge of each shape on its own, which would show as lines where clothes meet (an elbow under a
sleeve). So shapes that others cover are switched off in the file (`display="none"`), partly covered ones are cut back
(`clip-path`), and small patches lie under joints of one colour. In a vector editor, make the shapes visible or release the
clip to get them back whole.

The option `seam_fix` (C# `SeamFix`) turns this on or off. Left out, it is on, but off with `layers`: a layer keeps all its
shapes there, and you can fade it yourself (`opacity` on its group). With `layers` and `seam_fix: true` the lines go and every
layer can still be shown or hidden, but the patches show as small squares in a layer you fade. `seam_fix: false` is also the
faster way, for redrawing in a game.

## Draw lists (drawing on your own graphics card)

*UKi only (not in KKL).*

`DrawList` (C#), `draw_list` (Python), `drawList` (JS) give the picture as drawing commands instead of pixels, for
a game that draws with its own graphics card (Godot, WebGL, your own engine). Same options, size and anchor as the
PNG. JSON: `{"width", "height", "origin": [x, y], "cmds": [...]}`, in drawing order:

- `{"fill": [shape, path], "transform": [a, b, c, d, e, f], "paint": ...}`: fill a pack path (even-odd rule);
  `{"stroke": [shape, path], "transform", "width", "round", "paint"}`: its outline, `width` in output pixels
  (0 = a hairline);
- `{"clip": [[shape, path, transform], ...]}` ... `{"clip_end": true}`: draw only inside those paths;
- `{"layer": "normal" | "multiply" | "screen", "alpha"}` ... `{"layer_end": true}`: draw into a new layer, then
  blend it down.

Paints: `{"solid": [r, g, b, a]}` (final colour, opacity in alpha), `{"linear": {"transform", "stops": [[offset, r,
g, b, a], ...], "spread"}}` (runs from x = -1 to 1 in gradient space), `{"radial": {"transform", "focal", "stops",
"spread"}}`, `{"image": {"shape", "image", "transform", "repeat", "smooth", "alpha"}}` (a pack bitmap: `Bitmap(shape, image)` /
`bitmap(...)` give its straight RGBA pixels).
Transforms map path space to output pixels: x' = a x + c y + e, y' = b x + d y + f.

Paths come from the pack and never change, so turn each into triangles once: `PathMesh(shape, path, strokeWidth,
round, tolerance)` / `path_mesh(...)` / `pathMesh(...)` gives `{"vertices": [x, y, ...], "indices": [...]}` in path
space; its fill when `strokeWidth` is 0, else its stroke of that width in path units (for a stroke command, divide
its pixel width by the transform's scale; under a strongly slanted transform, outline the transformed path instead, or
the line gets flattened). A character is a few hundred to about 1,200 commands; the JSON takes about
as long as one build (a few ms).

**Layers and see-through on the card.** `LayerDrawLists` / `layer_draw_lists` / `layerDrawLists` give the layered
picture (as the layer render) with one command list per layer: `{"width", "height", "origin", "layers": [{"owner",
"under", "blend", "cmds"}]}`. An item at opacity a fades as a whole: draw the picture once with it and once without
(leave out its layers, show the `under` layers it hides) and add the two up weighted a and 1 - a; with several
see-through items, every with / without combination. Build the layers once and only redraw when an opacity changes.

**Browsers.** `uki_webgl.js` (next to `uki.js`) draws all of this with WebGL2: `new UKI.WebGL(engine, canvas)`, then
`draw(engine.drawList(...))` or `drawLayers(engine.layerDrawLists(...), {Jacket: 0.4})`. The web editor uses it.

**Desktop: UKi draws on the card for you.** The library has the same pictures drawn on the graphics card (Vulkan,
Direct3D 12 or Metal), no drawing code of your own needed:

| | C# | Python | Godot (GDScript) |
|---|---|---|---|
| open the card (null / None / false when there is none) | `Uki.Gpu.TryOpen()` | `uki.Gpu.open(engine)` | `uki.use_gpu(true)` |
| one picture (as `RenderRgba`, see-through included) | `gpu.RenderRgba(engine, character, options)` | `gpu.render_rgba(character, ...)` | `render_image` / `render_texture` |
| keep a character's layers | `gpu.Layers(engine, character, options)` | `gpu.layers(character, ...)` | `keep_layers(character, options)` |
| redraw them with item opacities | `layers.Mix({"Jacket": 0.3f})` | `layers.mix({"Jacket": 0.3})` | `mix({"Jacket": 0.3})` |

Kept layers are built once (a few ms on the CPU); each `Mix` is then about 1.5-3 ms on the card, for fading,
see-through or taking items off without building her again. `Owners` / `owners` / the `keep_layers` result list the
item keys. `Mix` gives the layers' whole frame (as the layer render), not trimmed. Pictures match the CPU ones except
for anti-aliased edges. Use a card handle from one thread at a time; build layers again after stacking add-on packs.

## Custom items

A folder with `items.json` and SVG art adds items to the loaded pack; each becomes a new option of an existing tab
(a new hat, a new top). The folder's format, piece naming for colour slots and placement: `ITEM_FORMAT.md` section 2
in the source repo.

| | from a folder | from memory |
|---|---|---|
| C# | `engine.AddItemsFolder(folder)` | `engine.AddItems(bundleJson)` |
| Python | `engine.add_items_folder(folder)` | `engine.add_items(bundle)` |
| JS | (no files in the browser) | `engine.addItems({items, files})` |

The bundle is `{"items": <items.json>, "files": {"<art file>": "<svg text>"}}`. Each call returns the added items
(`id`, `label`, `tab`, `option`) and updates the engine's pack description; choose an item as any other option:
`{"options": {"Hat": 65}}`. Option numbers follow load order, so add folders in the same order every run.

## Add-on packs

Packs stack: add-on packs go on top of the base pack (`PACKS.md` in the source repo). An add-on is a folder with
`pack.json` (`{"id": "you.hats", "version": "1.0", "needs": ["kk"]}`), `items.json` and its art, or the same packed
into one `.ukpack` file (the asset editor saves it; or `uki-pack pack <folder> <file>` from the source repo, `unpack` turns it back). `items.json` holds `add` (new
items, as above), `change` (`{"item": "kk:Hat/12", "colors": ["FF0000"], "label": "..."}`) and `override`
(`{"item": "<name>", "part", "art", ...}`: replaces that item).

| | packs folder | from memory |
|---|---|---|
| C# | `engine.AddPacksFolder(folder)` | `engine.AddPacks(json)` |
| Python | `engine.add_packs_folder(folder)` | `engine.add_packs(packs, order)` |
| JS | (no files in the browser) | `engine.addPacks(packs, order)` |

A packs folder holds packed add-ons and add-on folders; an optional `load-order.txt` lists pack ids in order,
otherwise packs load alphabetically by id, each after the packs it needs. From memory, a pack is
`{"pack": <pack.json>, "files": {"<name>": "<text or data URL>"}}` or `{"packed": "<base64>"}`. The call returns a
report: `loaded`, `skipped` (with the reason: a needed pack missing or too old), `conflicts` (items changed by two
packs; the later one wins), `errors`, `items`.

Editors that change add-ons over and over (JS): `engine.restack(packs, order)` stacks the given add-ons in place of
the ones the last `restack` stacked, the same as a fresh engine with `addPacks`, in a fraction of the time (only what
the add-ons changed is put back; tens of milliseconds instead of reloading the base pack). The first call takes the
engine's pack as it is then as the base, so call it on an engine with none of your add-ons yet and use `restack`, not
`addPacks`, from then on. C ABI: `uki_restack`.

Add-on items have stable names, `<pack id>:<item id>`: choose one as `{"options": {"Hat": "you.hats:cone"}}`, and a
saved character keeps the name. If that pack is not loaded the tab keeps its default item. The base pack's own items
stay plain numbers. In C#, `Character.Options` values are `ItemRef` (converts from and to `int`, or holds a name).

## Patterns

*UKi only (not in KKL).*

A pattern layer is a tile repeated over one colour area of an item, clipped to it, under the item's shading and lines;
it moves with the piece. Tiles are masks: their colours are multiplied by the layer's colour, so a white tile takes
that colour and black stays black (a coloured tile is tinted the same way; white leaves it as drawn). Layers are part
of the character, like tan lines, and every output draws them (pictures, layers, SVG, draw lists, the graphics card).

```json
"patterns": [
  {"tab": "Skirt", "slot": 0, "pattern": "uki.addons:checkers", "color": "202020", "scale": 0.6},
  {"tab": "Skirt", "slot": 0, "pattern": "uki.addons:checkers", "color": "D23C3C", "scale": 0.6, "x": 6},
  {"tab": "Jacket", "slot": 0, "pattern": "uki.addons:stripes", "color": "3C6ED2", "scale": 0.4, "curve": true}
]
```

- `tab`, `slot`: the item and its colour area (counted from 0). A pattern on an item also covers its parts in that colour (a
  jacket's sleeves). Trousers have a colour per leg: put one entry on `PantsRightLeg` and one on `PantsLeftLeg`.
- `pattern`: a tile id; `color`: `RRGGBB` or `RRGGBBAA` (see-through layer), default white.
- `scale` (1 = as drawn), `angle` (degrees), `x`, `y` (shift in the item's units).
- `curve`: bend the tiles over the breasts like cloth over a sphere.
- `mirror_x`, `mirror_y`: the tile mirrored left to right / upside down, before it is turned.
- An accessory copy has its own list, `"patterns"` in its entry under `copies` (the same fields without `tab`).
- `group`: a number the editors write, to show entries with the same settings as one row. Nothing else reads it.
- Layers draw in order, the last on top: the same tile twice in two colours, the second shifted by one square, makes
  two-colour checks.

**Preset tiles (UKiAddons).** Built into every library: `uki.addons:dots`, `small-dots`, `stripes`, `pinstripes`,
`diagonal`, `checkers`, `gingham`, `grid`, `zigzag`, `hearts`, `stars`, `diamonds` (`info.patterns` lists them).
They come with the library, no files needed; load a pack without them with `new Engine(pack, builtinAddons: false)` /
`Engine(path, builtin_addons=False)` / `Engine.create(wasm, pack, {builtinAddons: false})` / C `uki_load_bare`.

**Your own tiles** from a file (no add-on pack, no editor):

| C# | Python | JS | Godot |
|---|---|---|---|
| `engine.AddPattern("game:dots", "dots.svg")`, or `(id, "dots.png", bytes)` | `engine.add_pattern("game:dots", path="dots.svg")`, or `data=bytes, file="dots.png"` | `engine.addPattern("game:dots", "dots.svg", svgTextOrBytes)` | `uki.add_pattern("game:dots", "res://dots.svg", 0, 0)` |

Draw white where the layer's colour goes. The repeat cell defaults to the file's own size (SVG width/height or
viewBox, PNG pixels); pass width and height to override. Use your own prefix in the id (`game:`); adding the same id
again replaces the tile. Add-on packs can carry tiles too: `"patterns": [{"id": "dots", "label": "Dots", "art":
"dots.svg"}]` in items.json (id becomes `<pack id>:dots`).

The editor: the **Patterns** page. One row is one pattern on as many places as you tick in the list of what is worn (both
legs, or one); tan lines, paint and body part colours work the same way.

## Saving characters and outfits

A character or an outfit saves as a **PNG** (a normal picture with the data inside) or as **JSON**; `open` reads both.

An **outfit** is everything on the clothing pages (tops to arms & gloves), plus ears, horns, tail, wings and held
items, with colours, settings, accessory copies and patterns. Body, hair, hairpieces, face and pose are not part of it. It
is an object shaped like a character, with `"kind": "outfit"`. Its picture shows it on a gray mannequin.

```python
jacket = engine.outfit(anna)                      # what Anna wears
bea = engine.wear(bea, jacket)                    # Bea wears exactly that, her own clothes come off
bea = engine.wear(bea, jacket, add=True)          # or: it goes on, what she wears besides stays
open("jacket.png", "wb").write(engine.save(jacket))
f = engine.open("jacket.png")                     # {"kind": "outfit", "data": ..., "missing": {"packs": [], "items": []}}
```

| | C# | Python | JS | Godot |
|---|---|---|---|---|
| Take the outfit | `Outfit(character)` -> JSON | `outfit(character)` | `outfit(character)` | `outfit(character)` |
| Put it on | `Wear(character, outfit, add)` | `wear(character, outfit, add=False)` | `wear(character, outfit, add)` | `wear(character, outfit, add)` |
| Save | `SavePng(x, options)`, `SaveJson(x)` | `save(x, format="png", scale=0.5, ...)` | `save(x, { format, scale, ... })` | `save_bytes(x, {"format": "png"})` |
| Your own picture | `TagPng(png, json)` | `tag_png(png, x)` | `tagPng(png, x)` | `tag_png(png, x)` |
| Open | `Open(bytes)` -> `SavedFile` | `open(path_or_bytes)` | `open(bytes)` | `open_bytes(bytes)` |

**In a running game**, no editor involved: ship outfits as files, or let players drop in their own (made in the character
editor or by your game). For example every file in an `outfits` folder:

```python
wardrobe = {}
for path in pathlib.Path("outfits").iterdir():
    try:
        f = engine.open(path)
    except ValueError:
        continue                                  # not a UKi file
    if f["kind"] == "outfit":
        wardrobe[path.stem] = f["data"]           # f["missing"]: what to tell the player
girl = engine.wear(girl, wardrobe["jacket"])
```

- With `add`, an item of the outfit takes the place of the same kind of item (its shirt for the shirt worn); everything else
  stays on.
- **Missing packs.** Add-on items are saved by name. `open` lists the packs and items the engine does not have; the
  character or outfit still works, those items are not drawn, and their names stay in the data.
- Any other file is an error, an ordinary PNG too.
- The data sits in a PNG text chunk (`iTXt`, keyword `UKi`). Websites and programs that save pictures again usually drop
  it: share the file itself, or the JSON.
- A mannequin needs a pack made with this version of the Pack Maker.

## Kisekae codes

All three libraries read and write Kisekae character codes (KKL's latest code format):

| | read a code | write a code |
|---|---|---|
| C# | `engine.ImportCode(code)` | `engine.ExportCode(character)` |
| Python | `engine.import_code(code)` | `engine.export_code(character)` |
| JS | `engine.importCode(code)` | `engine.exportCode(character)` |

A code holds one character. A whole-scene code is read when exactly one character slot is filled (the form
KisekaeImporter writes); its scene part (camera, background, other characters' empty slots) is ignored. Codes from
old Kisekae versions are read as the latest format without KKL's upgrade steps, so very old codes may come out wrong:
open and copy them again in current KKL. Custom (non-Kisekae) items have no code form and are left out of written
codes. Reading a code takes about 15 ms (the first one also reads the code tables: about 0.1 s).

A read character keeps a few Kisekae-only values as settings so a written code gives them back: an accessory
copy's `slot` (its Kisekae slot), `colorN` (the palette number a colour had: written back while the colour is
unchanged), and switches such as `g0`. The engine ignores them when drawing.

## Speed

Milliseconds per frame, native (C#, Python), on a 12-core desktop, for a standing character about 380 px tall
(scale 1) and twice that (scale 2). Fully dressed random characters are at the high end of each range.

| | scale 1 | scale 2 |
|---|---|---|
| Single picture (`render_rgba`) | 7-12 | 11-20 |
| Layers, same outfit as the last call | 9-18 | 13-27 |
| Layers, right after a clothing change | 9-29 | 13-27 |

So a layered character runs at about 50-100 frames a second, and 20 characters on screen take well under a second
to draw once. Characters only need drawing again when something about them changes. In a browser (WebAssembly,
one thread) expect about 2-4 times these numbers. PNG packing adds a few ms per picture: use raw pixels for
per-frame work. Pack load: 0.3 s. For animation, render frames ahead on a background thread / Web Worker and play
them back; the engine is safe to call from several threads at once.

## Credits

UKi stands on other people's work:

- **Kisekae** (Kisekae Set System 2), by its original author, and **Kisekae Local**, the community version
  maintained by the SPNATI team and contributors. All character art is theirs: UKi converts it on your machine and
  never ships it. Many of UKi's rules are ported closely from Kisekae Local's own code, which is why the pictures
  match.
- **KisekaeImporter** (SPNATI): the readable names for tabs, sliders and settings, and the layout of Kisekae codes.
- **Mall Day backgrounds:** CC0 photos, credited in the demos' `shared/bg/CREDITS.md`.

UKi's code was written with heavy use of AI assistance (Anthropic's Claude), directed and checked by its author.
No AI-generated art, audio or other assets are used anywhere in UKi or its demos.

## Licence and art

The UKi code is 0BSD: use it for anything, no credit needed. The art comes from your Kisekae install and stays under Kisekae's terms: do not
redistribute a pack unless you are allowed to.

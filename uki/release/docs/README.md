# UKi (Universal Kisekae) 0.1.0 beta 2

UKi draws Kisekae-style characters inside your own game. You describe a character (which hair, clothes, colours,
pose...) as plain data, ask UKi for a picture, and show that picture however your engine shows images. UKi draws
single frames only: animation is your game asking for a new frame with different values.

This is a **beta**: expect visual bugs. Please report what you find (a screenshot plus the character JSON helps most).

## Beyond Kisekae

UKi draws what KKL draws. These are UKi's own additions, which KKL does not have:

| Feature | What | See |
|---|---|---|
| Layers | the picture as separate layers per clothing item, belt, ribbon and held item, for damage, wet or dirty effects your game draws | "Layers" below |
| SVG | the picture as vector paths, sharp at any size and zoom | "SVG" below |
| See-through items | whole items see-through, showing what they hide, without layers | "See-through items" below |
| See-through colours | any colour slot as `RRGGBBAA`: just that part of an item becomes see-through | "The character" below |

Kisekae codes cannot hold them: a written code drops colour alpha (layers are a way of drawing, not part of the
character).

## Documentation

| File | What |
|---|---|
| `GUIDE.md` | start here: how a character works, a worked outfit-and-skin example, colours, sliders, framing |
| `REFERENCE.md` | every tab, slider and accessory with its range, default and readable name |
| `API.md` | every function and render option in C#, Python and JavaScript |
| `DEMOS.md` | how the Mall Day demos use UKi: loading, layers, see-through, photos, animation |
| `python/gallery.py` | a picture page of every design of a tab, to choose option numbers by eye |

This file covers installing, layers, SVG, codes and known problems.

## What is in this folder

| Folder | What | For |
|---|---|---|
| `csharp/` | `Uki.cs` + `runtimes/win-x64/uki.dll` | Godot (.NET), Unity, .NET 6+, .NET Framework 4.6.2+ |
| `python/` | `uki.py` + `uki.dll` | Ren'Py 8, Python 3 |
| `js/` | `uki.js` + `uki.wasm` | browsers (Twine/SugarCube, web games), Node |

The **UKi Pack Maker** is a separate download: it builds the art pack the libraries draw with.

All three libraries are thin wrappers over the same engine, so they draw the same pictures. Windows x64 builds only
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
  "frames":   [ ["chara/mune/mune0/mune", 6] ]           // frame of a self-moving part at one moment
}
```
Leave out `copies` to keep the default accessories (a ponytail and a bow). Useful tabs: `Hair`, `Bangs`,
`BackHair`, `RightSidelock`, `LeftSidelock`, `Jacket` (blazer), `Shirt`, `Undershirt` (T-shirt), `Sweater`, `Skirt`,
`Pants`, `RightSock`, `LeftSock`, `RightShoe`, `LeftShoe`, `Hat`, `Glasses`, `Bra`, `Panties`, `Skin` (skin colour),
`Tan`, `Breasts`, `Mouth`. Sliders: `Height`, `LegLength`, `HeadScale`, `RightShoulder`, `LeftShoulder`,
`RightElbow`, `LeftElbow`, `RightEyeOpen`, `LeftEyeOpen` (89 open, 40 closed: blinking).
Left and right are the character's own sides: her right arm is on the viewer's left.

`engine.info` (Python `engine.info`, C# `engine.Info`, JS `engine.info`) lists every tab (option count, colour
slots, worn switch), slider (range, default) and accessory family of your pack.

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
where its own parts overlap. The body under the clothes keeps its dressed shape (a bra holds the breasts).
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
the art (a few patterns) are embedded as PNG. Browsers anti-alias each shape on its own, so where two shapes share
an edge (an elbow under a sleeve) a faint hairline can show that the PNG does not have.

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

## Known problems (beta)

- Some accessories place oddly when added from scratch (hairpieces reuse another copy's position).
- Large breasts show a faint extra outline; headphones sit on the head where Kisekae puts them on the neck.
- The `HeadRotation` slider does not tilt the head.
- Some colours do not reach every part of an item (a T-shirt colour paints the sleeves but not the body).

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

The UKi code is MIT/Apache-2.0. The art comes from your Kisekae install and stays under Kisekae's terms: do not
redistribute a pack unless you are allowed to.

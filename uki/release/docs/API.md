# UKi API reference

The same engine behind three wrappers. Names differ only by each language's habit (`render_png`, `RenderPng`,
`renderPng`). For what to put *in* a character see `GUIDE.md` and `REFERENCE.md`.

| | C# (`Uki.cs`) | Python (`uki.py`) | JavaScript (`uki.js`) |
|---|---|---|---|
| Create | `new Uki.Engine(byte[] pack)` | `uki.Engine(pack_path, lib_path=None)` | `await UKI.Engine.create(wasm, pack)` |
| Character | `Uki.Character` or a JSON string | `uki.Character` or a dict | a plain object |
| Errors | throws | raises `RuntimeError` / `ValueError` | throws `Error` |

Pack: C# and JS take the pack **bytes** (plain or gzipped); Python takes a file path. Load one engine and keep it;
every call is thread-safe (JS: use a Web Worker; each worker holds its own engine).

## Engine

| | C# | Python | JS |
|---|---|---|---|
| PNG picture | `byte[] RenderPng(character, RenderOptions)` also `(character, float scale)` | `render_png(character, scale=0.5, focus=None, hide=None, padding=4, hide_nodes=None, canvas=None, alpha=None, see_through=None)` -> `bytes` | `renderPng(character, options)` -> `Uint8Array`; `options` may be a number (scale) |
| Raw pixels | `(int Width, int Height, byte[] Rgba) RenderRgba(character, RenderOptions)` | `render_rgba(...same...)` -> `(width, height, bytes)` | `renderRgba(character, options)` -> `{width, height, rgba: Uint8ClampedArray}` |
| SVG text | `string RenderSvg(character, RenderOptions)` | `render_svg(..., layers=None, seam_fix=None)` -> `str` | `renderSvg(character, options)` -> `string` |
| Draw list | `string DrawList(character, RenderOptions)`; `string PathMesh(shape, path, strokeWidth=0, round=true, tolerance=0)`; `Bitmap(shape, image)` | `draw_list(...)` -> `dict`; `path_mesh(shape, path, stroke_width=0, round=True, tolerance=0)` -> `dict`; `bitmap(shape, image)` | `drawList(character, options)` -> object; `pathMesh(shape, path, strokeWidth, round, tolerance)` -> object; `bitmap(shape, image)` |
| Graphics card (desktop) | `Gpu.TryOpen()` -> `Gpu` or null; `gpu.RenderRgba(engine, character, RenderOptions)`; `gpu.Layers(engine, character, RenderOptions)` -> `GpuLayers` (`Owners`, `Mix(IDictionary<string, float>)` -> `(Width, Height, Rgba)`) | `Gpu.open(engine)` -> `Gpu` or `None`; `gpu.render_rgba(character, ...)`; `gpu.layers(character, ...)` -> `GpuLayers` (`owners`, `mix(dict)` -> `(w, h, bytes)`) | (browsers: `uki_webgl.js`, README "Draw lists") |
| Layers | `LayerSet RenderLayers(character, RenderOptions)` | `render_layers(..., layers=None, pixels="png")` -> `dict` | `renderLayers(character, options)` -> `object` |
| Outfits | `string Outfit(character)`; `Character Wear(character, outfitJson, add=false)` | `outfit(character)` -> `dict`; `wear(character, outfit, add=False)` -> `Character` | `outfit(character)` -> object; `wear(character, outfit, add=false)` -> object |
| Save as a file | `byte[] SavePng(character, RenderOptions)`; `byte[] SaveJson(character)`; `byte[] TagPng(png, json)` | `save(data, format="png", ...as render_png)` -> `bytes`; `tag_png(png, data)` -> `bytes` | `save(data, options)` -> `Uint8Array`; `tagPng(png, data)` |
| Open a saved file | `SavedFile Open(byte[])` (`Kind`, `Json`, `MissingPacks`, `MissingItems`) | `open(file)` -> `{"kind", "data", "missing"}` | `open(bytes)` -> `{kind, data, missing}` |
| Read a code | `Character ImportCode(string)`; `string ImportCodeJson(string)` | `import_code(code)` -> `Character` | `importCode(code)` -> object |
| Write a code | `string ExportCode(character)` | `export_code(character)` -> `str` | `exportCode(character)` -> string |
| Custom items | `JsonArray AddItemsFolder(folder)`; `AddItems(bundleJson)` | `add_items_folder(folder)`; `add_items(bundle)` -> `list` | `addItems(bundle)` -> array |
| Pattern tile | `JsonNode AddPattern(id, path, width=0, height=0, label=null)`; `AddPattern(id, fileName, byte[] data, ...)` | `add_pattern(id, path=None, data=None, file=None, width=0, height=0, label="")` -> `dict` | `addPattern(id, file, data, width=0, height=0, label="")` -> object |
| Add-on packs | `JsonNode AddPacksFolder(folder)`; `AddPacks(json)` | `add_packs_folder(folder)`; `add_packs(packs, order=None)` -> `dict` | `addPacks(packs, order)` -> object; `restack(packs, order)` (editors: README "Add-on packs") |
| Pack description | `JsonNode Info`; `Tab(name)`; `Slider(name)` | `info` (dict); `tab(name)`; `slider(name)` | `info`; `tab(name)`; `slider(name)` |
| Release | `Dispose()` | `close()` | `dispose()` |

`tab(name)` / `slider(name)` return `null` / `None` for an unknown name. The C# `character` arguments also accept a
JSON `string`. JS extra: `UKI.pngUrl(png)` makes an object URL for an `<img>` (and frees the previous one).

C# only: set `Uki.Native.LibraryPath = "<path>/uki.dll"` before the first engine if the DLL is not beside the game.

### `info`

What the loaded pack contains; the same data as `all_options.json`, plus the KKL menu:

| Key | Holds |
|---|---|
| `tabs` | list: `name`, `label`, `category`, `count` (designs), `default`, `switch` (can be taken off), `worn` (on by default), `slots` (colour slots), `settings` (`field`, `default`, `values`), `part_of`, `alternates` (numbers that are an add-on item's other art, shown by themselves while a tag is worn: leave them out of your lists) |
| `sliders` | list: `name`, `category`, `range` (max), `default` |
| `accessories` | list of families: `name`, `count`, `alternates` (as for tabs), `attach`, `default_attach`, `default_depth`, `sliders` |
| `default_copies` | the accessories a character has when it leaves `copies` out |
| `layer_items` | tabs and families `render_layers` splits out by default |
| `menu` | list of menu pages: `label`, `rows` (control names), `labels` (same shape as `rows`), `links`, and `sections` (one per row: `title`, `tab` = the page's own tab or `""`, `item` = the item the row belongs to, `""` = the items in it) |

## Character

| Field | Type | Meaning |
|---|---|---|
| `options` | `{tab: int}` | design per tab, `0..count-1` |
| `worn` | `{tab: bool}` | item on / off (tabs with `switch`) |
| `colors` | `{tab: [color|null, ...]}` | up to `slots` colours: `"RRGGBB"` or `"RRGGBBAA"`; `null` keeps the item's own |
| `sliders` | `{slider: int}` | `0..range` |
| `settings` | `{tab: {field: int}}` | per-tab switches from the tab's `settings` |
| `copies` | list | accessories; omitted = defaults, `[]` = none |
| `alphas` | `{rig path: 0..1}` | opacity per piece that stays with the character |

Anything left out is the pack's default. Unknown names, out-of-range numbers and bad colours are ignored without an
error. C# `Character` has `ToJson()`, `FromJson(string)`, `Clone()`; Python `Character` has `to_dict()`, `to_json()`,
`from_dict()`, `copy()`.

A **copy** (accessory): `{ "family", "option", "attach", "depth", "sides", "turn", "colors": [..], "sliders": {name: int} }`.
Read `info.default_copies` for a full example.

## Render options

All optional. Python takes them as keyword arguments, C# as `RenderOptions` properties (PascalCase: `HideNodes`,
`SeeThrough`), JS as an object with the JSON names below.

| JSON name | Type | Meaning |
|---|---|---|
| `scale` | float, default 0.5 | 1.0 = art pixels (a standing girl is about 380 px tall) |
| `padding` | int, default 4 | transparent border around the trimmed picture |
| `canvas` | `{width, height, x, y}` | fixed picture size; her anchor (feet) sits at pixel (x, y): sprites that don't jump |
| `focus` | `{node, size, dx, dy}` | only a `size`-pixel square around the rig piece `node` (e.g. `chara/head`), shifted by dx, dy |
| `hide` | `[tab, ...]` | items taken off for this picture only |
| `hide_nodes` | `[path, ...]` | single rig pieces left out |
| `alpha` | `{path: 0..1}` | opacity per rig piece, this picture only |
| `see_through` | `{tab or "Family:n": 0..1}` | whole items see-through, showing what they hide; at most 4; each costs one more render |
| `layers` | `[tab or family, ...]` (SVG/layers only) | which items get their own layer; omitted = the pack's `layer_items` |
| `seam_fix` | bool (SVG only) | no lines in browsers where clothes meet; omitted = on, with `layers` off (README, "SVG") |

`render_rgba` returns straight (non-premultiplied) alpha, rows top to bottom.

## Layers result

```
{ width, height, origin: [x, y],
  layers: [ { z, owner, under, blend, x, y, width, height, png } ] }        bottom layer first
```

| Field | Meaning |
|---|---|
| `owner` | the tab (`"Shirt"`), `"<family>:<n>"` for the n-th copy, or `null` for the body |
| `under` | not null: pieces those items hide while worn; draw only when an item is see-through, torn or gone |
| `blend` | `null`, `"multiply"` or `"screen"` |
| `x`, `y`, `width`, `height` | the cropped `png`'s place in the frame |
| `png` | bytes: `byte[]`, Python `bytes`, JS `Uint8Array` |
| `rgba` | instead of `png` when asked for raw pixels (below): straight-alpha RGBA8, `width` x `height`, rows top to bottom |

Raw pixels: C# `RenderOptions.Pixels = "rgba"`, Python `render_layers(..., pixels="rgba")`, JS `options.pixels = "rgba"`
(JS gives a `Uint8ClampedArray`, ready for `new ImageData(rgba, width, height)`). No PNG packing and unpacking per layer:
use it for per-frame redraws.

C# names: `LayerSet { Width, Height, Origin, Layers }`, `Layer { Z, Owner, Under, Blend, X, Y, Width, Height, Png, Rgba }`.
Drawing every layer without `under`, in order, equals the normal picture.

## Errors

- Loading a bad or wrong-version pack fails with `cannot load pack: ...`.
- A render of a character with only ignorable mistakes does **not** fail (see above).
- Code reading fails with `cannot read the code: ...` for text that is not a Kisekae code.

## Rig paths

`focus.node`, `hide_nodes` and `alpha` use paths of the character's drawing tree, such as `chara/head`,
`chara/dou` (torso). KisekaeImporter's part names map onto them (`head.mouth` -> `chara/head/mouth`). The Mall Day
demos use a few (`chara/head` for portraits, face pieces for a mannequin): search their code for `hide_nodes`.

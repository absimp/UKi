# UKi for Godot 4 (GDScript, GDExtension)

`uki_godot.dll` is a GDExtension built with godot-rust for Godot 4.7: plain Godot, no .NET. It adds one class, `Uki`.
(Godot .NET projects can use the C# library instead, see `csharp.md`.)

## Install
Put `uki_godot.dll` and `uki.gdextension` in `res://bin/`, and the pack somewhere the game can read it:

```ini
; res://bin/uki.gdextension
[configuration]
entry_symbol = "gdext_rust_init"
compatibility_minimum = 4.7
reloadable = false

[libraries]
windows.x86_64 = "res://bin/uki_godot.dll"
```

## Use
```gdscript
var uki := Uki.new()
if not uki.load_packs(PackedStringArray(["res://kkl.ukpack", "user://packs"])):  # base pack, then add-ons
    push_error(uki.last_error())
var girl := {"options": {"Hair": 3}, "colors": {"Hair": ["E04080", null, null]}}
$Sprite2D.texture = uki.render_texture(girl, {"scale": 0.5})
```

Characters and options are the same JSON as in every other wrapper (`README.md`, `API.md`): pass a Dictionary or
JSON text. Godot reads every JSON number as a float; whole numbers go back to UKi as integers.

| Method | Returns |
|---|---|
| `load_packs(paths)` | bool. First path: the base `.ukpack`; the rest: packed add-ons or add-on folders |
| `add_pack(path)` | bool. Stacks one more add-on; `stack_report()` gives `{loaded, skipped, conflicts, errors, items}` |
| `info()` | Dictionary: tabs, sliders, accessories, default copies, menu, layer items |
| `render_image(character, options)` | `Image` (RGBA8), or null on failure |
| `render_texture(character, options)` | `ImageTexture` |
| `render_layers(character, options)` | `{width, height, origin, layers: [{z, owner, under, blend, x, y, image, texture}]}` |
| `render_svg(character, options)` | SVG text (options `layers`, `seam_fix`: README "SVG") |
| `draw_list(character, options)` | draw list JSON text (README "Draw lists") |
| `import_code(code)` / `export_code(character)` | Kisekae codes |
| `outfit(character)` | Dictionary: what the character wears (README "Saving characters and outfits") |
| `wear(character, outfit, add)` | Dictionary: the character in that outfit; `add` true keeps the other clothes on |
| `save_bytes(data, options)` | PNG file bytes with the character or outfit inside; options `{"format": "json"}` for JSON |
| `tag_png(png, data)` | your own PNG bytes with the data inside |
| `open_bytes(bytes)` | `{kind, data, missing}` from such a file, null for any other |
| `use_gpu(on)` | bool: draw `render_image` / `render_texture` / `mix` on the graphics card (false: none) |
| `gpu_info()` | `{adapter, samples}` of the card in use |
| `keep_layers(character, options)` | `PackedStringArray` of item keys; keeps her layers for `mix` |
| `mix(opacity)` | `Image` of the kept layers with `{"Jacket": 0.3}` opacities (card only), whole layer frame |
| `add_pattern(id, path, width, height)` | bool: a pattern tile from an SVG / PNG file (README "Patterns"; 0, 0 = the file's size) |
| `last_error()` | text of the last failure |

Check: `godot --headless --path examples/mall-godot-gd --script res://check_gpu.gd` (CPU vs card, mix).

Renders run on the calling thread and use all cores. Folders given to `load_packs` must be real folders (not
inside an exported `.pck`); single files can be `res://` paths.

The Mall Day GDScript demo (`examples/mall-godot-gd`) shows a steady sprite from layers, see-through clothes,
catalogue photos and an animation loop rendered ahead, one picture per game frame.

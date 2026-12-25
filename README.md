# UKi (Universal Kisekae)

UKi draws Kisekae-style characters inside your own game. You describe a character (hair, clothes, colours, body,
pose, expression) as plain JSON, ask UKi for a picture, and show that picture however your engine shows images.

- **Every engine:** a Rust core with C#, Python and JavaScript/WebAssembly libraries that draw identical pictures.
  Tested in Godot 4 (.NET and GDScript), Ren'Py, Twine/SugarCube, web pages and Python; Unity and other .NET hosts use
  the same C# library.
- **Faithful:** the picture follows Kisekae Local (KKL) 108.1, checked against KKL itself on thousands of
  characters.
- **Layers:** each clothing item, held item, belt and ribbon can come as its own picture, for damage, wet or dirty
  effects, or fading items in and out. A layered character draws in about 10-25 ms native.
- **More than Kisekae:** patterns, tan lines, body paint, see-through colours and items, SVG output, outfits and
  characters saved as pictures that open again, and fixed-size sprites that don't jump between poses.
- **Moddable:** make your own clothes and items in the asset editor and share them as add-on packs.
- **Kisekae codes:** read and written.
- **Frames, not animations:** every picture is a still. Anything Kisekae animates (blinking, breathing, poses) is
  an input, and your game asks for a new frame.

> **No Kisekae art is included.** The art comes from the user's own Kisekae Local install: the Pack Maker turns
> it into an art pack (`kkl.ukpack`) on their machine. Don't redistribute packs.

## Quick start

Only want to dress characters? Take **UKi-Editors** and the **Pack Maker** from [Releases](../../releases); no programming
needed. For your own game:

1. Download the library package and the **Pack Maker** from [Releases](../../releases).
2. Run the Pack Maker's `make-pack.bat` once. It fetches KKL 108.1 and writes `kkl.ukpack`, in about a minute.
3. Load the pack once and draw:

```python
import uki
engine = uki.Engine("kkl.ukpack")
layers = engine.render_layers({"options": {"Hair": 3}, "colors": {"Hair": ["E04080"]}}, scale=0.5, pixels="rgba")
png = engine.render_png({"options": {"Hair": 3}}, scale=0.5)   # or one plain picture
```

```csharp
var engine = new Uki.Engine(File.ReadAllBytes("kkl.ukpack"));
var layers = engine.RenderLayers("{\"options\":{\"Hair\":3}}", new Uki.RenderOptions { Scale = 0.5f, Pixels = "rgba" });
```

```js
const engine = await UKI.Engine.create(wasmBytes, packBytes);
const layers = engine.renderLayers({ options: { Hair: 3 } }, { scale: 0.5, pixels: "rgba" });
```

## Documentation

| | |
|---|---|
| [Setup per engine](uki/release/docs/README.md) | installing in Godot, Unity, Ren'Py, Python and web games; layers, SVG, codes, speed |
| [Guide](uki/release/docs/GUIDE.md) | **start here**: how a character works, a worked example, colours, sliders, accessories, framing |
| [API](uki/release/docs/API.md) | every function and render option in C#, Python and JavaScript |
| [Demos](uki/release/docs/DEMOS.md) | how the Mall Day demo games use UKi |
| [Features](FEATURES.md) | what UKi draws, its own additions, and every known difference from Kisekae |
| [Roadmap](ROADMAP.md) | what's planned |
| [Changelog](CHANGELOG.md) | what changed per release |

`REFERENCE.md` (every tab, slider and accessory with its range and default) is generated from a pack and ships in
the docs package.

## Demos

`uki/examples` holds **Mall Day**, one small dress-up game made four times: Godot 4 (.NET), Godot 4 (GDScript), Ren'Py and Twine.
It shows loading, layered sprites, see-through clothes, catalogue photos and pose animation.
`python uki/examples/setup_examples.py` copies a built library and your pack into all of them.

## Building from source

Needs Rust (stable) and, for the web build, the `wasm32-unknown-unknown` target.

```
cd uki
cargo build --release -p uki-ffi -p uki-convert                      # uki.dll / libuki.so, and the pack converter
cargo build --release -p uki-godot                                   # the Godot extension
cargo build --release -p uki-ffi --target wasm32-unknown-unknown     # uki.wasm
cargo test --release                                                 # the picture test needs a pack: UKI_PACK=path
```

To make a pack from source, the converter also needs the KKL recordings (`parts/`, 130 MB, too big for git).
They come in the Pack Maker download: put its `data/parts` folder in `data/`, then
`uki/target/release/uki-convert <KKL 108.1 folder> data/recipe.json data/kkl.ukpack`.

| Path | What |
|---|---|
| `uki/crates/uki-engine` | builds a character from the pack and draws it |
| `uki/crates/uki-format` | the pack format: art, rig, tabs, rules and rule formulas |
| `uki/crates/uki-swf` | reads Kisekae's Flash art |
| `uki/crates/uki-convert` | KKL install + recipe -> `.ukpack` |
| `uki/crates/uki-kkcode` | Kisekae code import and export |
| `uki/crates/uki-ffi` | the C ABI (`uki.dll`, `uki.wasm`) the libraries call |
| `uki/crates/uki-items` | custom items, add-on packs, the `uki-pack` tool |
| `uki/crates/uki-godot` | the GDExtension for Godot |
| `uki/crates/uki-gpu` | optional graphics card renderer (wgpu) |
| `uki/addons` | UKiAddons, the add-on pack built into the libraries |
| `uki/bindings` | C#, Python and JavaScript libraries |
| `apps/UKi.EditorWeb` | the character editor and the asset editor (web pages) |
| `data/` | the rule data the converter puts in a pack (no art) |
| `docs/` | how the rules are organised (`RULE_LEDGER.md`, `PACK_DATA.md`) |

## Contributing

Bug reports are welcome, especially a screenshot next to KKL's picture plus the character JSON.
See [CONTRIBUTING.md](CONTRIBUTING.md).

## Credits

UKi stands on other people's work:

- **Kisekae** (Kisekae Set System 2), by its original author, and **Kisekae Local**, the community version
  maintained by the SPNATI team and contributors. All character art is theirs: UKi converts it on your machine and
  never ships it. Many of UKi's rules are ported closely from Kisekae Local's own code, which is why the pictures
  match.
- **KisekaeImporter** (SPNATI): the readable names for tabs, sliders and settings, and the layout of Kisekae codes.
- **Mall Day backgrounds:** CC0 photos, credited in `uki/examples/shared/bg/CREDITS.md`.

UKi's code was written with heavy use of AI assistance (Anthropic's Claude), directed and checked by its author.
No AI-generated art, audio or other assets are used anywhere in UKi or its demos.

## Licence

The code is under the [BSD Zero Clause License](LICENSE) (0BSD): use it for anything, no credit needed. The Mall Day
backgrounds are CC0 (`uki/examples/shared/bg/CREDITS.md`). Kisekae's art is not part of this repository and stays
under Kisekae's own terms.

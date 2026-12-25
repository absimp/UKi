# Mall Day: how the demos use UKi

Mall Day is one small game made four times: in Godot 4 with C# (.NET) and with GDScript, in Ren'Py (Python) and in
Twine/SugarCube (JavaScript). The player walks a mall, buys clothes from racks, changes hair at a salon and poses in a photo booth.
The scenario (places, racks, poses) is plain data in `shared/mall.json`, the same for all of them. The GDScript version follows the C# one (`main.gd`,
`mall_logic.gd`; the library is the `uki_godot.dll` extension). Each demo has a
"logic" file that turns that data into UKi characters and render options, and a game file that shows the pictures.

| | Godot | Ren'Py | Twine |
|---|---|---|---|
| Game file | `Main.cs` | `game/script.rpy` | `src/mall.js`, `src/mall.tw`, `worker.js` |
| Logic file | `MallLogic.cs` | `game/mall_logic.py` | `src/mall_logic.js` |
| Library | `Uki.cs` + `uki.dll` | `uki.py` + `uki.dll` | `uki.js` + `uki.wasm` |

The examples below name the function to look for in each file.

## 1. Loading the engine once

Load the pack once at start-up and keep the engine for the whole game (about 0.3 s).

- **Godot:** `Main.cs` sets `Uki.Native.LibraryPath`, then `new Uki.Engine(pack)` on a background task, so the
  first frame isn't held up. In an exported game the DLL and the pack sit beside the exe (README "Godot export").
- **Ren'Py:** `script.rpy` `mall()`: `uki.Engine(renpy.loader.transfn("uki/kkl.ukpack"), ...)`, made on first use.
- **Twine:** `worker.js`: `UKI.Engine.create(wasm, pack)` inside a Web Worker, so rendering never blocks the page.
  The pack is embedded as base64 (`uki_pack.js`) because a page opened from disk cannot `fetch`.

## 2. The character as data

The girl is a plain character object (`options`, `worn`, `colors`, `sliders`, `copies`) held in the game's state:
a `JsonNode` in Godot, a dict in the Ren'Py store, a SugarCube variable in Twine. Buying a skirt changes
`options.Skirt` and `worn.Skirt`. Dyeing it changes `colors.Skirt`. Logic: `Apply`, `Paint`, `Toggle` (Godot);
`apply`, `paint`, `toggle` (Python and JS).

## 3. A steady sprite (layers)

All demos draw the girl from **layers**, so the game can show what a see-through item hides:

- `SpriteSpec` / `sprite_layers` / `spriteSpec` builds the request with a fixed `canvas` (her feet always at the
  same point, so the sprite doesn't jump between poses).
- **Godot** `RenderLayered`: `RenderLayers` with `Pixels = "rgba"` (raw pixels, no PNG), every layer blended into
  one image. Layers marked `Under` are kept only while one of their items wears a see-through colour
  (`MallLogic.SeeThrough`). The layers also make a soft normal map for the demo's toon lighting.
- **Ren'Py** `layered()`: each layer becomes an `im.Data` PNG inside one `Composite`.
- **Twine** `worker.js`: `renderSvg` with `layers: true`. The groups for hidden pieces (`data-under`) are switched
  on when their item is see-through.

## 4. See-through colours

A colour with alpha (`RRGGBBAA`) makes that part of an item see-through. The boutique's opacity bar calls
`SetAlpha` / `set_alpha` / `setAlpha`, which rewrites the alpha byte of the item's colours. The sprite code above
then shows what the item covers.

## 5. Catalogue photos (focus, mannequins)

Each rack shows its options as small photos: `PhotoSpec` / `photo` / `photoSpec`. They use `focus` (framing one
body part at a fixed size) and a faceless mannequin character (`Mannequin`: the face pieces go in `hide_nodes`).
Photos are cached by their request, so each one is drawn once.

## 6. Animation: blinking and photo-booth poses

UKi draws stills. An animation is a list of characters, one per frame:

- `PoseAt` / `pose_at` / `poseAt` gives the character at time `t`: slider values eased between the pose's keys,
  plus eyes shut for a few frames when it is time to blink.
- The game renders every frame of the loop ahead (Godot: background tasks; Ren'Py: a thread; Twine: a second
  worker), reusing a frame when the pose repeats (eyes open between blinks). Playback starts once the whole loop is
  ready.
- The frame rate is the player's choice in the booth (8 to 60 fps; 12 or 24 reads as hand-drawn).

## 7. Undressing and hiding for one picture

`hide` (a list of tabs) leaves items out of one picture without changing the character, as in the booth's
"undressed" switch: `Hidden(place, undressed)`.

## 8. Caching

Every picture is cached under its request (character JSON + options): the same input always gives the same
picture. Godot keeps `Task<Texture2D>` per key, Ren'Py keeps a dict of displayables (cleared past 600), Twine
keeps object URLs (oldest revoked past 500).

# UKi guide

How to get a character to look the way you want. Files in this package:

| File | What |
|---|---|
| `GUIDE.md` | this: concepts and recipes |
| `REFERENCE.md` | every tab, slider and accessory with its range, default and KKL name |
| `API.md` | every function and option, in C#, Python and JavaScript |
| `README.md` | install per engine, layers, SVG, codes, known problems |
| `gallery.py` (in the library package, `python/`) | makes a picture page of every design of a tab, so you can pick a number by eye |
| `all_options.json` | the same data as REFERENCE.md, for programs |

## 1. The model in one minute

A **character** is a JSON object (a dictionary in Python, `Uki.Character` in C#). It only needs the things you want
different from the default girl in a school uniform. It has these parts:

| Part | Holds | Example |
|---|---|---|
| `options` | which **design** of each **tab** (a number) | `{"Skirt": 5, "Hair": 12}` |
| `worn` | which items are on (`true`) or off (`false`) | `{"Jacket": false}` |
| `colors` | colours per tab, up to 3 | `{"Skirt": ["D23C3C"]}` |
| `sliders` | body shape, pose, expression (numbers) | `{"Height": 700}` |
| `settings` | small per-tab switches (mirror, layering) | `{"Bangs": {"layer": 1}}` |
| `copies` | the list of ribbons, hairpieces, belts and marks | see section 6 |

A **tab** is one thing a character wears or has: `Skirt`, `Hair`, `Glasses` (glasses). Every tab has a number of
designs (`Skirt` has 42: 0 to 41). `REFERENCE.md` lists all 122 tabs and 164 sliders, grouped like KKL's menu.

Then you ask the engine for a picture of it. Every picture is a still: to animate, change a number and ask again.

## 2. Worked example: a specific outfit and skin colour

Goal: tan-brown skin, a blue T-shirt, a red pleated skirt, no school jacket, pink hair.

```json
{
  "options": { "Hair": 3, "Undershirt": 3, "Skirt": 5 },
  "worn":    { "Jacket": false, "Sweater": false, "Shirt": false, "Undershirt": true, "Skirt": true },
  "colors":  {
    "Skin":   ["8B5A3C"],
    "Hair":   ["E04080", "E04080"],
    "Undershirt": ["3C6ED2"],
    "Skirt":  ["D23C3C"]
  }
}
```

Step by step:

1. **Skin colour** is the `Skin` tab's colour. `Skin` has no designs to pick, only a colour: `"Skin": ["8B5A3C"]`.
   `Tan` is a separate *tan* overlay (tan lines, with its own colour); use it for tan marks, not for skin tone.
2. **Take off what you don't want.** The default girl wears a jacket (`Jacket`) and a shirt (`Shirt`); each is a tab
   you switch off with `worn`. Tabs that can be taken off are marked *yes* in `REFERENCE.md`.
3. **Pick the designs.** Each clothing tab has numbered designs. You can't tell what number 5 looks like from the
   number, so look (section 3).
4. **Colour them.** `colors[tab]` is a list of colours: up to three for Kisekae's items, any number for add-on items. Anything you leave out or set to `null` keeps the
   item's own colour.

Draw it (Python; the other languages are the same call, see `API.md`):

```python
import json, uki
engine = uki.Engine("kkl.ukpack")
girl = json.load(open("my_outfit.json"))
open("girl.png", "wb").write(engine.render_png(girl, scale=1.0))
```

Saving a character is saving that JSON. Loading it is reading the file back.

## 3. Finding the design numbers

Designs have numbers, not names. To see them, make a picture page from your own pack:

```
python gallery.py kkl.ukpack Skirt
```

This writes `gallery_Skirt.html`: open it in a browser. Every design of the tab is drawn on the default girl,
labelled with its number. Try several tabs at once (`Hair Bangs Megane`), list all tab names with `--list`, or paint
the whole page in a colour to preview it (`--color D23C3C`). The pages hold Kisekae art: keep them for yourself.

Other ways to find a look:
- Have a Kisekae character code (from KKL or anywhere else)? `engine.import_code(code)` gives you the whole character as
  JSON, numbers included. Print it and read off the numbers you want.
- The `all_options.json` `full_character` is a complete character with every tab at its default.

## 4. Colours

- Colours are text: `"RRGGBB"` (hex, like web colours) or `"RRGGBBAA"` (the last two digits are opacity: `FF` solid,
  `80` half, `00` invisible). `null` = keep the item's own colour.
- Slots, in order. **Slot 1 is the main fill. Slot 2 is the outline / edge colour** (set it to dark red on a red skirt
  to match, or leave it). **Slot 3** is a third colour area and only exists on items
  that have one; which part it paints varies by item and is undocumented. `REFERENCE.md` says how many slots each tab has; 0 means the tab has no colour of its own.
- Colours with alpha make just that part of the item see-through. To fade a whole item evenly, use
  `see_through` (API.md).
- Hair has three slots; skin (`Skin`) has one.
- A colour you set and then want back to default: use `null` in that slot.

## 5. Body, pose and expression (sliders)

Sliders are whole numbers; each has a range (0 to 100, 1000, 3600...) and a default in `REFERENCE.md`.
The ones most people reach for:

| What | Slider(s) |
|---|---|
| Height, build | `Height`, `BodyScale`, `TorsoWidth`, `LegLength` (leg length), `LegWidth`, `ShoulderWidth`, `HipWidth` |
| Head | `HeadScale`, `NeckLength` |
| Arm pose | `RightShoulder`, `LeftShoulder` (shoulders), `RightElbow`, `LeftElbow` (elbows); hand shapes are the `RightHandShape`, `LeftHandShape` *tabs* |
| Legs / stance | `RightLegPose`, `LeftLegPose` (leg poses, tabs), `X`, `Y`, `BodyRotation` (position and rotation), `Jump` |
| Eyes open / closed | `RightEyeOpen`, `LeftEyeOpen` (89 open, 40 closed) |
| Eyes looking | `RightLookX`, `RightLookY`, `LeftLookX`, `LeftLookY` |
| Mouth, brows | tabs `Mouth`, `RightBrowExpression`, `LeftBrowExpression`; sliders `MouthWidth`, `MouthHeight`... |
| Blush, tears | `Blush` (blush), `TearAmount` (tears) |

Pose and expression work like everything else: set the value, render. For a blink render two pictures
(eyes 89 and 40) ahead of time and swap them. For a walk or gesture render each frame in advance.
Left and right are the character's own sides: her `RightShoulder` is the arm on the viewer's left.

## 6. Ribbons, hairpieces, belts and marks (copies)

These are not tabs. A character holds a *list* of them, as many as you like. Each entry names a **family**
(`Ribbon`, `Hairpiece`, `Belt`, `Mark`), a design number, an attach point and its own sliders:

```json
"copies": [
  { "family": "Ribbon",  "option": 46, "attach": 0, "colors": ["FF3060", null, null],
    "sliders": { "ScaleX": 270, "X": 30, "Y": 800 } },
  { "family": "Hairpiece", "option": 48, "attach": 0 }
]
```

Leaving `copies` out keeps the default ones (a ponytail and a bow). Writing `"copies": []` removes them all.
Families, option counts and sliders are in `REFERENCE.md` ("Accessories"). To pick a design by eye:
`python gallery.py kkl.ukpack Ribbon` (also `Hairpiece`, `Belt`, `Mark`). A few designs sit behind the head at
the default attach point, so their picture looks empty: try them at `attach` 1.

**Attach points.** `attach` says which body part the copy hangs on; it then moves, turns and layers with that part.
The numbers are Kisekae's own, so codes keep them. A copy has a left and a right side (`sides`); on paired parts
(hands, legs, sidelocks) each side goes on its own limb.

| `attach` | Ribbon | Hairpiece | Mark |
|---|---|---|---|
| 0 | behind or in front of the whole figure, following the head (default) | the same (default) | face (default) |
| 1 | head | head | eyelids |
| 2 | chest | bangs | eyeballs |
| 3 | waist / torso | back hair | mouth |
| 4 | back hair | back hair, other layer | eyes |
| 5 | sidelocks | - | around the eyes |
| 6 | on the first hairpiece (right side only so far) | - | eyebrows |
| 91 | whole figure, not following the head | the same | - |
| 92 | upper arms | upper arms | - |
| 93 | lower arms | lower arms | - |
| 94 | hands | hands | - |
| 95 | thighs | thighs | - |
| 96 | lower legs | lower legs | - |
| 97 | feet | feet | - |
| 98 | waist, layered among the body parts (3 sits over them) | waist | - |
| 99 | chest, layered among the body parts (2 sits over them) | chest | - |

Belts have one attach point, 0 (the waist). `depth` (0-3, per family) picks the layer at that attach point: behind
or in front of the part's other pieces. `info.accessories` lists each family's attach points and defaults.

## 7. The picture: size, framing, cropping

`render_png(character, scale=..., ...)`:

| I want | Option |
|---|---|
| Bigger or smaller | `scale`: 1.0 is the art's own size (a standing girl is about 380 px tall) |
| A sprite that doesn't jump between poses | `canvas = {width, height, x, y}`: fixed picture size, her feet at (x, y) |
| A face portrait | `focus = {node: "chara/head", size: 170, dy: -15}` |
| Same girl without some item for this picture only | `hide = ["Jacket", "Skirt"]` |
| A faceless mannequin | `hide_nodes` with the face pieces' paths |
| A part half see-through | `alpha = {"chara/dou": 0.5}` |
| A whole item half see-through, showing what it hides | `see_through = {"Jacket": 0.5}` |
| Vector output | `render_svg` |
| Each clothing item as its own picture | `render_layers` |
| Raw pixels, no PNG packing (faster per frame) | `render_rgba` |

All of these are listed with types in `API.md`.

## 8. Putting it in a game: the loop

1. Load the engine **once** when the game starts (about 0.3 s) and keep it.
2. Keep your characters as data (JSON). Change values to change the look.
3. When something changes, call a render function and show the picture.
4. Cache pictures by the character's JSON (+ options): the same input gives the same picture.
5. For animation, render frames ahead on a background thread / Web Worker. The engine is safe to call from many
   threads at once. One layered frame is about 10-25 ms native, 2-4 times that in a browser (README "Speed").
6. Prefer layers (`render_layers` with `pixels="rgba"`): your game can then fade or swap single items without a new
   render. Use a single picture only where you never touch items one by one.

The Mall Day demos (Godot, Ren'Py, Twine) do exactly this: look at their code for loading, a steady sprite, a
portrait, blinking and outfit changes in a real project.

## Saving, and outfits

`engine.save(girl)` gives a PNG that `engine.open` reads back as the character. `engine.outfit(girl)` takes only what she
wears, `engine.wear(other, outfit, add=False)` puts it on somebody else: `README.md`, "Saving characters and outfits".

## 9. Kisekae codes

`engine.import_code(code)` reads a Kisekae code (KKL's newest format) into a character; `engine.export_code(character)`
writes one back. Codes cannot hold UKi-only things (alpha colours, layers). Details and limits: `README.md`.

## 10. Per-tab settings

`settings` holds small switches per tab: `{"Bangs": {"layer": 1, "flip": 1}}`. Which tab has which, and the values
it allows, is in `REFERENCE.md` (the "Settings" column).

| Setting | Tabs | What it does |
|---|---|---|
The most used ones:

| Setting | What it does |
|---|---|
| `layer` | which of the item's layer positions it sits in, from back (0) towards front: bangs behind or over a hat |
| `flip` | mirror the design left to right |
| `gravity` | back hair and sidelocks: 1 swings with the head's tilt, 0 keeps its shape |
| `open` | `Jacket`: how far it stands open |
| `piece` | `Bra` two-piece designs: 0 both, 1 top only, 2 bottom only |
| `showBangs`, `showBackHair`, ... | `Hat`: 1 shows that hair part under the hat, 0 hides it |

`REFERENCE.md` "Settings" lists every setting.

## 10b. What is not documented

- the third colour slot of an item: it exists where `REFERENCE.md` lists 3 slots, but what it paints varies by item;
- what each of the several hundred design numbers looks like: there are no names, only pictures (`gallery.py`).

## 11. If something looks wrong

- **A value seems to do nothing:** UKi gives no error for an unknown tab or slider name, a design number out of
  range, or a malformed colour: it ignores the value and draws the default. Check the spelling and range against
  `REFERENCE.md` (names are Kisekae's, and case matters) and that colours are 6 or 8 hex digits.
- **An item doesn't show:** is it on? (`worn`). Is something over it (a jacket over a shirt)? Is the design number
  inside its range?
- **Browser can't load the pack from a `file://` page:** serve the folder over HTTP (see `README.md`).
- **Wrong picture compared to Kisekae:** please send a screenshot and the character JSON.

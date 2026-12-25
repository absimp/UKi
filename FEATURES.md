# Features

## What UKi draws
Any single frame Kisekae Local (KKL) 108.1 can show of one character: body, face, expressions, hair, clothing,
held items, ribbons, hairpieces, belts, marks, every pose slider. It's checked against KKL itself on about
10,000 pictures of single settings and pairs of settings, some 250 random characters, KKL's built-in presets and real
character codes.

Out of scope: scenes, backgrounds, map props, free-floating items, speech bubbles, filters (glow, blur), and moving
the whole character (place the picture yourself).

## Beyond Kisekae (UKi only)
| Feature | What |
|---|---|
| Layers | each clothing item, held item, belt and ribbon as its own picture, for damage, wet or dirty effects and fades |
| Effects | tears, sparkles, emotion marks and a pack's own, any number at once, on 20 body parts, animated frame by frame by the game |
| Raw pixels | layers or pictures as straight RGBA, no PNG packing, for per-frame use |
| See-through colours | any colour slot as `RRGGBBAA` |
| See-through items | whole items faded, showing what they cover |
| SVG | the picture as vector paths, also by layers |
| Fixed canvas | sprites that don't jump between poses; `focus` frames one body part |
| Hiding | leave items or single pieces out of one picture without changing the character |
| Readable names | `Jacket`, `RightArmFrame` instead of Kisekae's internal names |
| Same pixels everywhere | native and browser builds draw identical pictures on any machine |
| Kisekae codes | import and export (code versions 105-108) |
| Characters and outfits as files | a PNG that opens again as the character, or JSON; outfits as their own thing, put on another character (replace or add); warns about missing packs |
| Add-on packs | packs stack on the base pack: add, change or replace items; stable item names in saves; packs folder, load order, conflict report; `uki-pack` packs, unpacks and merges |
| Custom items | new options for existing tabs from SVG or PNG art |
| Character editor | a web page to dress, pose, save and export characters and outfits |
| Asset editor | a web page to draw, import and change items and pattern tiles, and save them as add-on packs |
| Patterns | any number of tile layers on an item's colour areas, each with its own colour, scale, offset, turn and mirroring; 12 built-in tiles, your own SVG / PNG tiles |
| Tan lines | tan in the shape of any item, worn or not, layered |
| Hidden and flipped body parts | any body part taken away (clothes on limbs go with it), forearms and hands flipped, elbows at any angle; as in KKL |
| Overlay | one colour over the whole character (silhouette, night, hit flash), four mixing modes |
| Body part colours | an arm, leg, the head... in its own skin colour |
| Graphics card | desktop libraries can draw on the card and re-mix layers with item opacities in a few ms; draw lists and path meshes for games' own renderers; the web editor draws with WebGL2 |
| Godot without .NET | a GDExtension for GDScript projects |

## Differences from Kisekae
UKi draws what KKL draws, with these exceptions.

**On purpose:**
- **Edges:** UKi's anti-aliasing is sharper than Flash's, so outlines can differ by a pixel.
- **KKL bugs aren't copied.** For example, belt design 18 makes KKL draw a hand mask as a solid column.
- **No load-order effects:** in KKL, a few results depend on what was loaded before, such as a hat hiding a bangs
  outline only after a code load. UKi always gives the result of setting the value in KKL's menu.
- **Old codes:** codes from Kisekae versions 104 and older are read as the current format, without KKL's upgrade
  steps.
- **Erection** (Genitals page): holds only while the penis angle is set by the slider, as in Kisekae, which
  drops it again on every pass while the angle is Automatic.

**Known limits:**
- **Skirts:** about 2% of skirt frames come out one frame off KKL's in some leg poses. Flash's hit test has a
  rounding step that can't be reproduced exactly.
- **SVG in browsers:** a barely visible trace can stay at some joints of see-through tights; the pixel pictures don't
  have it.
- **Layers:** the body under clothes keeps its dressed shape (a worn bra holds the breasts). For an item that is gone
  for good, take it off the character and render again.

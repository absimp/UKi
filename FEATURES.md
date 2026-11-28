# Features

## What UKi draws
Any single frame Kisekae Local (KKL) 108.1 can show of one character: body, face, expressions, hair, clothing,
held items, ribbons, hairpieces, belts, marks, every pose slider. It's checked against KKL itself on thousands of
random characters, KKL's built-in presets and real character codes.

Out of scope: scenes, backgrounds, map props, free-floating items, speech bubbles, filters (glow, blur), and moving
the whole character (place the picture yourself).

## Beyond Kisekae (UKi only)
| Feature | What |
|---|---|
| Layers | each clothing item, held item, belt and ribbon as its own picture, for damage, wet or dirty effects and fades |
| Raw pixels | layers or pictures as straight RGBA, no PNG packing, for per-frame use |
| See-through colours | any colour slot as `RRGGBBAA` |
| See-through items | whole items faded, showing what they cover |
| SVG | the picture as vector paths, also by layers |
| Fixed canvas | sprites that don't jump between poses; `focus` frames one body part |
| Hiding | leave items or single pieces out of one picture without changing the character |
| Readable names | `Jacket`, `RightArmFrame` instead of Kisekae's internal names |
| Same pixels everywhere | native and browser builds draw identical pictures on any machine |
| Kisekae codes | import and export (code versions 105-108) |

## Differences from Kisekae
UKi draws what KKL draws, with these exceptions.

**On purpose:**
- **Edges:** UKi's anti-aliasing is sharper than Flash's, so outlines can differ by a pixel.
- **KKL bugs aren't copied.** For example, belt design 18 makes KKL draw a hand mask as a solid column.
- **No load-order effects:** in KKL, a few results depend on what was loaded before, such as a hat hiding a bangs
  outline only after a code load. UKi always gives the result of setting the value in KKL's menu.
- **Old codes:** codes from Kisekae versions 104 and older are read as the current format, without KKL's upgrade
  steps.

**Known limits:**
- **Skirts:** about 2% of skirt frames come out one frame off KKL's in some leg poses. Flash's hit test has a
  rounding step that can't be reproduced exactly.
- **A few rare pieces** in a handful of tested pictures: a small glass piece by the lower leg, a belt mask, and a
  faint smear that only KKL draws.
- **Hairpieces** added from scratch can sit oddly: they reuse another copy's position.
- **Large breasts** show a faint extra outline. **Headphones** sit on the head where KKL puts them on the neck.
- **`HeadRotation`** doesn't tilt the head.
- **Some colours** don't reach every part of an item (a T-shirt colour paints the sleeves but not the body).
- **Seams:** where clothing lies exactly on skin with the same edge (elbows, knees), a faint light seam can show.
- **Layers:** the body under clothes keeps its dressed shape (a worn bra holds the breasts).

# Roadmap

What's planned, roughly in order. Nothing here has a date.

## Next
- **First public release:** library package (C#, Python, JS), Pack Maker, docs and the three Mall Day demos.
- **Custom items:** modders add their own clothes and accessories as pack data (art plus the same rule formulas
  the Kisekae items use). The format is sketched in `uki/docs/ITEM_FORMAT.md`.
- **Packs that stack:** a mod pack loads on top of the Kisekae pack (`uki/docs/PACKS.md`).
- **Asset editor:** import art, cut it into frames and attach it to rules, without writing JSON by hand.

## Later
- **Graphics card rendering for games:** the engine already makes a GPU draw list (`uki-gpu`, wgpu). Next it
  goes into the libraries, so a game can draw characters on its own card, plus a WebGPU build for the browser.
- **Layers on the card:** per-item opacity mixed on the GPU, so fading clothes costs one GPU frame.
- **Faster character builds** (now the floor of every frame on every platform).
- **Bare body under torn clothes:** an option for layered output to draw the body in its undressed shape.
- **More platforms:** Linux and macOS builds of the native library (the code is portable; only Windows x64 and
  WebAssembly are built and tested).

## Docs
- What the third colour slot paints on each item.
- Pictures of each `style` value for the items that have one.

Want something not listed? Open an issue.

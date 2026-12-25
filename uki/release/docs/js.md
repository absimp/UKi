# UKi for JavaScript (browsers, Twine/SugarCube, Node)

`uki.js` is a plain script (defines `UKI`, or `module.exports` in Node); `uki.wasm` is the engine.

```js
const engine = await UKI.Engine.create(wasmBytes, packBytes);  // ArrayBuffer, Uint8Array or base64; pack may be .gz
const png = engine.renderPng(character, { scale: 1.45, canvas: { width: 520, height: 720, x: 260, y: 712 } });
img.src = UKI.pngUrl(png);
const girl = engine.importCode(code);       // a Kisekae code -> character object
const text = engine.exportCode(girl);       // -> Kisekae code
const outfit = engine.outfit(girl);         // what she wears; engine.wear(other, outfit, add) puts it on
const file = engine.save(girl);             // PNG bytes that engine.open(bytes) reads back (README "Saving characters...")
```

**SVG** (README, "SVG"): `engine.renderSvg(character, options)` returns SVG text; options as `renderPng`.

**Draw lists** (README, "Draw lists"): `engine.drawList(character, options)` returns the drawing commands (object);
`engine.pathMesh(shape, path, strokeWidth)` a pack path as triangles (for WebGL / WebGPU).

**Layers** (README, "Layers"): `engine.renderLayers(character, { canvas })` returns `{ width, height, origin,
layers: [{ z, owner, under, blend, x, y, width, height, png }] }`, bottom first; `png` is a Uint8Array. Use each
layer's `blend` as the canvas `globalCompositeOperation`. The web editor's "Separate clothing layers" checkbox
shows it in use, with even fading per item.

Rendering takes about 50 ms per sprite frame, so render in a **Web Worker** (`examples/worker.js`): the page stays
smooth and animation frames can be rendered ahead and played back. `examples/example.html` shows the whole setup.

Files opened straight from disk (`file://`) cannot `fetch` the pack. Serve the folder over HTTP, or embed the wasm
and gzipped pack as base64 in a script file (the Twine example in the UKi repository does that).

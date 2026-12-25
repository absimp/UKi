# UKi for Python (Ren'Py 8, Python 3)

`uki.py` needs only `ctypes` and `json`. Keep `uki.dll` next to it, or pass its path.

Ren'Py: put `uki.py` in `game/python-packages/`, and `uki.dll` + your `kkl.ukpack` in `game/uki/`:

```renpy
init python:
    import uki
    engine = uki.Engine(renpy.loader.transfn("uki/kkl.ukpack"), renpy.loader.transfn("uki/uki.dll"))

    def girl_sprite(st, at):
        png = engine.render_png(store.girl, 1.45, canvas={"width": 520, "height": 720, "x": 260, "y": 712})
        return im.Data(png, "girl.png"), None

image girl = DynamicDisplayable(girl_sprite)
default girl = {"options": {}, "worn": {}, "colors": {}, "sliders": {}}
```
Keep the engine out of saved variables (create it in `init python`, as above). Cache pictures by the character's
JSON so Ren'Py does not re-render on every interaction. `render_png` is safe to call from threads (pre-render
animation frames with `threading.Thread`). See `example.py`.

```python
engine.render_png(character, scale=0.5, focus=None, hide=None, padding=4, hide_nodes=None, canvas=None, alpha=None)
engine.render_layers(character, scale=0.5, canvas=None, focus=None, layers=None)   # README "Layers"; png as bytes
engine.render_svg(character, scale=0.5, canvas=None, focus=None, layers=None, seam_fix=None)   # README "SVG"; text
engine.draw_list(character, scale=0.5)          # README "Draw lists"; dict of drawing commands
engine.path_mesh(shape, path, stroke_width=0)   # a pack path as triangles
engine.import_code(code)        # a Kisekae code -> Character
engine.export_code(character)   # -> Kisekae code
engine.outfit(character)        # what she wears; engine.wear(other, outfit, add=False) puts it on
engine.save(character)          # PNG bytes that engine.open(path or bytes) reads back; README "Saving characters..."
engine.info          # tabs, sliders, accessory families
gpu = uki.Gpu.open(engine)                   # graphics card (desktop); None without one
gpu.render_rgba(character, scale=0.5)        # as engine.render_rgba, drawn on the card
layers = gpu.layers(character); layers.mix({"Jacket": 0.3})   # keep layers, redraw with item opacities
engine.tab("Hair")   # one tab's description
```

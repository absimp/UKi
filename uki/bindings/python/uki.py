"""UKi for Python: renders Kisekae-style characters from a .ukpack.

Needs the native library (uki.dll / libuki.so / libuki.dylib) next to this file or at a path you pass.
Uses only ctypes and json, so it runs in Ren'Py's embedded Python too.

    import uki
    eng = uki.Engine("kkl.ukpack")
    ch = uki.Character()                 # pack defaults
    ch.options["Hair"] = 3
    ch.colors["Hair"] = ["FF8800", None, None]
    ch.sliders["Height"] = 80
    png = eng.render_png(ch, scale=0.5)

Colours are "RRGGBB", or "RRGGBBAA" for a see-through colour. Layers (clothing as separate pictures, for damage /
wet / dirty effects your game draws):

    layers = eng.render_layers(ch, scale=0.5)   # {"width", "height", "origin", "layers": [...]} bottom first
    for l in layers["layers"]: ...              # l["png"] (bytes) at (l["x"], l["y"]); l["owner"]: tab, "Belt:0" or None
"""
import base64
import ctypes
import json
import os
import sys

_HERE = os.path.dirname(os.path.abspath(__file__))


def _lib_name():
    if sys.platform.startswith("win"):
        return "uki.dll"
    if sys.platform == "darwin":
        return "libuki.dylib"
    return "libuki.so"


class Character(object):
    """A character: chosen option per tab, worn switches, settings, colours, sliders, accessory copies.
    Anything not set keeps the pack's default. `copies=None` wears the pack's default accessories."""

    def __init__(self, options=None, worn=None, settings=None, colors=None, sliders=None, copies=None, alphas=None):
        self.options = dict(options or {})
        self.worn = dict(worn or {})
        self.settings = dict(settings or {})
        self.colors = dict(colors or {})
        self.sliders = dict(sliders or {})
        self.copies = None if copies is None else list(copies)
        # opacity per rig piece by path, 0..1 (like KKL's per-part alpha)
        self.alphas = dict(alphas or {})

    def to_dict(self):
        d = {"options": self.options, "worn": self.worn, "settings": self.settings,
             "colors": self.colors, "sliders": self.sliders}
        if self.copies is not None:
            d["copies"] = self.copies
        if self.alphas:
            d["alphas"] = self.alphas
        return d

    def to_json(self):
        return json.dumps(self.to_dict())

    @staticmethod
    def from_dict(d):
        return Character(d.get("options"), d.get("worn"), d.get("settings"), d.get("colors"),
                         d.get("sliders"), d.get("copies"), d.get("alphas"))

    def copy(self):
        return Character.from_dict(json.loads(self.to_json()))


class Engine(object):
    def __init__(self, pack_path, lib_path=None):
        self._lib = ctypes.CDLL(lib_path or os.path.join(_HERE, _lib_name()))
        L = self._lib
        u8p = ctypes.POINTER(ctypes.c_uint8)
        szp = ctypes.POINTER(ctypes.c_size_t)
        L.uki_load.argtypes = [ctypes.c_char_p, ctypes.c_size_t]
        L.uki_load.restype = ctypes.c_void_p
        L.uki_unload.argtypes = [ctypes.c_void_p]
        L.uki_info.argtypes = [ctypes.c_void_p, szp]
        L.uki_info.restype = u8p
        L.uki_render_png.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_float, szp]
        L.uki_render_png.restype = u8p
        L.uki_render_png_with.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_render_png_with.restype = u8p
        L.uki_render_rgba.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_render_rgba.restype = u8p
        L.uki_render_layers.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_render_layers.restype = u8p
        L.uki_render_svg.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_render_svg.restype = u8p
        L.uki_import_code.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_import_code.restype = u8p
        L.uki_export_code.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_export_code.restype = u8p
        L.uki_last_error.argtypes = [szp]
        L.uki_last_error.restype = u8p
        L.uki_free_bytes.argtypes = [u8p, ctypes.c_size_t]
        with open(pack_path, "rb") as f:
            data = f.read()
        self._h = L.uki_load(data, len(data))
        if not self._h:
            raise RuntimeError("UKi: cannot load pack: " + self._error())
        self.info = json.loads(self._call(L.uki_info, self._h).decode("utf-8"))

    def _call(self, fn, *args):
        """Calls a library function returning (bytes pointer, length out-parameter); copies and frees the bytes.
        Safe to use from several threads at once (the length lives in this call)."""
        n = ctypes.c_size_t(0)
        ptr = fn(*(args + (ctypes.byref(n),)))
        if not ptr:
            return None
        data = ctypes.string_at(ptr, n.value)
        self._lib.uki_free_bytes(ptr, n.value)
        return data

    def _error(self):
        return (self._call(self._lib.uki_last_error) or b"").decode("utf-8", "replace")

    def tab(self, name):
        """A tab's description from the pack (options count, colour slots, settings), or None."""
        for t in self.info["tabs"]:
            if t["name"] == name:
                return t
        return None

    def slider(self, name):
        for s in self.info["sliders"]:
            if s["name"] == name:
                return s
        return None

    def import_code(self, code):
        """A Kisekae character code (KKL's latest format) as a Character. One character only: a whole-scene code
        is read when exactly one character slot is filled (KisekaeImporter's form); the scene part is ignored."""
        b = code.encode("utf-8")
        out = self._call(self._lib.uki_import_code, self._h, b, len(b))
        if out is None:
            raise ValueError("UKi: cannot read the code: " + self._error())
        return Character.from_dict(json.loads(out.decode("utf-8")))

    def export_code(self, character):
        """The character (a Character or a dict of the same shape) as a Kisekae code (KKL's latest format).
        Custom items have no code form and are left out."""
        js = (character.to_json() if isinstance(character, Character) else json.dumps(character)).encode("utf-8")
        out = self._call(self._lib.uki_export_code, self._h, js, len(js))
        if out is None:
            raise ValueError("UKi: cannot write the code: " + self._error())
        return out.decode("utf-8")

    @staticmethod
    def _options(scale, padding, focus, hide, hide_nodes, canvas, alpha, see_through=None):
        opts = {"scale": scale, "padding": padding}
        if see_through:
            opts["see_through"] = dict(see_through)
        if focus:
            opts["focus"] = focus
        if hide:
            opts["hide"] = list(hide)
        if hide_nodes:
            opts["hide_nodes"] = list(hide_nodes)
        if canvas:
            opts["canvas"] = canvas
        if alpha:
            opts["alpha"] = dict(alpha)
        return opts

    def render_svg(self, character, scale=0.5, focus=None, hide=None, padding=4, hide_nodes=None, canvas=None, alpha=None, layers=None):
        """The picture as SVG text (vector paths, sharp at any zoom). Options, size and anchor as render_png.
        layers: True (the pack's list) or a list of tabs: one <g data-layer data-owner data-under> per layer, as
        render_layers; data-under groups are written hidden."""
        js = (character.to_json() if isinstance(character, Character) else json.dumps(character)).encode("utf-8")
        opts = self._options(scale, padding, focus, hide, hide_nodes, canvas, alpha)
        if layers is not None:
            opts["layers"] = layers if layers is True else list(layers)
        o = json.dumps(opts).encode("utf-8")
        out = self._call(self._lib.uki_render_svg, self._h, js, len(js), o, len(o))
        if out is None:
            raise RuntimeError("UKi: SVG render failed: " + self._error())
        return out.decode("utf-8")

    def render_layers(self, character, scale=0.5, focus=None, hide=None, padding=4, hide_nodes=None, canvas=None, alpha=None, layers=None, pixels="png"):
        """The picture as layers, bottom first, all in one width x height frame: {"width", "height", "origin": [x, y],
        "layers": [{"z", "owner", "under", "blend", "x", "y", "width", "height", "png"}]}. png is the layer's cropped
        picture (bytes), drawn at (x, y). owner: the tab whose pieces these are, "<family>:<n>" for the n-th accessory
        copy of a family (from 0), None = body. blend: None or "multiply" / "screen". under: not None for pieces those
        items hide while worn (a bare foot under a sock): not part of the normal picture, draw them only when one of
        those items is see-through or torn. Drawing every layer without `under` in order gives the normal picture.
        layers: the tabs and accessory families that get their own layers; None = the pack's list (clothing and held
        items). pixels="rgba": each layer gets "rgba" (raw straight-alpha RGBA8 bytes, width x height) instead of
        "png": no PNG packing, much faster for per-frame redraws. Other options as render_png (focus and canvas work
        too)."""
        js = (character.to_json() if isinstance(character, Character) else json.dumps(character)).encode("utf-8")
        opts = self._options(scale, padding, focus, hide, hide_nodes, canvas, alpha)
        if layers is not None:
            opts["layers"] = list(layers)
        if pixels == "rgba":
            opts["pixels"] = "rgba"
        o = json.dumps(opts).encode("utf-8")
        out = self._call(self._lib.uki_render_layers, self._h, js, len(js), o, len(o))
        if out is None:
            raise RuntimeError("UKi: layer render failed: " + self._error())
        r = json.loads(out.decode("utf-8"))
        for l in r["layers"]:
            for k in ("png", "rgba"):
                if k in l:
                    l[k] = base64.b64decode(l[k])
        return r

    def render_rgba(self, character, scale=0.5, focus=None, hide=None, padding=4, hide_nodes=None, canvas=None, alpha=None, see_through=None):
        """(width, height, bytes): raw straight-alpha RGBA8 pixels, rows top to bottom. Options as render_png; no PNG
        packing, so faster for per-frame redraws."""
        js = (character.to_json() if isinstance(character, Character) else json.dumps(character)).encode("utf-8")
        o = json.dumps(self._options(scale, padding, focus, hide, hide_nodes, canvas, alpha)).encode("utf-8")
        o = json.dumps(self._options(scale, padding, focus, hide, hide_nodes, canvas, alpha, see_through)).encode("utf-8")
        out = self._call(self._lib.uki_render_rgba, self._h, js, len(js), o, len(o))
        if out is None:
            raise RuntimeError("UKi: render failed: " + self._error())
        return int.from_bytes(out[0:4], "little"), int.from_bytes(out[4:8], "little"), out[8:]

    def render_png(self, character, scale=0.5, focus=None, hide=None, padding=4, hide_nodes=None, canvas=None, alpha=None, see_through=None):
        """PNG bytes of the character (a Character or a dict of the same shape).
        focus: {"node": rig path, "size": art px, "dx": 0, "dy": 0} renders only a square around that node.
        hide: tabs taken off for this picture only (the character is unchanged).
        hide_nodes: rig pieces left out of this picture by path (e.g. a faceless mannequin).
        canvas: {"width", "height", "x", "y"}: a fixed picture with her anchor at (x, y) (steady sprites).
        alpha: {rig path: 0..1}: opacity per piece for this picture only (e.g. a see-through sleeve).
        see_through: {tab or "Family:n": 0..1}: whole items see-through, showing what they hide (at most 4)."""
        js = (character.to_json() if isinstance(character, Character) else json.dumps(character)).encode("utf-8")
        o = json.dumps(self._options(scale, padding, focus, hide, hide_nodes, canvas, alpha)).encode("utf-8")
        o = json.dumps(self._options(scale, padding, focus, hide, hide_nodes, canvas, alpha, see_through)).encode("utf-8")
        png = self._call(self._lib.uki_render_png_with, self._h, js, len(js), o, len(o))
        if png is None:
            raise RuntimeError("UKi: render failed: " + self._error())
        return png

    def close(self):
        if self._h:
            self._lib.uki_unload(self._h)
            self._h = None

    def __del__(self):
        try:
            self.close()
        except Exception:
            pass

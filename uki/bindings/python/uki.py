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

    def __init__(self, options=None, worn=None, settings=None, colors=None, sliders=None, copies=None, alphas=None, effects=None, patterns=None, more=None):
        self.options = dict(options or {})
        self.worn = dict(worn or {})
        self.settings = dict(settings or {})
        self.colors = dict(colors or {})
        self.sliders = dict(sliders or {})
        self.copies = None if copies is None else list(copies)
        # opacity per rig piece by path, 0..1 (like KKL's per-part alpha)
        self.alphas = dict(alphas or {})
        # effects shown: [{"effect": "kk:tears", "frame": 4, "place": "Hand"}, ...] (README "Effects")
        self.effects = list(effects or [])
        # pattern layers (README "Patterns")
        self.patterns = list(patterns or [])
        # what else a character's JSON holds (tan_lines, paint, part_colors...), kept as it is
        self.more = dict(more or {})

    def to_dict(self):
        d = dict(self.more)
        d.update({"options": self.options, "worn": self.worn, "settings": self.settings,
                  "colors": self.colors, "sliders": self.sliders})
        if self.copies is not None:
            d["copies"] = self.copies
        if self.alphas:
            d["alphas"] = self.alphas
        if self.effects:
            d["effects"] = self.effects
        if self.patterns:
            d["patterns"] = self.patterns
        return d

    def to_json(self):
        return json.dumps(self.to_dict())

    @staticmethod
    def from_dict(d):
        known = ("options", "worn", "settings", "colors", "sliders", "copies", "alphas", "effects", "patterns")
        return Character(*[d.get(k) for k in known], more={k: v for k, v in d.items() if k not in known})

    def copy(self):
        return Character.from_dict(json.loads(self.to_json()))


class Engine(object):
    def __init__(self, pack_path, lib_path=None, builtin_addons=True):
        """Load a pack; the built-in add-ons (UKiAddons: preset patterns) are stacked on unless builtin_addons=False."""
        self._lib = ctypes.CDLL(lib_path or os.path.join(_HERE, _lib_name()))
        L = self._lib
        u8p = ctypes.POINTER(ctypes.c_uint8)
        szp = ctypes.POINTER(ctypes.c_size_t)
        L.uki_load.argtypes = [ctypes.c_char_p, ctypes.c_size_t]
        L.uki_load.restype = ctypes.c_void_p
        L.uki_load_bare.argtypes = [ctypes.c_char_p, ctypes.c_size_t]
        L.uki_load_bare.restype = ctypes.c_void_p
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
        L.uki_draw_list.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_draw_list.restype = u8p
        L.uki_layer_draw_lists.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_layer_draw_lists.restype = u8p
        L.uki_path_mesh.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_float, ctypes.c_bool, ctypes.c_float, szp]
        L.uki_path_mesh.restype = u8p
        L.uki_bitmap.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint32, szp]
        L.uki_bitmap.restype = u8p
        L.uki_add_items.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_add_items.restype = u8p
        L.uki_add_packs.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_add_packs.restype = u8p
        L.uki_add_packs_folder.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_add_packs_folder.restype = u8p
        L.uki_add_pattern.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_add_pattern.restype = u8p
        L.uki_import_code.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_import_code.restype = u8p
        L.uki_export_code.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_export_code.restype = u8p
        one = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t]
        two = one + [ctypes.c_char_p, ctypes.c_size_t]
        for name, args in (("uki_outfit", one), ("uki_open", one), ("uki_save", two), ("uki_tag_png", two), ("uki_wear", two + [ctypes.c_int32])):
            getattr(L, name).argtypes = args + [szp]
            getattr(L, name).restype = u8p
        L.uki_last_error.argtypes = [szp]
        L.uki_last_error.restype = u8p
        L.uki_free_bytes.argtypes = [u8p, ctypes.c_size_t]
        with open(pack_path, "rb") as f:
            data = f.read()
        self._h = (L.uki_load if builtin_addons else L.uki_load_bare)(data, len(data))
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

    def add_items_folder(self, folder):
        """Add the custom items of a loose folder (items.json + SVG art; see ITEM_FORMAT.md) to the loaded pack. Each
        becomes a new option of its tab. Returns [{"id", "label", "tab", "option"}]; self.info is updated."""
        import os
        with open(os.path.join(folder, "items.json"), encoding="utf-8") as f:
            items = json.load(f)
        files = {}
        for it in items["items"]:
            path = os.path.join(folder, it["art"])
            if it["art"].lower().endswith(".png"):
                import base64
                with open(path, "rb") as f:
                    files[it["art"]] = "data:image/png;base64," + base64.b64encode(f.read()).decode("ascii")
            else:
                with open(path, encoding="utf-8") as f:
                    files[it["art"]] = f.read()
        return self.add_items({"items": items, "files": files})

    def add_items(self, bundle):
        """Like add_items_folder, from memory: {"items": <items.json>, "files": {"<art>": "<svg text>"}} (a PNG as
        "data:image/png;base64,...")."""
        b = json.dumps(bundle).encode("utf-8")
        out = self._call(self._lib.uki_add_items, self._h, b, len(b))
        if out is None:
            raise ValueError("UKi: cannot add the items: " + self._error())
        self.info = json.loads(self._call(self._lib.uki_info, self._h).decode("utf-8"))
        return json.loads(out.decode("utf-8"))

    def add_packs_folder(self, folder):
        """Stack every add-on pack of a packs folder onto the loaded pack (packed .ukpack add-ons, folders with a
        pack.json, its load-order.txt; see PACKS.md). Returns the report {"loaded", "skipped", "conflicts", "errors",
        "items"}; self.info is updated. A character's option may then be an item's name ("pack.id:item")."""
        return self._stack(self._lib.uki_add_packs_folder, str(folder))

    def add_packs(self, packs, order=None):
        """Like add_packs_folder, from memory: packs = [{"pack": <pack.json>, "files": {"<name>": "<text or data
        URL>"}} or {"packed": "<base64>"}, ...]; order = pack ids (as load-order.txt)."""
        return self._stack(self._lib.uki_add_packs, json.dumps({"packs": packs, "order": order}))

    def add_pattern(self, id, path=None, data=None, file=None, width=0, height=0, label=""):
        """A pattern tile from an SVG or PNG, no add-on pack needed: path = a file on disk, or data = its bytes / SVG
        text with file = a name saying SVG or PNG ("dots.svg"). Characters then use it: "patterns": [{"tab": "Skirt",
        "slot": 0, "pattern": id, "scale": 1, "angle": 0, "x": 0, "y": 0}]. Pieces with ids color0_0 / color1_0 /
        color2_0 take the item's colours. width / height (the repeat cell) default to the file's own size.
        Returns {"id", "width", "height"}; self.info is updated."""
        req = {"id": id, "label": label, "width": width, "height": height}
        if path is not None:
            req["path"] = str(path)
        else:
            name = file or "tile.svg"
            if isinstance(data, (bytes, bytearray)) and name.lower().endswith(".png"):
                data = "data:image/png;base64," + base64.b64encode(bytes(data)).decode("ascii")
            elif isinstance(data, (bytes, bytearray)):
                data = bytes(data).decode("utf-8")
            req["file"], req["data"] = name, data
        return self._stack(self._lib.uki_add_pattern, json.dumps(req))

    def _stack(self, fn, arg):
        b = arg.encode("utf-8")
        out = self._call(fn, self._h, b, len(b))
        if out is None:
            raise ValueError("UKi: cannot add: " + self._error())
        self.info = json.loads(self._call(self._lib.uki_info, self._h).decode("utf-8"))
        return json.loads(out.decode("utf-8"))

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
    def _json(data):
        return (data.to_json() if isinstance(data, Character) else json.dumps(data)).encode("utf-8")

    def _with(self, fn, what, *args):
        out = self._call(fn, self._h, *args)
        if out is None:
            raise ValueError("UKi: " + what + ": " + self._error())
        return out

    def outfit(self, character):
        """The outfit of a character: clothes, accessories, ears, horns, tail, wings, held items and their patterns, as a dict of the
        same shape with "kind": "outfit". README "Saving characters and outfits"."""
        js = self._json(character)
        return json.loads(self._with(self._lib.uki_outfit, "no outfit", js, len(js)).decode("utf-8"))

    def wear(self, character, outfit, add=False):
        """The character in an outfit (or in another character's), as a new Character. add=False: its clothes come off
        first, it wears exactly the outfit; add=True: the outfit's items go on in place of the same items, the rest
        stays."""
        js, o = self._json(character), self._json(outfit)
        out = self._with(self._lib.uki_wear, "cannot put the outfit on", js, len(js), o, len(o), 1 if add else 0)
        return Character.from_dict(json.loads(out.decode("utf-8")))

    def save(self, data, format="png", scale=0.5, focus=None, hide=None, padding=4, hide_nodes=None, canvas=None, alpha=None, see_through=None):
        """A character or outfit as file bytes: a PNG picture with the data inside (an outfit on a gray mannequin; options
        as render_png), or format="json". open() reads both."""
        opts = self._options(scale, padding, focus, hide, hide_nodes, canvas, alpha, see_through)
        opts["format"] = format
        js, o = self._json(data), json.dumps(opts).encode("utf-8")
        return self._with(self._lib.uki_save, "cannot save", js, len(js), o, len(o))

    def tag_png(self, png, data):
        """Your own PNG bytes with a character or outfit put inside, for open()."""
        js = self._json(data)
        return self._with(self._lib.uki_tag_png, "cannot save", bytes(png), len(png), js, len(js))

    def open(self, file):
        """A saved file (its bytes, or a path): {"kind": "character" or "outfit", "data": a Character or an outfit's
        dict, "missing": {"packs": [{"id", "label"}], "items": [name]}}. "missing" is what the loaded packs do not have;
        the data works without them, those items are not drawn. ValueError for any other file, an ordinary picture too."""
        if not isinstance(file, (bytes, bytearray)):
            with open(file, "rb") as f:
                file = f.read()
        out = json.loads(self._with(self._lib.uki_open, "cannot open the file", bytes(file), len(file)).decode("utf-8"))
        if out["kind"] == "character":
            out["data"] = Character.from_dict(out["data"])
        return out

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

    def render_svg(self, character, scale=0.5, focus=None, hide=None, padding=4, hide_nodes=None, canvas=None, alpha=None, layers=None, seam_fix=None):
        """The picture as SVG text (vector paths, sharp at any zoom). Options, size and anchor as render_png.
        layers: True (the pack's list) or a list of tabs: one <g data-layer data-owner data-under> per layer, as
        render_layers; data-under groups are written hidden.
        seam_fix: no lines in browsers where clothes meet; None = on, with layers off (its patches show when you fade
        a layer yourself)."""
        js = (character.to_json() if isinstance(character, Character) else json.dumps(character)).encode("utf-8")
        opts = self._options(scale, padding, focus, hide, hide_nodes, canvas, alpha)
        if layers is not None:
            opts["layers"] = layers if layers is True else list(layers)
        if seam_fix is not None:
            opts["seam_fix"] = bool(seam_fix)
        o = json.dumps(opts).encode("utf-8")
        out = self._call(self._lib.uki_render_svg, self._h, js, len(js), o, len(o))
        if out is None:
            raise RuntimeError("UKi: SVG render failed: " + self._error())
        return out.decode("utf-8")

    def draw_list(self, character, scale=0.5, focus=None, hide=None, padding=4, hide_nodes=None, canvas=None, alpha=None):
        """The picture as drawing commands for a game's own graphics card: {"width", "height", "origin", "cmds": [...]}
        (each command fills or strokes a pack path [shape, path] with a transform to output pixels and a final colour,
        or opens / closes a clip or a blend layer). Turn each path into triangles once with path_mesh. Options as
        render_png. Format: uki-ffi drawlist.rs."""
        js = (character.to_json() if isinstance(character, Character) else json.dumps(character)).encode("utf-8")
        o = json.dumps(self._options(scale, padding, focus, hide, hide_nodes, canvas, alpha)).encode("utf-8")
        out = self._call(self._lib.uki_draw_list, self._h, js, len(js), o, len(o))
        if out is None:
            raise RuntimeError("UKi: draw list failed: " + self._error())
        return json.loads(out.decode("utf-8"))

    def layer_draw_lists(self, character, scale=0.5, focus=None, hide=None, padding=4, hide_nodes=None, canvas=None, alpha=None, layers=None):
        """The picture's layers as draw lists: {"width", "height", "origin", "layers": [{"owner", "under", "blend",
        "cmds"}]} (owners as render_layers, commands as draw_list). A see-through picture: the weighted sum of the
        pictures with and without each see-through item (uki-ffi layer_draw_lists_json)."""
        js = (character.to_json() if isinstance(character, Character) else json.dumps(character)).encode("utf-8")
        opts = self._options(scale, padding, focus, hide, hide_nodes, canvas, alpha)
        if layers is not None:
            opts["layers"] = list(layers)
        o = json.dumps(opts).encode("utf-8")
        out = self._call(self._lib.uki_layer_draw_lists, self._h, js, len(js), o, len(o))
        if out is None:
            raise RuntimeError("UKi: layer draw lists failed: " + self._error())
        return json.loads(out.decode("utf-8"))

    def path_mesh(self, shape, path, stroke_width=0.0, round=True, tolerance=0.0):
        """One pack path as triangles in path space: {"vertices": [x, y, ...], "indices": [...]}; its fill (even-odd)
        when stroke_width is 0, else its stroke of that width in path units. tolerance 0 = 0.05."""
        out = self._call(self._lib.uki_path_mesh, self._h, shape, path, stroke_width, round, tolerance)
        if out is None:
            raise RuntimeError("UKi: path mesh failed: " + self._error())
        return json.loads(out.decode("utf-8"))

    def bitmap(self, shape, image):
        """(width, height, bytes): a pack bitmap a draw list's image paint names, straight RGBA8, rows top to bottom."""
        out = self._call(self._lib.uki_bitmap, self._h, shape, image)
        if out is None:
            raise RuntimeError("UKi: bitmap failed: " + self._error())
        return int.from_bytes(out[0:4], "little"), int.from_bytes(out[4:8], "little"), out[8:]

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


class Gpu(object):
    """The graphics card path (desktop): the same pictures as Engine.render_rgba, drawn on the card.
    Gpu.open(engine) gives None when there is no usable card (use the CPU calls then). One thread at a time."""

    @staticmethod
    def open(engine):
        L = engine._lib
        u8p = ctypes.POINTER(ctypes.c_uint8)
        szp = ctypes.POINTER(ctypes.c_size_t)
        vp = ctypes.c_void_p
        L.uki_gpu_new.argtypes = []
        L.uki_gpu_new.restype = vp
        L.uki_gpu_free.argtypes = [vp]
        L.uki_gpu_info.argtypes = [vp, szp]
        L.uki_gpu_info.restype = u8p
        L.uki_gpu_render_rgba.argtypes = [vp, vp, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_gpu_render_rgba.restype = u8p
        L.uki_gpu_layers.argtypes = [vp, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_char_p, ctypes.c_size_t]
        L.uki_gpu_layers.restype = vp
        L.uki_gpu_layers_owners.argtypes = [vp, vp, szp]
        L.uki_gpu_layers_owners.restype = u8p
        L.uki_gpu_layers_free.argtypes = [vp]
        L.uki_gpu_mix.argtypes = [vp, vp, vp, ctypes.c_char_p, ctypes.c_size_t, szp]
        L.uki_gpu_mix.restype = u8p
        h = L.uki_gpu_new()
        return Gpu(engine, h) if h else None

    def __init__(self, engine, handle):
        self._e = engine
        self._h = handle
        self.info = json.loads(engine._call(engine._lib.uki_gpu_info, handle).decode("utf-8"))

    @staticmethod
    def _split(out):
        return int.from_bytes(out[0:4], "little"), int.from_bytes(out[4:8], "little"), out[8:]

    def render_rgba(self, character, scale=0.5, focus=None, hide=None, padding=4, hide_nodes=None, canvas=None, alpha=None, see_through=None):
        """Engine.render_rgba drawn on the card: (width, height, straight RGBA8 bytes)."""
        e = self._e
        js = (character.to_json() if isinstance(character, Character) else json.dumps(character)).encode("utf-8")
        o = json.dumps(e._options(scale, padding, focus, hide, hide_nodes, canvas, alpha, see_through)).encode("utf-8")
        out = e._call(e._lib.uki_gpu_render_rgba, self._h, e._h, js, len(js), o, len(o))
        if out is None:
            raise RuntimeError("UKi: GPU render failed: " + e._error())
        return self._split(out)

    def layers(self, character, scale=0.5, focus=None, hide=None, padding=4, hide_nodes=None, canvas=None, alpha=None, layers=None):
        """Build a character's layers once; GpuLayers.mix redraws them with other item opacities on the card."""
        e = self._e
        js = (character.to_json() if isinstance(character, Character) else json.dumps(character)).encode("utf-8")
        opts = e._options(scale, padding, focus, hide, hide_nodes, canvas, alpha)
        if layers is not None:
            opts["layers"] = list(layers)
        o = json.dumps(opts).encode("utf-8")
        h = e._lib.uki_gpu_layers(e._h, js, len(js), o, len(o))
        if not h:
            raise RuntimeError("UKi: layers failed: " + e._error())
        return GpuLayers(self, h)

    def close(self):
        if self._h:
            self._e._lib.uki_gpu_free(self._h)
            self._h = None

    def __del__(self):
        try:
            self.close()
        except Exception:
            pass


class GpuLayers(object):
    """A character's layers; mix({"Tab" or "family:n": 0..1}) draws them on the card (0 = off, between =
    see-through, missing = 1). owners: the keys mix takes."""

    def __init__(self, gpu, handle):
        self._g = gpu
        self._h = handle
        e = gpu._e
        self.owners = json.loads(e._call(e._lib.uki_gpu_layers_owners, e._h, handle).decode("utf-8"))

    def mix(self, opacity=None):
        """(width, height, straight RGBA8 bytes) of the layers' whole frame."""
        e = self._g._e
        a = json.dumps(dict(opacity or {})).encode("utf-8")
        out = e._call(e._lib.uki_gpu_mix, self._g._h, e._h, self._h, a, len(a))
        if out is None:
            raise RuntimeError("UKi: GPU mix failed: " + e._error())
        return Gpu._split(out)

    def close(self):
        if self._h:
            self._g._e._lib.uki_gpu_layers_free(self._h)
            self._h = None

    def __del__(self):
        try:
            self.close()
        except Exception:
            pass

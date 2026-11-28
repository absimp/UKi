"""Mall Day game rules over UKi (the same rules exist in JS for Twine and C# for Godot).

The girl is a plain UKi character dict. A rack is a group of tabs (or one accessory family, or a list of pose
presets) the player picks an option from; its catalogue photos are UKi renders of each option on a faceless
mannequin (or on the girl herself), cropped to the rack's view. Animations are the game's: it samples slider
keys over time and asks UKi for one picture per frame.
"""
import copy
import json


class Mall(object):
    def __init__(self, engine, data):
        self.engine = engine
        self.data = data
        self.places = dict((p["id"], p) for p in data["places"])
        self.families = dict((a["name"], a) for a in engine.info["accessories"])

    # ---- the girl ----
    def new_girl(self):
        return {"options": {}, "worn": {}, "settings": {}, "colors": {}, "sliders": {},
                "copies": copy.deepcopy(self.engine.info["default_copies"])}

    def palette(self, rack):
        p = rack.get("palette")
        return self.data["palettes"].get(p, []) if isinstance(p, str) else (p or [])

    def color_rows(self, rack):
        """Colour slots a swatch row is shown for: a dye paints its slots together (one row); an item gets one
        row per colour slot it has (main, second, third)."""
        if not self.palette(rack):
            return []
        if rack.get("dye"):
            return [None]
        if "family" in rack:
            return [0]
        return list(range(max(1, self.engine.tab(rack["tabs"][0])["slots"])))

    def count(self, rack):
        if "presets" in rack:
            return len(rack["presets"])
        if "family" in rack:
            return self.families[rack["family"]]["count"] + 1  # 0 = none
        return self.engine.tab(rack["tabs"][0])["count"]

    def current(self, girl, rack):
        if "presets" in rack:
            for i, p in enumerate(rack["presets"]):
                if all(girl["sliders"].get(k, self.engine.slider(k)["default"]) == v for k, v in p.get("sliders", {}).items()):
                    return i
            return -1
        if "family" in rack:
            for c in girl["copies"]:
                if c["family"] == rack["family"]:
                    return c["option"] + 1
            return 0
        t = rack["tabs"][0]
        return girl["options"].get(t, self.engine.tab(t)["default"])

    def worn(self, girl, rack):
        if "presets" in rack:
            return True
        if "family" in rack:
            return self.current(girl, rack) > 0
        t = rack["tabs"][0]
        if t in girl["worn"]:
            return girl["worn"][t]
        if t in girl["options"]:
            return girl["options"][t] != self.engine.tab(t)["default"]
        return self.engine.tab(t)["worn"]

    def apply(self, girl, rack, i):
        """Wear option i of the rack (for an accessory family: 0 = none)."""
        if "presets" in rack:
            p = rack["presets"][i]
            girl["sliders"].update(p.get("sliders", {}))
            girl["options"].update(p.get("options", {}))
            return
        if "family" in rack:
            fam = rack["family"]
            old = [c for c in girl["copies"] if c["family"] == fam]
            girl["copies"] = [c for c in girl["copies"] if c["family"] != fam]
            if i > 0:
                if old:
                    c = copy.deepcopy(old[0])
                else:
                    seed = [c for c in self.engine.info["default_copies"] if c["family"] == fam]
                    f = self.families[fam]
                    c = copy.deepcopy(seed[0]) if seed else {"family": fam, "attach": f["default_attach"],
                                                              "depth": f["default_depth"], "sides": 0,
                                                              "sliders": {}, "colors": [None, None, None]}
                c["option"] = i - 1
                girl["copies"].append(c)
            return
        for t in rack["tabs"] + rack.get("with", []):
            girl["worn"][t] = True
        for t, o in rack.get("set", {}).items():  # options the rack needs (boot height needs a boot)
            girl["options"][t] = o
            girl["worn"][t] = True
        for t in rack["tabs"]:
            girl["options"][t] = i

    def toggle(self, girl, rack):
        if "family" in rack:
            self.apply(girl, rack, 0 if self.worn(girl, rack) else 1)
            return
        w = not self.worn(girl, rack)
        for t in rack["tabs"]:
            girl["worn"][t] = w

    def slot_colors(self, girl, rack, slot):
        k = rack.get("slots", [0])[0] if slot is None else slot
        out = [(girl["colors"].get(t) or [None, None, None])[k] for t in rack.get("tabs", [])]
        fams = rack.get("families", []) + ([rack["family"]] if "family" in rack else [])
        out += [(c.get("colors") or [None, None, None])[k] for c in girl["copies"] if c["family"] in fams]
        return out

    def alpha_of(self, girl, rack, slot):
        """Opacity (0..255) of a rack's colour slot: the AA of an RRGGBBAA colour, 255 when solid or unset."""
        h = next((x for x in self.slot_colors(girl, rack, slot) if x), None)
        return int(h[6:], 16) if h and len(h) == 8 else 255

    def set_alpha(self, girl, rack, slot, a):
        """Make a colour slot see-through, keeping its colour (the rack's first swatch when none is picked)."""
        base = next((x for x in self.slot_colors(girl, rack, slot) if x), None) or (self.palette(rack) or [None])[0]
        if base:
            self.paint(girl, rack, base[:6], slot, a)

    @staticmethod
    def see_through(girl):
        """The items (tabs and "<family>:<n>" copies) wearing a see-through colour."""
        clear = lambda cs: any(h and len(h) == 8 and h[6:].upper() != "FF" for h in (cs or []))
        s = set(t for t, cs in girl["colors"].items() if clear(cs))
        n = {}
        for c in girl["copies"]:
            n[c["family"]] = n.get(c["family"], -1) + 1
            if clear(c.get("colors")):
                s.add("%s:%d" % (c["family"], n[c["family"]]))
        return s

    def paint(self, girl, rack, hex, slot=None, alpha=None):
        """Colour one slot of the rack's tabs (slot None: a dye's own slots, e.g. hair main + tips). Keeps the
        slot's opacity unless `alpha` (0..255) is given."""
        a = self.alpha_of(girl, rack, slot) if alpha is None else alpha
        hex = hex[:6] + ("%02X" % a if a < 255 else "")
        slots = rack.get("slots", [0]) if slot is None else [slot]
        for t in rack.get("tabs", []):
            c = list(girl["colors"].get(t) or [None, None, None])
            # a dye may paint fewer slots on some tabs (the fringe's second slot is its outline)
            for k in (rack.get("tab_slots", {}).get(t, slots) if slot is None else slots):
                c[k] = hex
            girl["colors"][t] = c
            if "wear_option" in rack and not girl["worn"].get(t):
                girl["options"][t] = rack["wear_option"]
            if not rack.get("dye") or "wear_option" in rack:
                girl["worn"][t] = True
        fams = rack.get("families", []) + ([rack["family"]] if "family" in rack else [])
        for c in girl["copies"]:
            if c["family"] in fams:
                cols = list(c.get("colors") or [None, None, None])
                for k in slots:
                    cols[k] = hex
                c["colors"] = cols

    def take_pill(self, girl, pill):
        if "tab" in pill:
            t = self.engine.tab(pill["tab"])
            o = girl["options"].get(pill["tab"], t["default"]) + pill["step"]
            girl["options"][pill["tab"]] = max(0, min(t["count"] - 1, o))
            return
        s = self.engine.slider(pill["slider"])
        v = girl["sliders"].get(pill["slider"], s["default"]) + pill["step"]
        girl["sliders"][pill["slider"]] = max(0, min(s["range"], v))

    # ---- animation: the game samples keys over time; UKi draws single frames ----
    def pose_at(self, girl, move, t, blink=None):
        """The girl at time t (seconds) of a move (keys of slider values, linear between keys, looping), with
        blinking (`blink` = the scenario's blink settings) on top."""
        g = json.loads(json.dumps(girl))
        if move:
            keys = move["keys"]
            t0 = t % move["length"]
            for (ta, a), (tb, b) in zip(keys, keys[1:]):
                if ta <= t0 <= tb:
                    f = 0.0 if tb == ta else (t0 - ta) / float(tb - ta)
                    for k in a:
                        g["sliders"][k] = int(round(a[k] + (b.get(k, a[k]) - a[k]) * f))
                    break
        if blink:
            ph = (t % blink["every"]) - (blink["every"] - blink["length"])  # blink at the end of the cycle
            if ph >= 0:
                f = 1.0 - abs(ph / blink["length"] * 2.0 - 1.0)  # 0 -> 1 -> 0
                v = int(round(blink["open"] + (blink["closed"] - blink["open"]) * f))
                for s in blink["slider"]:
                    g["sliders"][s] = v
        return g

    def loop_length(self, move, blink):
        """Seconds of one loop holding whole move cycles and a whole blink cycle."""
        m = move["length"] if move else 0
        if not blink:
            return m or 1.0
        if not m:
            return blink["every"]
        n = 1
        while n * m < blink["every"] - 1e-6:
            n += 1
        return n * m

    # ---- pictures ----
    def hidden(self, place, undressed):
        u = place.get("undress") if place else None
        return u["tabs"] if (u and undressed) else []

    def sprite(self, girl, place=None, undressed=False):
        """The girl's sprite: the scenario's scale, on a fixed canvas with her feet at a fixed point, so she
        stays put while poses and pills change her outline."""
        sp = self.data["sprite"]
        return self.engine.render_png(girl, sp["scale"], hide=self.hidden(place, undressed), canvas=sp["canvas"])

    def sprite_layers(self, girl, place=None, undressed=False):
        """The sprite as layers: (width, height, [(x, y, png), ...] bottom first). Layers of pieces an item hides
        (`under`) are kept only while one of those items wears a see-through colour, so it shows what it covers."""
        sp = self.data["sprite"]
        r = self.engine.render_layers(girl, sp["scale"], hide=self.hidden(place, undressed), canvas=sp["canvas"])
        clear = self.see_through(girl)
        keep = [(l["x"], l["y"], l["png"]) for l in r["layers"] if not l["under"] or clear.intersection(l["under"])]
        return r["width"], r["height"], keep

    def mannequin(self, girl=None, with_tabs=()):
        """A faceless wooden figure wearing nothing but `with_tabs` copied from the girl (the item a sleeve or
        length belongs to)."""
        m = self.data["mannequin"]
        g = {"options": dict(m["options"]), "worn": {}, "settings": {}, "colors": json.loads(json.dumps(m["colors"])),
             "sliders": {}, "copies": []}
        for t in self.engine.info["tabs"]:
            if t["switch"]:
                g["worn"][t["name"]] = t["name"] in m["wear"]
        for t in with_tabs:
            g["worn"][t] = True
            if girl:
                if t in girl["options"]:
                    g["options"][t] = girl["options"][t]
                if t in girl["colors"]:
                    g["colors"][t] = girl["colors"][t]
        return g

    def photo(self, girl, place, rack, i, size=120, undressed=False):
        """Catalogue photo of option i, cropped to the rack's view, `size` px square: on the mannequin, or on
        the girl herself where the place says so (makeup, poses)."""
        view = self.data["views"][rack.get("view", "full")]
        if place.get("photos") == "girl":
            g = json.loads(json.dumps(girl))
            self.apply(g, rack, i)
            hide = self.hidden(place, undressed or rack.get("undressed"))
            return self.engine.render_png(g, size / float(view["size"]), focus=view, hide=hide, padding=0)
        g = self.mannequin(girl, rack.get("with", []))
        g["colors"].update(json.loads(json.dumps(rack.get("mannequin_colors", {}))))  # e.g. white body, wood tan
        self.apply(g, rack, i)
        m = self.data["mannequin"]
        keep = rack.get("keep_nodes", [])
        nodes = m["hide_nodes"] + [n for n in m["hair_nodes"] if n not in keep]
        return self.engine.render_png(g, size / float(view["size"]), focus=view, hide_nodes=nodes, padding=0)

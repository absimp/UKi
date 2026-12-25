"""Write REFERENCE.md: every tab, slider and accessory family of a pack, with readable names, grouped like KKL's menu.

    python -I uki/release/make_reference.py <kkl.ukpack> <uki.dll> <out REFERENCE.md>

Generated from the pack (info + menu), so it cannot go stale. Labels come from the menu; NOTES adds plain words where
a name leaves something out.
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "bindings", "python"))
import uki  # noqa: E402

pack, dll, out = sys.argv[1], sys.argv[2], sys.argv[3]
info = uki.Engine(pack, dll).info

# notes for tabs whose name leaves something out
NOTES = {
    "Jacket": "school jacket / blazer", "Sweater": "sweater / cardigan / vest layer", "Shirt": "dress shirt (collared)",
    "Undershirt": "T-shirt", "Pants": "trousers / shorts", "Bra": "bra / swimsuit top", "Mask": "mask / gag",
    "Tan": "tan lines (sun tan)", "Skin": "skin colour (colour only)", "Cheeks": "cheek shading",
    "RightIris": "iris (both eyes unless linked)", "EyeHighlight": "pupil / highlight",
    "ExpressionSituation": "scene mood preset", "EyeExpression": "special eye shapes", "Stomach": "body shape (waist)",
}
U = "undocumented"
SETTINGS = {  # field: what it does
    "layer": "which of the item's layer positions it sits in, from back (0) towards front (e.g. bangs behind or over the ears and a hat); the allowed values are listed per tab",
    "flip": "mirrors the item",
    "side": "which side the pocket / breast option is on",
    "gravity": "1: the hair swings with the head's tilt (its own drawn frames); 0: it keeps its shape",
    "turn": U,
    "outline": "outline style",
    "outlineColor": "outline colour switch",
    "piece": "bra / swimsuit, two-piece designs: 0 both pieces, 1 the top only, 2 the bottom only",
    "overHat": "animal ears over (1) or under a hat",
    "showBangs": "hat: bangs shown (1) or hidden (0); `showBackHair`, `showSidelocks`, `showHairpieces`, `showRibbons` the same",
    "open": "jacket: how far it stands open (0 closed)",
    "length": "tie length",
    "chain": "collar / choker chain variant (designs with a chain)",
    "top": "shirt / sweater / T-shirt top state (buttons, collar)",
    "bottom": "shirt / sweater / T-shirt bottom state (tucked, open)",
    "rotation": "lower pocket turn and size as one Kisekae number (0-14); `turn` and `size` replace it",
    "pattern": "shirt collar pattern",
    "palette0": "a Kisekae palette number for colour slot 0 (kept so an exported code gives it back); `palette1`, `palette2` the same",
}


def pretty(name):
    out = ""
    for i, ch in enumerate(name):
        if ch.isupper() and i and not name[i - 1].isupper() and name[i - 1] != "_":
            out += " "
        out += ch
    return out.replace("_", " ")


tabs = {t["name"]: t for t in info["tabs"]}
sliders = {s["name"]: s for s in info["sliders"]}
fams = {a["name"]: a for a in info["accessories"]}

lines = []
w = lines.append
w("# UKi reference: every tab, slider and accessory")
w("")
w("Generated from the art pack (Kisekae Local 108.1) by `make_reference.py`; `all_options.json` holds the same data")
w("for programs. Groups and names follow KKL's menu. For how to use any of it, see `GUIDE.md`.")
w("")
w("- **Tab** = one thing a character can wear or have (a skirt, a hair style). Set `options[tab]` to choose the")
w("  design (a number), `worn[tab]` to put it on or take it off (only tabs marked *can be taken off*), and")
w("  `colors[tab]` to colour it (a list of up to the listed number of `RRGGBB` / `RRGGBBAA` colours, `null` = keep).")
w("- **Slider** = a number. Set `sliders[name]`. Ranges start at 0; the default is what a fresh character has.")
w("- Left and right are the character's own sides (her right arm is on the viewer's left), as in KKL's menu labels.")
w("- **Undocumented** marks what UKi's authors have not worked out or written up. The values still work; only the")
w("  explanation is missing.")
w("- Design numbers have no names: to *see* what option 12 of a tab looks like, run `gallery.py` (see `GUIDE.md`).")
w("")
w("## Contents")
w("")
for m in info["menu"]:
    w("- [%s](#%s)" % (m["label"], m["label"].lower().replace(" & ", "--").replace(",", "").replace(" ", "-")))
w("- [Accessories (copies)](#accessories-copies)")
w("")

used_t, used_s = set(), set()
for m in info["menu"]:
    w("## %s" % m["label"])
    w("")
    items = []  # (name, label)
    for row, labels in zip(m["rows"], m["labels"]):
        for n, lab in zip(row, labels):
            if n.startswith("Link"):
                continue
            items.append((n, lab))
    trows, srows = [], []
    for n, lab in items:
        if n in tabs:
            t = tabs[n]
            used_t.add(n)
            can = "yes" if t["switch"] else "no"
            if t["switch"] and not t["worn"]:
                can += " (off by default)"
            sets = ", ".join("`%s` %s" % (s["field"], s["values"] if len(s["values"]) < 6 else "0-%d" % max(s["values"]))
                             for s in t["settings"]) or "-"
            note = NOTES.get(n, "")
            if t["part_of"]:
                note = (note + "; " if note else "") + "goes with `%s`" % t["part_of"]
            trows.append("| `%s` | %s | 0-%d (default %d) | %s | %s | %s | %s |" % (
                n, lab, t["count"] - 1, t["default"], can, t["slots"] or "-", sets, note or ""))
        if n in sliders:
            s = sliders[n]
            used_s.add(n)
            srows.append("| `%s` | %s | 0-%d | %d |" % (n, lab, s["range"], s["default"]))
    if trows:
        w("**Tabs**")
        w("")
        w("| Tab | KKL menu label | Options | Can be taken off | Colours | Settings | Notes |")
        w("|---|---|---|---|---|---|---|")
        lines.extend(trows)
        w("")
    if srows:
        w("**Sliders**")
        w("")
        w("| Slider | KKL menu label | Range | Default |")
        w("|---|---|---|---|")
        lines.extend(srows)
        w("")

# anything the menu did not place
rest_t = [n for n in tabs if n not in used_t]
rest_s = [n for n in sliders if n not in used_s]
if rest_t or rest_s:
    w("## Other")
    w("")
    if rest_t:
        w("| Tab | Options | Can be taken off | Colours | Notes |")
        w("|---|---|---|---|---|")
        for n in rest_t:
            t = tabs[n]
            w("| `%s` | 0-%d (default %d) | %s | %s | %s |" % (
                n, t["count"] - 1, t["default"], "yes" if t["switch"] else "no", t["slots"] or "-", NOTES.get(n, "")))
        w("")
    if rest_s:
        w("| Slider | Range | Default |")
        w("|---|---|---|")
        for n in rest_s:
            w("| `%s` | 0-%d | %d |" % (n, sliders[n]["range"], sliders[n]["default"]))
        w("")

w("## Settings")
w("")
w("Per-tab extras, set with `settings[tab][field]`. A tab's own list and allowed values are in the tables above.")
w("")
w("| Field | Meaning |")
w("|---|---|")
for k, v in SETTINGS.items():
    w("| `%s` | %s |" % (k, v))
w("| `style` | glasses / headphones / shirt: a design variant (how the item sits); look at the values in the gallery |")
w("| `pose`, `rightPose`, `leftPose` | tail / wings: which of the two drawn positions |")
w("")

w("## Accessories (copies)")
w("")
w("Hairpieces, ribbons, belts and marks are not tabs: a character holds a **list of copies**, as many as you like")
w("(`copies`). Leave `copies` out to get the default ones (%d). One copy:" % len(info["default_copies"]))
w("")
w("```json")
w('{ "family": "Ribbon", "option": 46, "attach": 0, "depth": 1, "sides": 1, "turn": false,')
w('  "colors": ["FF3060", null, null], "sliders": { "ScaleX": 270, "X": 30, "Y": 800 } }')
w("```")
w("")
w("| Family | What | Options | Attach points | Default attach / depth | Sliders (each copy has its own) |")
w("|---|---|---|---|---|---|")
FAMN = {"Belt": "belts", "Hairpiece": "hairpieces", "Mark": "marks (tattoos, stickers, scars)", "Ribbon": "ribbons"}
for n, a in fams.items():
    sl = ", ".join("`%s` 0-%d (%d)" % (s["name"], s["range"], s["default"]) for s in a["sliders"])
    w("| `%s` | %s | 0-%d | %s | %d / %d | %s |" % (
        n, FAMN.get(n, ""), a["count"] - 1, ", ".join(str(x) for x in a["attach"]), a["default_attach"],
        a["default_depth"], sl))
w("")
w("`attach` is the body part the copy hangs on (Kisekae's own numbers); `GUIDE.md` section 6 has the table of what")
w("each number means per family. `depth` picks the layer at that attach point.")
w("")
w("## Items that get their own layer")
w("")
w("`render_layers` splits these out by default: " + ", ".join("`%s`" % x for x in info["layer_items"]) + ".")
w("")

with open(out, "w", encoding="utf-8", newline="\n") as f:
    f.write("\n".join(lines))
print("wrote %s: %d tabs, %d sliders, %d lines" % (out, len(tabs), len(sliders), len(lines)))

r"""Contact sheet of every design of a tab, so you can see which option number is which.

    python gallery.py kkl.ukpack Skirt                 -> gallery_Skirt.html
    python gallery.py kkl.ukpack Hair Bangs Megane     -> one page per tab
    python gallery.py kkl.ukpack Skirt --color D23C3C  -> the same, painted in that colour (slot 1)
    python gallery.py kkl.ukpack Ribbon                -> accessory families too: Ribbon, Hairpiece, Belt, Mark
    python gallery.py kkl.ukpack --list                -> every tab and family name

Open the HTML file in a browser: each picture is labelled with its option number (`"options": {"Skirt": 12}`, or
for a family the copy's `"option"`: `"copies": [{"family": "Ribbon", "option": 12}]`).
The pictures are drawn on your machine from your own pack, so they hold Kisekae art: keep the pages to yourself.
Other clothes are taken off for clothing tabs so the item shows; head tabs show the head only.
"""
import base64
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import uki  # noqa: E402

CLOTHES = ["Jacket", "Sweater", "Shirt", "Undershirt", "Skirt", "Pantyhose", "Pants", "Bra", "Panties"]
HEAD = {"Hair", "Eye", "Eyebrow", "Mimi", "Heart", "Emotion", "Hat"}  # categories
HEAD_TABS = {"Hair", "Bangs", "BackHair", "RightSidelock", "LeftSidelock", "Hat", "Headband", "Glasses", "Mask",
             "Headphones", "RightEarring", "LeftEarring", "Choker", "Necklace", "Tie"}


def page(name, label, count, cells):
    outp = "gallery_%s.html" % name
    with open(outp, "w", encoding="utf-8") as f:
        f.write("<!doctype html><meta charset=utf-8><title>%s</title><style>body{font:14px sans-serif;background:#ddd}"
                "figure{display:inline-block;margin:4px;background:#fff;text-align:center}"
                "figcaption{font-weight:bold}</style><h2>%s (%s): %d options</h2>%s"
                % (name, name, label, count, "".join(cells)))
    print("wrote", outp)


def cell(png, n):
    return '<figure><img src="data:image/png;base64,%s"><figcaption>%d</figcaption></figure>' % (
        base64.b64encode(png).decode("ascii"), n)


def family(engine, f, color):
    """Every design of an accessory family: one copy at the family's default attach point, nothing else."""
    head = f["name"] != "Belt"
    cells = []
    for opt in range(f["count"]):
        copy = {"family": f["name"], "option": opt, "attach": f["default_attach"], "depth": f["default_depth"]}
        if color:
            copy["colors"] = [color, None, None]
        ch = {"copies": [copy]}
        if head:
            png = engine.render_png(ch, scale=1.0, focus={"node": "chara/head", "size": 200, "dy": -10})
        else:
            ch["worn"] = {"Jacket": False, "Vest": False}  # belts sit under the blazer
            png = engine.render_png(ch, scale=1.0, focus={"node": "chara/dou", "size": 160, "dy": -50})
        cells.append(cell(png, opt))
    page(f["name"], "accessory family", f["count"], cells)


def main(argv):
    args = [a for a in argv if not a.startswith("--")]
    color = None
    if "--color" in argv:
        i = argv.index("--color")
        color = argv[i + 1]
        args = [a for a in args if a != color]
    if not args:
        print(__doc__)
        return 1
    pack = args[0]
    here = os.path.dirname(os.path.abspath(__file__))
    engine = uki.Engine(pack, os.path.join(here, "uki.dll") if os.path.exists(os.path.join(here, "uki.dll")) else None)
    tabs = {t["name"]: t for t in engine.info["tabs"]}
    fams = {f["name"]: f for f in engine.info["accessories"]}
    if "--list" in argv or len(args) == 1:
        for n, t in tabs.items():
            print("%-22s %-22s %3d options  %s" % (n, t["label"], t["count"], t["category"]))
        for n, f in fams.items():
            print("%-22s %-22s %3d options  %s" % (n, "(accessory family)", f["count"], "copies"))
        return 0
    for name in args[1:]:
        if name in fams:
            family(engine, fams[name], color)
            continue
        t = tabs.get(name)
        if not t:
            print("no tab called %s (python gallery.py %s --list)" % (name, pack))
            return 1
        head = name in HEAD_TABS or t["category"] in HEAD
        cells = []
        for opt in range(t["count"]):
            ch = {"options": {name: opt}, "worn": {}, "colors": {}}
            if t["switch"]:
                ch["worn"][name] = True
            parent = t["part_of"]
            if parent and parent in tabs and tabs[parent]["switch"]:
                ch["worn"][parent] = True
            if name in CLOTHES or (parent in CLOTHES):
                for c in CLOTHES:
                    if c != name and c != parent:
                        ch["worn"][c] = False
            if color and t["slots"]:
                ch["colors"][name] = [color] + [None] * (t["slots"] - 1)
            if head:
                png = engine.render_png(ch, scale=0.6, focus={"node": "chara/head", "size": 170, "dy": -15})
            else:
                png = engine.render_png(ch, scale=0.25, canvas={"width": 150, "height": 190, "x": 75, "y": 185})
            cells.append(cell(png, opt))
        page(name, t["label"], t["count"], cells)
    return 0


sys.exit(main(sys.argv[1:]))

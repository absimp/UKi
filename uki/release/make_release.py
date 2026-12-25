"""Build the UKi library package: libraries for C#, Python and JavaScript plus the pack extractor, in one folder.

    cargo build --release -p uki-ffi -p uki-convert -p uki-godot
    cargo build --release -p uki-ffi --target wasm32-unknown-unknown
    python -I uki/release/make_release.py [out folder]     (default: <repo>/release/uki-<version>)

No Kisekae art goes in: testers build their own pack from their own KKL install with the extractor.
"""
import json
import os
import re
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
UKI = os.path.dirname(HERE)
ROOT = os.path.dirname(UKI)
VERSION = "1.0.0"
OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "release", "uki-" + VERSION)
DATA = os.path.join(ROOT, "_work", "kklrec_v8")
REL = os.path.join(UKI, "target", "release")
WASM = os.path.join(UKI, "target", "wasm32-unknown-unknown", "release", "uki.wasm")
# the recordings the converter reads (uki-convert.rs): the per-tab and colour recordings are already inside
# recipe.json and colors.json and stay out (25 MB)
PARTS = re.compile(r"^(ctx_|set_|worn_|slider_|acc_|colorsctx_).*\.jsonl$")


def copy(src, *dst):
    d = os.path.join(OUT, *dst)
    os.makedirs(os.path.dirname(d), exist_ok=True)
    shutil.copyfile(src, d)


if os.path.isdir(OUT):
    shutil.rmtree(OUT)
# libraries
copy(os.path.join(UKI, "bindings", "csharp", "Uki.cs"), "csharp", "Uki.cs")
copy(os.path.join(REL, "uki.dll"), "csharp", "runtimes", "win-x64", "uki.dll")
copy(os.path.join(UKI, "bindings", "python", "uki.py"), "python", "uki.py")
copy(os.path.join(REL, "uki.dll"), "python", "uki.dll")
copy(os.path.join(UKI, "bindings", "js", "uki.js"), "js", "uki.js")
copy(os.path.join(UKI, "bindings", "js", "uki_webgl.js"), "js", "uki_webgl.js")
copy(WASM, "js", "uki.wasm")
# the built-in add-ons as source (they are baked into the libraries; the folder shows the tile format)
for d, _, fs in os.walk(os.path.join(UKI, "addons")):
    for f in fs:
        rel = os.path.relpath(os.path.join(d, f), os.path.join(UKI, "addons"))
        copy(os.path.join(d, f), "addons", *rel.split(os.sep))
# Godot 4.7 without .NET: the GDExtension (res://bin/ in a project)
copy(os.path.join(REL, "uki_godot.dll"), "godot", "bin", "uki_godot.dll")
copy(os.path.join(UKI, "examples", "mall-godot-gd", "bin", "uki.gdextension"), "godot", "bin", "uki.gdextension")
copy(os.path.join(UKI, "examples", "mall-godot-gd", "check_gpu.gd"), "godot", "examples", "check_gpu.gd")
copy(os.path.join(UKI, "examples", "mall-twine", "worker.js"), "js", "examples", "worker.js")
# the extractor: program + the rule data it reads next to the recipe
copy(os.path.join(REL, "uki-convert.exe"), "extractor", "uki-convert.exe")
# Every rule file the converter's source names (a hand-kept list here went stale: five files were left out and the
# converter, which treats each as optional, built a different pack without a word).
CONVERT_SRC = os.path.join(UKI, "crates", "uki-convert", "src")
wanted = {"recipe.json"}
for d, _, fs in os.walk(CONVERT_SRC):
    for f in fs:
        if f.endswith(".rs"):
            wanted.update(re.findall(r'"([a-z_.]+\.(?:json|txt))"', open(os.path.join(d, f), encoding="utf-8").read()))
missing = sorted(f for f in wanted if not os.path.exists(os.path.join(DATA, f)))
for f in sorted(wanted - set(missing)):
    copy(os.path.join(DATA, f), "extractor", "data", f)
print("rule files: %d copied%s" % (len(wanted) - len(missing), "; not in %s (optional, unused): %s" % (DATA, ", ".join(missing)) if missing else ""))
for f in sorted(os.listdir(os.path.join(DATA, "parts"))):
    if PARTS.match(f):
        copy(os.path.join(DATA, "parts", f), "extractor", "data", "parts", f)
# docs and examples
for src, dst in [("README.md", "README.md"), ("GUIDE.md", "GUIDE.md"), ("API.md", "API.md"), ("DEMOS.md", "DEMOS.md"), ("csharp.md", os.path.join("csharp", "README.md")),
                 ("python.md", os.path.join("python", "README.md")), ("js.md", os.path.join("js", "README.md")), ("godot.md", os.path.join("godot", "README.md")),
                 ("extractor.md", os.path.join("extractor", "README.md")),
                 ("make-pack.bat", os.path.join("extractor", "make-pack.bat"))]:
    copy(os.path.join(HERE, "docs", src), dst)
for f in ["example.py", "gallery.py"]:
    copy(os.path.join(HERE, "docs", f), "python", f)
for f in ["example.html"]:
    copy(os.path.join(HERE, "docs", f), "js", "examples", f)
for f in ["Example.cs"]:
    copy(os.path.join(HERE, "docs", f), "csharp", "Example.cs")
# the pack maker ships on its own (release/UKi-PackMaker), not inside the library package
MAKER = os.path.join(os.path.dirname(OUT), "UKi-PackMaker")
if os.path.isdir(MAKER):
    shutil.rmtree(MAKER)
shutil.move(os.path.join(OUT, "extractor"), MAKER)
for name, d in (("UKi " + VERSION, OUT), ("pack maker", MAKER)):
    size = sum(os.path.getsize(os.path.join(p, f)) for p, _, fs in os.walk(d) for f in fs)
    print("%s -> %s (%.0f MB)" % (name, d, size / 1e6))

# all_options.json: every tab, slider, setting and accessory family of the pack, and a full character with each one
# set to its default (generated from the pack, so it never goes stale)
sys.dont_write_bytecode = True  # (a cache would go into the package, with this PC's path in it)
sys.path.insert(0, os.path.join(OUT, "python"))
import uki  # noqa: E402

info = uki.Engine(os.path.join(DATA, "kkl.ukpack"), os.path.join(OUT, "python", "uki.dll")).info
tabs, full = {}, {"options": {}, "worn": {}, "colors": {}, "settings": {}, "sliders": {}, "copies": info["default_copies"]}
for t in info["tabs"]:
    tabs[t["name"]] = {
        "label": t["label"], "category": t["category"],
        "options": "0..%d" % (t["count"] - 1), "default": t["default"],
        "can_take_off": t["switch"], "worn_by_default": t["worn"],
        "colour_slots": t["slots"],
        "settings": {s["field"]: {"default": s["default"], "values": s["values"]} for s in t["settings"]},
    }
    if t["part_of"]:
        tabs[t["name"]]["part_of"] = t["part_of"]
    full["options"][t["name"]] = t["default"]
    if t["switch"]:
        full["worn"][t["name"]] = t["worn"]
    if t["slots"]:
        full["colors"][t["name"]] = [None] * t["slots"]
    if t["settings"]:
        full["settings"][t["name"]] = {s["field"]: s["default"] for s in t["settings"]}
sliders = {}
for s in info["sliders"]:
    sliders[s["name"]] = {"category": s["category"], "range": "0..%d" % s["range"], "default": s["default"]}
    full["sliders"][s["name"]] = s["default"]
families = {a["name"]: {"options": "0..%d" % (a["count"] - 1), "attach_points": a["attach"], "default_attach": a["default_attach"],
                        "default_depth": a["default_depth"],
                        "sliders": {s["name"]: {"range": "0..%d" % s["range"], "default": s["default"]} for s in a["sliders"]}}
            for a in info["accessories"]}
doc = {
    "about": ("Everything a UKi character can set, from this pack (Kisekae Local 108.1). 'full_character' is a complete "
              "character with every value at its default: any part of it can be left out (missing = default). "
              "Colours: 'RRGGBB' or 'RRGGBBAA' (see-through), null = the item's own colour. "
              "'tabs', 'sliders' and 'accessory_families' say what each value accepts. Left and right are the character's own sides."),
    "full_character": full,
    "tabs": tabs,
    "sliders": sliders,
    "accessory_families": families,
}
with open(os.path.join(OUT, "all_options.json"), "w", encoding="utf-8") as f:
    json.dump(doc, f, indent=1, ensure_ascii=False)
print("all_options.json: %d tabs, %d sliders, %d accessory families" % (len(tabs), len(sliders), len(families)))
# REFERENCE.md: every tab, slider and accessory with readable names (generated from the pack)
import subprocess  # noqa: E402

subprocess.check_call([sys.executable, "-I", os.path.join(HERE, "make_reference.py"), os.path.join(DATA, "kkl.ukpack"),
                       os.path.join(OUT, "python", "uki.dll"), os.path.join(OUT, "REFERENCE.md")])
# the docs also ship on their own
subprocess.check_call([sys.executable, "-I", os.path.join(HERE, "make_docs.py"), os.path.join(DATA, "kkl.ukpack"),
                       os.path.join(OUT, "python", "uki.dll")])

"""Build the standalone documentation package: <release>/UKi-Docs (+ zips/UKi-Docs.zip), shareable without the library.

    python -I uki/release/make_docs.py [kkl.ukpack] [uki.dll]

Defaults: release/kkl.ukpack and release/uki-<version>/python/uki.dll. REFERENCE.md and all_options.json are generated
from the pack, so the pack's contents decide them (the pack itself is never copied).
"""
import json
import os
import shutil
import subprocess
import sys
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
REL = os.path.join(ROOT, "release")
pack = sys.argv[1] if len(sys.argv) > 1 else os.path.join(REL, "kkl.ukpack")
lib = os.path.join(REL, "uki-1.0.0")
dll = sys.argv[2] if len(sys.argv) > 2 else os.path.join(lib, "python", "uki.dll")
OUT = os.path.join(REL, "UKi-Docs")
if os.path.isdir(OUT):
    shutil.rmtree(OUT)
os.makedirs(OUT)


def fix_refs(text):
    # in the library package the setup guide is README.md; here it is SETUP.md
    return text.replace("`README.md`", "`SETUP.md`").replace('README "', 'SETUP "').replace("README,", "SETUP,")


for name in ("GUIDE.md", "API.md", "DEMOS.md", "godot.md"):
    with open(os.path.join(HERE, "docs", name), encoding="utf-8") as f:
        text = fix_refs(f.read())
    with open(os.path.join(OUT, name), "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
with open(os.path.join(HERE, "docs", "README.md"), encoding="utf-8") as f:
    text = f.read()
with open(os.path.join(OUT, "SETUP.md"), "w", encoding="utf-8", newline="\n") as f:
    f.write(text)
subprocess.check_call([sys.executable, "-I", os.path.join(HERE, "make_reference.py"), pack, dll,
                       os.path.join(OUT, "REFERENCE.md")])
with open(os.path.join(OUT, "REFERENCE.md"), encoding="utf-8") as f:
    text = fix_refs(f.read())
with open(os.path.join(OUT, "REFERENCE.md"), "w", encoding="utf-8", newline="\n") as f:
    f.write(text)
src = os.path.join(lib, "all_options.json")
if os.path.exists(src):
    shutil.copy(src, OUT)
with open(os.path.join(OUT, "README.md"), "w", encoding="utf-8", newline="\n") as f:
    f.write("""# UKi documentation

UKi (Universal Kisekae) draws Kisekae-style characters inside your own game from plain data. These are its docs,
shared on their own so you can read them before (or without) downloading the library.

| Read | For |
|---|---|
| `GUIDE.md` | **start here**: how a character is described, a worked outfit-and-skin example, colours, sliders, pictures |
| `REFERENCE.md` | every tab, slider and accessory with range, default and readable name (122 tabs, 166 sliders) |
| `API.md` | every function, character field and render option, in C#, Python and JavaScript |
| `DEMOS.md` | how the Mall Day demos (Godot, Ren'Py, Twine) use UKi: loading, layers, see-through, photos, animation |
| `SETUP.md` | installing in Godot, Unity, Ren'Py, Python and web games; layers, SVG, Kisekae codes, known problems |
| `all_options.json` | the reference as data, plus a complete default character |

Where a feature or value is not understood well enough to explain, the docs say **undocumented** instead of guessing.

The docs mention files from the library package (`gallery.py`, `uki.py`, `Uki.cs`...) and the art pack
`kkl.ukpack`, which each user builds from their own Kisekae Local install with the UKi Pack Maker. Neither is in this
folder. Found a wrong picture? Please tell us, with a screenshot and the character JSON.
""")
os.makedirs(os.path.join(REL, "zips"), exist_ok=True)
zp = os.path.join(REL, "zips", "UKi-Docs.zip")
with zipfile.ZipFile(zp, "w", zipfile.ZIP_DEFLATED) as z:
    for p, _, fs in os.walk(OUT):
        for f in fs:
            full = os.path.join(p, f)
            z.write(full, os.path.join("UKi-Docs", os.path.relpath(full, OUT)))
print("UKi-Docs: %s (%d files), %s" % (OUT, sum(len(fs) for _, _, fs in os.walk(OUT)), zp))

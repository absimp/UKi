"""Build the editors package: release/UKi-Editors (+ zips/UKi-Editors.zip) and zips/UKiAddons.ukpack.

    python -I apps/UKi.EditorWeb/build.py          (the two pages, no pack inside)
    python -I uki/release/make_editors.py

Holds the character editor, the asset editor, UKi's own add-on pack and the demo characters. No Kisekae art goes in: the
user opens the pack they made with the Pack Maker.
"""
import os
import re
import shutil
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
UKI = os.path.dirname(HERE)
ROOT = os.path.dirname(UKI)
SRC = os.path.join(ROOT, "UKi Editor")
OUT = os.path.join(ROOT, "release", "UKi-Editors")
ZIPS = os.path.join(ROOT, "release", "zips")
CRLF = "\r\n"

if os.path.isdir(OUT):
    shutil.rmtree(OUT)
os.makedirs(OUT)
os.makedirs(ZIPS, exist_ok=True)
for f in ["UKi Editor.html", "UKi Asset Editor.html"]:  # (never the old page with the art built in)
    page = os.path.join(SRC, "HTML", f)
    with open(page, encoding="utf-8") as h:
        assert not re.search(r'UKI_PACK_B64\s*=\s*"[^"]', h.read()), f + " has a pack inside"
    shutil.copyfile(page, os.path.join(OUT, f))
shutil.copyfile(os.path.join(SRC, "HTML", "UKi Asset Editor.bat"), os.path.join(OUT, "UKi Asset Editor.bat"))
with open(os.path.join(OUT, "UKi Editor.bat"), "w", encoding="utf-8", newline="") as f:
    f.write(CRLF.join(["@echo off", "rem Opens UKi Editor.html as an app window (Edge, which comes with Windows).",
                       'start "" msedge --app="file:///%~dp0UKi Editor.html" --start-maximized', ""]))
addons = os.path.join(OUT, "UKiAddons.ukpack")
subprocess.run([os.path.join(UKI, "target", "release", "uki-pack.exe"), "pack", os.path.join(UKI, "addons", "UKiAddons"), addons], check=True)
shutil.copyfile(addons, os.path.join(ZIPS, "UKiAddons.ukpack"))
demo = os.path.join(OUT, "Demo characters")
os.makedirs(demo)
for f in sorted(os.listdir(os.path.join(SRC, "Demo characters"))):
    if f.endswith(".png"):
        shutil.copyfile(os.path.join(SRC, "Demo characters", f), os.path.join(demo, f))
with open(os.path.join(OUT, "README.txt"), "w", encoding="utf-8", newline="") as f:
    f.write(CRLF.join("""UKi Editors

    UKi Editor          dress, pose and save characters and outfits
    UKi Asset Editor    make your own items, patterns, effects and add-on packs

Both are web pages that run on your own computer; nothing is sent anywhere. Double-click the .bat for an app window, or
open the .html in any modern browser (Chrome, Edge, Firefox).

1. Make kkl.ukpack once with the UKi Pack Maker (a separate download: double-click its make-pack.bat). Kisekae's art is
   not included here.
2. In the editor press "Open packs" and choose kkl.ukpack, together with UKiAddons.ukpack from this folder if you want
   its patterns, gloves, horns, hooves and the demo characters' clothes.
3. "Open" loads a character. The pictures in "Demo characters" are characters: open Eileen.png, Godette.png or
   Noelle.png. "Mesh shirt.png" is an outfit, to put on whoever is open. They need UKiAddons.ukpack.

How the asset editor's items work: ITEM_FORMAT.md in the source, https://github.com/absimp/UKi
""".split("\n")))
z = shutil.make_archive(os.path.join(ZIPS, "UKi-Editors"), "zip", os.path.join(ROOT, "release"), "UKi-Editors")
print("%s (%.0f MB)" % (os.path.relpath(z, ROOT), os.path.getsize(z) / 1e6))

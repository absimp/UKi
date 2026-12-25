"""Build the three Mall Day demos as standalone packages in <repo>/release/MallDay-<engine> (Windows x64), and the
pack maker (built by make_release.py) on its own in <repo>/release/UKi-PackMaker.

    python -I uki/release/make_release.py          (the library package and the pack maker)
    python -I uki/examples/setup_examples.py       (the libraries and data copied into the example projects)
    python -I uki/release/make_demos.py

No Kisekae art goes in. A player makes kkl.ukpack once with the pack maker and drops it into the game folder;
"Play Mall Day.bat" says where when it is missing.
"""
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
UKI = os.path.dirname(HERE)
ROOT = os.path.dirname(UKI)
EX = os.path.join(UKI, "examples")
OUT = os.path.join(ROOT, "release")
GODOT = os.path.join(ROOT, "_work", "engines", "godot", "Godot_v4.7.2-stable_mono_win64", "Godot_v4.7.2-stable_mono_win64_console.exe")
RENPY = os.path.join(ROOT, "_work", "engines", "renpy-8.5.3-sdk")
CRLF = "\r\n"


def fresh(name):
    d = os.path.join(OUT, name)
    if os.path.isdir(d):
        shutil.rmtree(d)
    os.makedirs(d)
    return d


def tree(src, dst, ignore=()):
    shutil.copytree(src, dst, ignore=shutil.ignore_patterns(*ignore))


def write(path, lines):
    with open(path, "w", encoding="utf-8", newline="") as f:
        f.write(CRLF.join(lines) + CRLF)


def addons(d):
    """UKi's own add-on pack beside the game, as a file."""
    subprocess.run([os.path.join(UKI, "target", "release", "uki-pack.exe"), "pack", os.path.join(UKI, "addons", "UKiAddons"), os.path.join(d, "UKiAddons.ukpack")], check=True)


def play_bat(d, engine, pack, start, convert=()):
    """Play Mall Day.bat: start the game when its pack is in place, else say where to put kkl.ukpack."""
    write(os.path.join(d, "Play Mall Day.bat"), [
        "@echo off",
        "rem Mall Day (%s), a UKi demo." % engine,
        "setlocal",
        'set "H=%~dp0"',
        'if exist "%%H%%%s" goto play' % pack,
        *convert,
        "echo The art pack is missing. Make kkl.ukpack with the UKi Pack Maker (double-click its make-pack.bat)",
        "echo and put it here:",
        "echo   %%H%%%s" % (pack if not convert else "kkl.ukpack"),
        "pause",
        "exit /b 1",
        ":play",
        start,
    ])


def readme(d, engine, where, extra=()):
    write(os.path.join(d, "README.txt"), [
        "Mall Day (%s) - a UKi demo" % engine,
        "",
        "Kisekae's art is not included. Before the first start, make the art pack once with the UKi Pack Maker",
        "(a separate download: double-click its make-pack.bat; it fetches Kisekae Local 108.1 from the SPNATI",
        "repository and builds kkl.ukpack). Then put kkl.ukpack here:",
        "",
        "    " + where,
        "",
        'Start: double-click "Play Mall Day.bat".',
        *extra,
        "",
        "UKiAddons.ukpack is UKi's own add-on pack (patterns, gloves, hooves, Godette's clothes...). It is already built into",
        "this game's UKi library; the file is there to open in the UKi editors or use in your own project.",
        "",
        "UKi draws Kisekae-style characters inside your own games.",
    ])


# Godot ships as source with the editor: make_source.py

# ---- Ren'Py: the Ren'Py runtime (as Ren'Py's own Windows build lays it out) + the game folder ----
d = fresh("MallDay-RenPy")
proj = os.path.join(EX, "mall-renpy")
shutil.copyfile(os.path.join(RENPY, "renpy.exe"), os.path.join(d, "MallDay.exe"))
shutil.copyfile(os.path.join(RENPY, "renpy.py"), os.path.join(d, "MallDay.py"))
for sub in ["py3-windows-x86_64", "python3.12"]:
    tree(os.path.join(RENPY, "lib", sub), os.path.join(d, "lib", sub), ignore=("__pycache__",))
tree(os.path.join(RENPY, "renpy"), os.path.join(d, "renpy"), ignore=("__pycache__",))
tree(os.path.join(proj, "game"), os.path.join(d, "game"),
     ignore=("saves", "cache", "*.ukpack", "zz_smoke_test.rpy*", "__pycache__", "tests"))
play_bat(d, "Ren'Py", r"game\uki\kkl.ukpack", r'start "" "%H%MallDay.exe"')
readme(d, "Ren'Py", r"game\uki\kkl.ukpack (inside this folder)")
addons(d)
print("MallDay-RenPy")

# ---- Twine: the story page. It loads scripts (so it also works opened from disk): the first start turns
# kkl.ukpack into uki_pack.js (the pack as base64) ----
d = fresh("MallDay-Twine")
tw = os.path.join(EX, "mall-twine")
for f in ["mall.html", "uki_data.js"]:
    shutil.copyfile(os.path.join(tw, f), os.path.join(d, f))
tree(os.path.join(tw, "shared"), os.path.join(d, "shared"))
write(os.path.join(d, "pack-to-js.ps1"), [
    "# kkl.ukpack -> uki_pack.js (window.UKI_PACK_B64 = the pack, base64; packs come gzipped), for Mall Day (Twine)",
    "$bytes = [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot 'kkl.ukpack'))",
    "[IO.File]::WriteAllText((Join-Path $PSScriptRoot 'uki_pack.js'), 'window.UKI_PACK_B64=\"' + [Convert]::ToBase64String($bytes) + '\";')",
])
play_bat(d, "Twine", "uki_pack.js", r'start "" "%H%mall.html"', convert=[
    'if exist "%H%kkl.ukpack" (',
    '  powershell -NoProfile -ExecutionPolicy Bypass -File "%H%pack-to-js.ps1"',
    '  if exist "%H%uki_pack.js" del "%H%kkl.ukpack"',
    '  if exist "%H%uki_pack.js" goto play',
    ")",
])
readme(d, "Twine", "kkl.ukpack, next to mall.html (the first start turns it into uki_pack.js)", [
    "After the first start you can also open mall.html directly.",
    "",
    "Phones, tablets, Mac and Linux: the game runs in any modern browser. Put this folder on a website (any",
    "static host, e.g. an itch.io HTML game; leave the art pack out) and open mall.html there. With no pack",
    "beside the page, it asks the player to choose their kkl.ukpack file once and keeps it in the browser.",
    "(The UKi Pack Maker itself runs on Windows; copy the pack it makes to the phone.)",
])
addons(d)
print("MallDay-Twine")

# ---- zips for sharing: release/zips/<package>.zip ----
ZIPS = os.path.join(OUT, "zips")
os.makedirs(ZIPS, exist_ok=True)
for name in ["MallDay-RenPy", "MallDay-Twine", "UKi-PackMaker", "uki-1.0.0"]:
    z = shutil.make_archive(os.path.join(ZIPS, name), "zip", OUT, name)
    print("%s (%.0f MB)" % (os.path.relpath(z, ROOT), os.path.getsize(z) / 1e6))

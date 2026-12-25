"""Copy the built UKi library and a pack into the three example games (none of it is committed).

    cargo build --release -p uki-ffi
    cargo build --release -p uki-ffi --target wasm32-unknown-unknown
    python -I uki/examples/setup_examples.py [pack.ukpack]

    cargo build --release -p uki-godot

Then: Godot   -> open uki/examples/mall-godot/project.godot (Godot 4 .NET)
      Godot   -> open uki/examples/mall-godot-gd/project.godot (plain Godot 4.7, GDScript + GDExtension)
      Ren'Py  -> add uki/examples/mall-renpy as a project in the Ren'Py launcher
      Twine   -> tweego -o uki/examples/mall-twine/mall.html uki/examples/mall-twine/src ; open mall.html
"""
import base64
import json
import gzip
import os
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
UKI = os.path.dirname(HERE)
ROOT = os.path.dirname(UKI)
pack = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "_work", "kklrec_v8", "kkl.ukpack")
dll = os.path.join(UKI, "target", "release", "uki.dll")
wasm = os.path.join(UKI, "target", "wasm32-unknown-unknown", "release", "uki.wasm")


def copy(src, dst):
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    shutil.copyfile(src, dst)
    print("  ", os.path.relpath(dst, ROOT))


def copytree(src, dst):
    if os.path.isdir(dst):
        shutil.rmtree(dst)
    shutil.copytree(src, dst)
    print("  ", os.path.relpath(dst, ROOT))


SHARED = os.path.join(HERE, "shared")
print("UKi examples setup, pack:", pack)
# C# library + Godot
copy(dll, os.path.join(HERE, "mall-godot", "uki.dll"))
copy(pack, os.path.join(HERE, "mall-godot", "uki", "kkl.ukpack"))
copytree(SHARED, os.path.join(HERE, "mall-godot", "shared"))
# GDExtension + plain Godot (GDScript): cargo build --release -p uki-godot
gd = os.path.join(HERE, "mall-godot-gd")
gdext = os.path.join(UKI, "target", "release", "uki_godot.dll")
if os.path.exists(gdext):
    copy(gdext, os.path.join(gd, "bin", "uki_godot.dll"))
    copy(pack, os.path.join(gd, "uki", "kkl.ukpack"))
    copytree(SHARED, os.path.join(gd, "shared"))
else:
    print("   uki_godot.dll not built: mall-godot-gd skipped")
# Python library + Ren'Py
copy(dll, os.path.join(UKI, "bindings", "python", "uki.dll"))
copy(dll, os.path.join(HERE, "mall-renpy", "game", "uki", "uki.dll"))
copy(os.path.join(UKI, "bindings", "python", "uki.py"), os.path.join(HERE, "mall-renpy", "game", "python-packages", "uki.py"))
copy(pack, os.path.join(HERE, "mall-renpy", "game", "uki", "kkl.ukpack"))
copytree(SHARED, os.path.join(HERE, "mall-renpy", "game", "shared"))
# JS library + Twine: data as a script so the story also works opened straight from disk (file://)
tw = os.path.join(HERE, "mall-twine")
copytree(SHARED, os.path.join(tw, "shared"))
copy(os.path.join(UKI, "bindings", "js", "uki.js"), os.path.join(tw, "uki.js"))
with open(wasm, "rb") as f:
    w = base64.b64encode(f.read()).decode()
with open(pack, "rb") as f:
    raw = f.read()
    p = base64.b64encode(raw if raw[:2] == bytes([0x1F, 0x8B]) else gzip.compress(raw, 9)).decode()  # packs come gzipped
with open(os.path.join(UKI, "bindings", "js", "uki.js"), encoding="utf-8") as f:
    worker_src = f.read()
with open(os.path.join(tw, "worker.js"), encoding="utf-8") as f:
    worker_src += "\n" + f.read()
with open(os.path.join(SHARED, "mall.json"), encoding="utf-8") as f:
    mall_data = f.read()
with open(os.path.join(tw, "uki_data.js"), "w", encoding="utf-8") as f:
    f.write("window.UKI_WASM_B64=%s;\nwindow.UKI_WORKER_SRC=%s;\nwindow.MALL_DATA=%s;\n"
            % (json.dumps(w), json.dumps(worker_src), mall_data))
# the art pack on its own (a released copy builds this file on the player's machine instead)
with open(os.path.join(tw, "uki_pack.js"), "w", encoding="utf-8") as f:
    f.write("window.UKI_PACK_B64=%s;\n" % json.dumps(p))
print("   uki/examples/mall-twine/uki_data.js (%.1f MB)" % ((len(w) + len(p)) / 1e6))
import subprocess
try:
    subprocess.run(["tweego", "-o", os.path.join(tw, "mall.html"), os.path.join(tw, "src")], check=True)
    print("   uki/examples/mall-twine/mall.html (tweego)")
except Exception as e:
    print("   tweego not run:", e)
print("done")

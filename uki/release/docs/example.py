r"""UKi from Python: a few pictures of one girl.   python example.py ..\extractor\kkl.ukpack"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # uki.py next to this file
import uki  # noqa: E402

engine = uki.Engine(sys.argv[1] if len(sys.argv) > 1 else "kkl.ukpack")
girl = {
    "options": {"Hair": 3, "Undershirt": 3, "UndershirtRightSleeve": 40, "UndershirtLeftSleeve": 40},
    "worn": {"Jacket": False, "Sweater": False, "Shirt": False, "Undershirt": True},
    "colors": {"Hair": ["E04080", "E04080", None], "Undershirt": ["3C6ED2", None, None], "Skin": ["F6D2B8"]},
    "sliders": {"LeftShoulder": 60, "LeftElbow": 60},
}
open("girl.png", "wb").write(engine.render_png(girl, scale=1.0))
open("portrait.png", "wb").write(engine.render_png(girl, scale=1.5, focus={"node": "chara/head", "size": 170, "dy": -15}))
open("sprite.png", "wb").write(engine.render_png(girl, scale=1.45, canvas={"width": 520, "height": 720, "x": 260, "y": 712}))
print("wrote girl.png, portrait.png, sprite.png")

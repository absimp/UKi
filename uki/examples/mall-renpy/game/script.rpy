## Mall Day: UKi in Ren'Py. The scenario lives in game/shared/mall.json (the same file the Twine and Godot versions use);
## the girl is a plain UKi character dict (`girl`), saved and rolled back with the game.

init python:
    import json
    import threading
    import uki
    import mall_logic

    PHOTO = 112
    PER_PAGE = 8

    with renpy.open_file("shared/mall.json", encoding="utf-8") as f:
        MALL_DATA = json.load(f)
    BOOTH = [p for p in MALL_DATA["places"] if p.get("animations")][0]["animations"]

    def mall():
        # one engine per run, kept on the module so saves never try to store it
        if getattr(uki, "MALL", None) is None:
            eng = uki.Engine(renpy.loader.transfn("uki/kkl.ukpack"), renpy.loader.transfn("uki/uki.dll"))
            uki.MALL = mall_logic.Mall(eng, MALL_DATA)
            uki.CACHE = {}
            uki.LOOP = None
        return uki.MALL

    def png(key, make):
        c = uki.CACHE
        if key not in c:
            if len(c) > 600:
                c.clear()
            c[key] = im.Data(make(), "uki.png")
        return c[key]

    def layered(key, make):
        """A layered sprite (mall.sprite_layers) as one Ren'Py Composite of its layer pictures."""
        c = uki.CACHE
        if key not in c:
            if len(c) > 600:
                c.clear()
            w, h, layers = make()
            args = []
            for x, y, data in layers:
                args += [(x, y), im.Data(data, "uki.png")]
            c[key] = Composite((w, h), *args)
        return c[key]

    def place(pid):
        return mall().places[pid]

    def here():
        return place(store.where) if store.where in mall().places else None

    # ---- the girl's sprite: a still picture, or a loop of frames rendered on a background thread ----
    def move_named(name):
        for m in BOOTH["moves"]:
            if m["name"] == name:
                return m
        return None

    def loop_frames(move_name=None):
        """Frames of the current move/blink loop (filled in by a background thread); None when she stands still.
        move_name: the move an image attribute asks for (`show aoi wave`); else the shop's choice."""
        move = move_named(move_name or store.anim_move)
        blink = BOOTH["blink"] if store.blinking else None
        if not move and not blink:
            return None
        key = (json.dumps(store.girl, sort_keys=True), store.where, store.undressed, move_name or store.anim_move, store.anim_fps, store.blinking)
        if uki.LOOP is None or uki.LOOP["key"] != key:
            m = mall()
            n = max(1, int(round(m.loop_length(move, blink) * store.anim_fps)))
            loop = {"key": key, "frames": [None] * n, "stop": False}
            if uki.LOOP:
                uki.LOOP["stop"] = True
            uki.LOOP = loop
            girl, p, und, fps = json.loads(key[0]), here(), store.undressed, store.anim_fps

            def bake():
                same = {}  # frames with the same pose (eyes open between blinks) are rendered once
                for i in range(n):
                    if loop["stop"]:
                        return
                    pose = m.pose_at(girl, move, i / float(fps), blink)
                    k = json.dumps(pose, sort_keys=True)
                    if k not in same:
                        same[k] = m.sprite_layers(pose, p, und)
                    loop["frames"][i] = same[k]

            threading.Thread(target=bake).start()
        return uki.LOOP

    def girl_sprite(st, at, move_name=None):
        loop = loop_frames(move_name)
        still = layered(("sprite", json.dumps(store.girl, sort_keys=True), store.where, store.undressed),
                        lambda: mall().sprite_layers(store.girl, here(), store.undressed))
        if loop is None:
            return still, None
        frames = loop["frames"]
        # play the loop once all of it is rendered (a part-made loop would replay its first frames too often)
        if frames[-1] is None:
            return still, 1.0 / store.anim_fps
        t0 = loop.setdefault("t0", st)
        i = int((st - t0) * store.anim_fps) % len(frames)
        data = frames[i]
        # repeated frames share one picture
        return layered(("frame", loop["key"], id(data)), lambda: data), 1.0 / store.anim_fps

    def photo(pid, rack, i):
        key = ("photo", json.dumps(store.girl, sort_keys=True), pid, rack["name"], i, store.undressed)
        return png(key, lambda: mall().photo(store.girl, place(pid), rack, i, PHOTO, store.undressed))

    def say_lines(lines):
        # the scenario's lines; hers are said by the Ren'Py character `aoi` like any other line
        for who, what in lines:
            renpy.say(store.aoi if who == store.aoi.name else (who or None), what)

    def wear(rack, i):
        mall().apply(store.girl, rack, i)

    def toggle(rack):
        mall().toggle(store.girl, rack)

    def paint(rack, hex, slot):
        mall().paint(store.girl, rack, hex, slot)

    def set_alpha(rack, slot, a):
        mall().set_alpha(store.girl, rack, slot, a)
        uki.ALPHA.pop((rack["name"], slot), None)

    # ---- colour picker and opacity bar (their working values live on the uki module, so saves skip them) ----
    import colorsys
    uki.PICK = {}
    uki.ALPHA = {}

    def slot_hex(rack, slot):
        m = mall()
        return (next((x for x in m.slot_colors(store.girl, rack, slot) if x), None) or (m.palette(rack) or ["FFFFFF"])[0])[:6]

    def alpha_key(rack, slot):
        k = (rack["name"], slot)
        if k not in uki.ALPHA:  # not while the bar is being dragged: the screen is redrawn meanwhile
            uki.ALPHA[k] = mall().alpha_of(store.girl, rack, slot)
        return k

    def apply_alpha(rack, slot):
        set_alpha(rack, slot, int(uki.ALPHA[(rack["name"], slot)]))
        renpy.restart_interaction()

    def open_picker(rack, slot):
        if uki.PICK.get("slot") == (rack["name"], slot):
            uki.PICK.clear()
        else:
            h = slot_hex(rack, slot)
            hs = colorsys.rgb_to_hsv(*(int(h[i:i + 2], 16) / 255.0 for i in (0, 2, 4)))
            uki.PICK.clear()
            uki.PICK.update(slot=(rack["name"], slot), h=hs[0], s=hs[1], v=hs[2])
        renpy.restart_interaction()

    def pick_hex():
        r, g, b = colorsys.hsv_to_rgb(uki.PICK["h"], uki.PICK["s"], uki.PICK["v"])
        return "#%02X%02X%02X" % (int(r * 255 + 0.5), int(g * 255 + 0.5), int(b * 255 + 0.5))

    def pick_gradient(k, n=52, w=260, h=22):
        """A bar's background: the colours along that bar, with the other two values as picked now."""
        parts = []
        sw = w // n + 1
        for i in range(n):
            x = i / float(n - 1)
            hsv = dict(h=uki.PICK["h"], s=uki.PICK["s"], v=uki.PICK["v"])
            hsv[k] = x
            if k == "h":
                hsv["s"], hsv["v"] = 1.0, 1.0  # the hue bar: plain rainbow
            r, g, b = colorsys.hsv_to_rgb(hsv["h"], hsv["s"], hsv["v"])
            parts += [(i * w // n, 0), Solid("#%02X%02X%02X" % (int(r * 255 + 0.5), int(g * 255 + 0.5), int(b * 255 + 0.5)), xysize=(sw, h))]
        return Composite((w, h), *parts)

    def use_pick(rack, slot):
        # on letting go of a bar: the girl takes the colour, the picker stays open
        paint(rack, pick_hex()[1:], slot)
        renpy.restart_interaction()

## Aoi is an ordinary Ren'Py character: `aoi "line"`, `show aoi`, and one image attribute per move from the
## scenario, so `aoi wave "Hi!"` or `show aoi cheer` play that animation (`aoi -wave` stops it). The picture is
## UKi's, live: everything the shops change shows up, and she blinks.
define aoi = Character(MALL_DATA["player"], image="aoi", who_color="#ff9fd0")
image aoi = DynamicDisplayable(girl_sprite)
init 1 python:
    for _m in BOOTH["moves"]:
        renpy.image(("aoi", _m["name"].lower()), DynamicDisplayable(girl_sprite, _m["name"]))

transform girl_spot:
    xanchor 0.5 xpos 0.18 yanchor 1.0 ypos 1.0

default girl = None
default where = "home"
default undressed = False
default anim_move = None
default anim_fps = 24
default blinking = True

style shop_frame:
    background Solid("#14101cdd")
    padding (18, 14)

style shop_button_text:
    size 20
    idle_color "#d8d0e8"
    hover_color "#ffffff"
    selected_color "#ff9fd0"
    insensitive_color "#d8d0e888"

screen shop(pid):
    default r = 0
    default page = 0
    $ p = place(pid)
    $ racks = p["racks"]
    $ rack = racks[r]
    $ n = mall().count(rack)
    $ pages = (n + PER_PAGE - 1) // PER_PAGE
    frame:
        style "shop_frame"
        xpos 470 ypos 16 xsize 796 ysize 590
        # scrolls when an unfolded colour picker makes the panel taller than the frame
        viewport:
            scrollbars "vertical"
            mousewheel True
            draggable False
            vbox:
                spacing 8
                # the racks of this shop
                hbox:
                    box_wrap True
                    spacing 14
                    for k, rk in enumerate(racks):
                        textbutton rk["name"] text_style "shop_button_text" action [SetScreenVariable("r", k), SetScreenVariable("page", 0)] selected (k == r)
                if not rack.get("dye"):
                    # catalogue photos: each option on a mannequin (or on her), live UKi renders
                    hbox:
                        spacing 8
                        textbutton "‹" text_size 40 yalign 0.5 action SetScreenVariable("page", (page - 1) % pages)
                        grid 4 2:
                            spacing 8
                            for i in range(page * PER_PAGE, page * PER_PAGE + PER_PAGE):
                                if i < n:
                                    button:
                                        xysize (PHOTO + 8, PHOTO + 8)
                                        padding (4, 4)
                                        background Solid("#ffffff22" if i != mall().current(girl, rack) else "#ff9fd0aa")
                                        hover_background Solid("#ffffff55")
                                        add photo(pid, rack, i)
                                        action Function(wear, rack, i)
                                else:
                                    null width PHOTO + 8 height PHOTO + 8
                        textbutton "›" text_size 40 yalign 0.5 action SetScreenVariable("page", (page + 1) % pages)
                if not rack.get("fixed") and not rack.get("dye") and "presets" not in rack:
                    textbutton ("Take off" if mall().worn(girl, rack) else "Put on") text_style "shop_button_text" action Function(toggle, rack)
                # one swatch row per colour slot (a dye: one row for all its slots)
                for slot in mall().color_rows(rack):
                    hbox:
                        spacing 8
                        for hex in mall().palette(rack):
                            button:
                                xysize ((34, 34) if slot in (0, None) else (24, 24))
                                yalign 0.5
                                background Solid("#" + hex)
                                hover_foreground Solid("#ffffff60")
                                action Function(paint, rack, hex, slot)
                        # any colour: a small HSV picker (the swatches are saved colours)
                        button:
                            xysize ((40, 34) if slot in (0, None) else (30, 24))
                            yalign 0.5
                            background Frame(Solid("#ddd"), 0, 0)
                            foreground Transform(Solid("#" + slot_hex(rack, slot)), xysize=((34, 28) if slot in (0, None) else (24, 18)), align=(0.5, 0.5))
                            action Function(open_picker, rack, slot)
                        if not rack.get("dye"):
                            # opacity: below 100% the item turns see-through and shows what it covers
                            text "Opacity" size 18 yalign 0.5
                            bar value DictValue(uki.ALPHA, alpha_key(rack, slot), 255, action=None) released Function(apply_alpha, rack, slot) xsize 180 yalign 0.5
                    if uki.PICK.get("slot") == (rack["name"], slot):
                        hbox:
                            spacing 12
                            add Solid(pick_hex()) xysize (60, 60)
                            vbox:
                                for k, label in (("h", "Hue"), ("s", "Saturation"), ("v", "Brightness")):
                                    hbox:
                                        spacing 8
                                        text label size 16 min_width 100
                                        # each bar shows the colours it moves through (hue: the rainbow; saturation: grey to
                                        # colour; brightness: black to colour) and follows the other two
                                        $ g = pick_gradient(k)
                                        bar value DictValue(uki.PICK, k, 1.0, action=None, step=0.01) xsize 260 ysize 22 left_bar g right_bar g thumb Solid("#fff", xysize=(6, 28)) thumb_offset 3 released Function(use_pick, rack, slot)
                if p.get("animations"):
                    # moves: the game samples keys over time and UKi draws each frame
                    hbox:
                        spacing 14
                        for mv in BOOTH["moves"]:
                            textbutton mv["name"] text_style "shop_button_text" action SetVariable("anim_move", None if anim_move == mv["name"] else mv["name"]) selected (anim_move == mv["name"])
                        textbutton "Blink" text_style "shop_button_text" action ToggleVariable("blinking") selected blinking
                    hbox:
                        spacing 14
                        for fps in BOOTH["fps"]:
                            textbutton "%d fps" % fps text_style "shop_button_text" action SetVariable("anim_fps", fps) selected (anim_fps == fps)
    hbox:
        xpos 490 ypos 618
        spacing 30
        if p.get("undress"):
            textbutton (p["undress"]["off"] if undressed else p["undress"]["on"]) text_style "shop_button_text" action ToggleVariable("undressed")
        textbutton "Done" text_style "shop_button_text" action Return()

label start:
    $ girl = mall().new_girl()
    $ where = MALL_DATA["start"]
    jump visit

label visit:
    $ p = place(where)
    scene expression "shared/bg/%s.jpg" % p["bg"]
    show aoi at girl_spot
    with dissolve
    $ say_lines(p.get("say", []))
    if p.get("hub"):
        jump hub
    if p.get("racks"):
        window hide
        call screen shop(where)
        $ undressed = False
        $ anim_move = None
        $ say_lines(p.get("bye", []))
    elif p.get("pills"):
        call pills
    if p.get("next"):
        $ where = p["next"]
    else:
        $ where = "mall"
    jump visit

label hub:
    $ shops = [(q["name"], q["id"]) for q in MALL_DATA["places"] if q.get("name")]
    $ shops.append((place("mall")["leave"], "_home"))
    $ where = renpy.display_menu(shops)
    if where == "_home":
        jump ending
    jump visit

label pills:
    $ pick = renpy.display_menu([(pl["name"], pl) for pl in p["pills"]] + [("That's enough for today", "done")])
    if pick == "done":
        $ say_lines(p.get("bye", []))
        return
    $ mall().take_pill(girl, pick)
    jump pills

label ending:
    $ where = "home"
    scene expression "shared/bg/home.jpg"
    show aoi at girl_spot
    with dissolve
    $ say_lines(MALL_DATA["ending"])
    # plain Ren'Py from here: the attributes play UKi animations
    aoi wave "Bye for now!"
    aoi -wave "...Now, where did I put my keys?"
    return

## the mall's shop list is long: a compact menu right of the girl
style choice_vbox:
    xalign 0.62
    ypos 24
    yanchor 0.0
    spacing 4

## readable text on photos: an outline on everything
style default:
    outlines [(2, "#000000cc", 0, 0)]

style choice_button_text:
    outlines [(2, "#000000cc", 0, 0)]

style shop_button_text:
    outlines [(2, "#000000cc", 0, 0)]

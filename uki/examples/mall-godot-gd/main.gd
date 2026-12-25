# Mall Day in plain GDScript: the UKi showcase through the uki-godot GDExtension (no .NET needed). The scenario is
# shared/mall.json (the same file the C#, Ren'Py and Twine versions read); the girl is a plain UKi character
# Dictionary. Pictures are made through a queue, one render per frame, so the window stays responsive.
extends Control

const PHOTO := 112
const PER_PAGE := 8

var uki: Uki
var mall: MallLogic
var girl: Dictionary
var where := "home"
var undressed := false
var blink := true
var anim = null
var fps := 24

var sprite: TextureRect
var bg: TextureRect
var box: PanelContainer
var panel: PanelContainer
var name_label: Label
var text_label: Label
var choices: VBoxContainer
signal clicked
signal chosen(value)

# --autotest (after "--" on the command line): a scripted route for checking the example without clicking
var auto := "--autotest" in OS.get_cmdline_user_args()
var script_route := ["salon", "boutique", "photobooth", "_home"]


# ---- setup ----
func _ready() -> void:
	theme = make_theme()
	bg = TextureRect.new()
	bg.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	bg.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	bg.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(bg)
	sprite = TextureRect.new()
	sprite.position = Vector2(30, 0)
	sprite.size = Vector2(520, 720)
	sprite.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	sprite.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	add_child(sprite)
	choices = VBoxContainer.new()
	choices.position = Vector2(560, 20)
	choices.size = Vector2(680, 0)
	choices.visible = false
	choices.add_theme_constant_override("separation", 4)
	add_child(choices)
	panel = PanelContainer.new()
	panel.position = Vector2(470, 14)
	panel.size = Vector2(800, 600)
	panel.visible = false
	panel.add_theme_stylebox_override("panel", make_box(Color(0.08, 0.06, 0.11, 0.87)))
	add_child(panel)
	box = PanelContainer.new()
	box.position = Vector2(80, 540)
	box.size = Vector2(1120, 160)
	box.visible = false
	box.add_theme_stylebox_override("panel", make_box(Color(0.06, 0.05, 0.09, 0.8)))
	var v := VBoxContainer.new()
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	name_label = Label.new()
	name_label.add_theme_color_override("font_color", Color("ff9fd0"))
	text_label = Label.new()
	text_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	text_label.add_theme_font_size_override("font_size", 24)
	v.add_child(name_label)
	v.add_child(text_label)
	box.add_child(v)
	box.gui_input.connect(func(e):
		if e is InputEventMouseButton and e.pressed and e.button_index == MOUSE_BUTTON_LEFT: clicked.emit())
	add_child(box)
	start()


static func make_box(c: Color) -> StyleBoxFlat:
	var s := StyleBoxFlat.new()
	s.bg_color = c
	s.set_corner_radius_all(10)
	s.content_margin_left = 18
	s.content_margin_right = 18
	s.content_margin_top = 12
	s.content_margin_bottom = 12
	return s


static func make_theme() -> Theme:
	var t := Theme.new()
	t.default_font_size = 20
	for type in ["Label", "Button"]:
		t.set_constant("outline_size", type, 5)
		t.set_color("font_outline_color", type, Color.BLACK)
	return t


# files beside the game: the project folder in the editor, the exe's folder in an exported game (the scenario,
# the photos and the art pack are not packed into the game, so the pack can be built on the player's machine)
static func local(rel: String) -> String:
	if OS.has_feature("editor"): return "res://" + rel
	return OS.get_executable_path().get_base_dir().path_join(rel)


func start() -> void:
	say_now("", "Loading UKi...")
	await get_tree().process_frame
	uki = Uki.new()
	if not uki.load_packs(PackedStringArray([local("uki/kkl.ukpack")])):
		say_now("", "Could not load the art pack: " + uki.last_error())
		return
	var data: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(local("shared/mall.json")))
	mall = MallLogic.new(uki.info(), data)
	girl = mall.new_girl()
	where = data["start"]
	visit()


# ---- pictures ----
var cache := {}        # render key -> Texture2D
var jobs: Array = []   # [key, spec, layered, callback]


## a picture, now if cached, else queued; `done` gets the texture
func picture(key: String, spec: Array, layered: bool, done: Callable) -> void:
	if cache.has(key):
		done.call(cache[key])
		return
	jobs.append([key, spec, layered, done])


func render_job(job: Array) -> void:
	var key: String = job[0]
	var tex: Texture2D = cache.get(key)
	if tex == null:
		tex = render_layered(job[1]) if job[2] else uki.render_texture(job[1][0], job[1][1])
		if cache.size() > 500: cache.clear()
		cache[key] = tex
	job[3].call(tex)


## the girl's sprite from UKi layers, put together into one picture: layers of pieces an item hides (`under`) are
## kept only while one of those items wears a see-through colour, so it shows what it covers
func render_layered(spec: Array) -> Texture2D:
	var set_: Dictionary = uki.render_layers(spec[0], spec[1])
	if set_.is_empty():
		push_warning("UKi: " + uki.last_error())
		return null
	var clear := MallLogic.see_through(spec[0])
	var all := Image.create_empty(set_["width"], set_["height"], false, Image.FORMAT_RGBA8)
	for l in set_["layers"]:
		if not l.has("image"): continue
		if l["under"] != null and not Array(l["under"]).any(func(u): return u in clear): continue
		var p: Image = l["image"]
		all.blend_rect(p, Rect2i(Vector2i.ZERO, p.get_size()), Vector2i(l["x"], l["y"]))
	all.generate_mipmaps()  # she is drawn smaller than her 2x picture: mipmaps keep edges from shimmering
	return ImageTexture.create_from_image(all)


func here():
	return mall.places.get(where)


func booth() -> Dictionary:
	for p in mall.data["places"]:
		if p.has("animations"): return p["animations"]
	return {}


var bgs := {}
func background(bg_name: String) -> Texture2D:
	if not bgs.has(bg_name):
		var img := Image.load_from_file(ProjectSettings.globalize_path(local("shared/bg/%s.jpg" % bg_name)))
		bgs[bg_name] = ImageTexture.create_from_image(img) if img != null else null
	return bgs[bg_name]


# the girl: a still, or a loop of frames rendered ahead (one per frame of the game)
var still_key := ""
var still: Texture2D
var loop = null  # {key, frames: Array[Texture2D], fps, t, next, move, blink, girl, place, undressed}


func draw_girl() -> void:
	var key := JSON.stringify(girl) + where + str(undressed)
	still_key = key
	start_loop()
	picture("s" + key, mall.sprite_spec(girl, here(), undressed), true, func(t):
		if still_key != key: return
		still = t
		if loop == null or loop["frames"].all(func(f): return f == null): sprite.texture = t)


func start_loop() -> void:
	var b := booth()
	var move = null
	for m in b.get("moves", []):
		if m["name"] == anim: move = m
	var bl = b.get("blink") if blink else null
	var key := JSON.stringify(girl) + where + str(undressed) + str(anim) + str(fps) + str(blink)
	if loop != null and loop["key"] == key: return
	loop = null
	if move == null and bl == null: return
	var n := maxi(1, int(round(mall.loop_length(move, bl) * fps)))
	var frames := []
	frames.resize(n)
	loop = {"key": key, "frames": frames, "fps": fps, "t": 0.0, "next": 0, "move": move, "blink": bl,
		"girl": girl.duplicate(true), "place": here(), "undressed": undressed, "same": {}}


## renders the next missing loop frame; frames with the same pose (eyes open between blinks) are rendered once
func bake_step() -> bool:
	if loop == null or loop["next"] >= loop["frames"].size(): return false
	var i: int = loop["next"]
	var pose := mall.pose_at(loop["girl"], loop["move"], i / float(loop["fps"]), loop["blink"])
	var k := JSON.stringify(pose)
	if not loop["same"].has(k):
		loop["same"][k] = render_layered(mall.sprite_spec(pose, loop["place"], loop["undressed"]))
	loop["frames"][i] = loop["same"][k]
	loop["next"] = i + 1
	return true


func _process(delta: float) -> void:
	# one picture per frame: queued photos and the sprite first, then the next loop frame
	if not jobs.is_empty():
		render_job(jobs.pop_front())
	else:
		bake_step()
	if loop == null: return
	# play the loop once all of it is rendered (a part-made loop would replay its first frames too often)
	var frames: Array = loop["frames"]
	var done: bool = frames[-1] != null
	if done: loop["t"] += delta
	var f = frames[int(loop["t"] * loop["fps"]) % frames.size()] if done else still
	if f != null and sprite.texture != f: sprite.texture = f


# ---- visual novel pieces ----
func say_now(who: String, what: String) -> void:
	box.visible = true
	name_label.text = who
	name_label.visible = who != ""
	text_label.text = what


func say(lines) -> void:
	for l in MallLogic.strings(lines):
		say_now(l[0], l[1])
		if auto: await get_tree().create_timer(0.4).timeout
		else: await clicked
	box.visible = false


## buttons for [label, value] pairs; returns the picked value
func choose(items: Array):
	for c in choices.get_children(): c.queue_free()
	for it in items:
		var b := Button.new()
		b.text = it[0]
		b.custom_minimum_size = Vector2(680, 40)
		b.pressed.connect(func():
			choices.visible = false
			chosen.emit(it[1]))
		choices.add_child(b)
	choices.visible = true
	if auto:
		var idx := 0
		if not script_route.is_empty():
			for i in items.size():
				if typeof(items[i][1]) == typeof(script_route[0]) and items[i][1] == script_route[0]:
					idx = i
					script_route.pop_front()
					break
		get_tree().create_timer(0.8).timeout.connect(func(): chosen.emit(items[idx][1]); choices.visible = false)
	return await chosen


func wait_idle() -> void:
	# until every queued picture and loop frame is made
	while not jobs.is_empty() or (loop != null and loop["next"] < loop["frames"].size()):
		await get_tree().process_frame


func shot(file_name: String) -> void:
	var dir := OS.get_environment("MALL_SHOTS")
	if dir == "": return
	# --headless has no screen to grab: save the girl's sprite instead
	var img: Image = sprite.texture.get_image() if DisplayServer.get_name() == "headless" and sprite.texture else get_viewport().get_texture().get_image()
	if img: img.save_png(dir.path_join(file_name))


# ---- one place: lines, then its menu / shop / pills, then the next place ----
func visit() -> void:
	while true:
		var p: Dictionary = here()
		bg.texture = background(p["bg"])
		draw_girl()
		await say(p.get("say"))
		var next: String = p.get("next", "mall")
		if p.get("hub", false):
			var items := []
			for q in mall.data["places"]:
				if q.has("name"): items.append([q["name"], q["id"]])
			items.append([p["leave"], "_home"])
			next = await choose(items)
			if next == "_home":
				where = "home"
				bg.texture = background("home")
				draw_girl()
				await say(mall.data["ending"])
				if auto:
					await wait_idle()
					shot("home.png")
					get_tree().quit()
					return
				await choose([["Play again", 1]])
				girl = mall.new_girl()
				where = mall.data["start"]
				continue
		elif p.has("racks"):
			await shop(p)
			undressed = false
			anim = null
			draw_girl()
			await say(p.get("bye"))
		elif p.has("pills"):
			while true:
				var items := []
				for x in p["pills"]: items.append([x["name"], x])
				items.append(["That's enough for today", null])
				var pick = await choose(items)
				if pick == null: break
				mall.take_pill(girl, pick)
				draw_girl()
			await say(p.get("bye"))
		where = next


# ---- a shop: racks, catalogue photos, colours, toggles ----
signal shop_done
var r := 0
var page := 0
var open_pick = null  # the colour slot whose picker is unfolded
var shop_place: Dictionary


func shop(place: Dictionary) -> void:
	shop_place = place
	r = 0
	page = 0
	open_pick = null
	build()
	if auto: auto_shop(place)
	await shop_done


func changed() -> void:
	build()
	draw_girl()


func btn(parent: Control, text: String, act: Callable, on := false) -> Button:
	var b := Button.new()
	b.text = text
	if on: b.add_theme_stylebox_override("normal", make_box(Color(0.78, 0.31, 0.59, 0.9)))
	b.pressed.connect(act)
	parent.add_child(b)
	return b


func build() -> void:
	var place := shop_place
	for c in panel.get_children(): c.queue_free()
	var racks: Array = place["racks"]
	var rack: Dictionary = racks[r]
	var n := mall.count(rack)
	var pages := (n + PER_PAGE - 1) / PER_PAGE
	# the panel scrolls when an unfolded colour picker makes it taller than the screen
	var scroll := ScrollContainer.new()
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	scroll.custom_minimum_size = Vector2(0, 580)
	panel.add_child(scroll)
	var v := VBoxContainer.new()
	v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	v.add_theme_constant_override("separation", 8)
	scroll.add_child(v)
	var tabs_row := HFlowContainer.new()
	v.add_child(tabs_row)
	for k in racks.size():
		btn(tabs_row, racks[k]["name"], func(): r = k; page = 0; open_pick = null; build(), k == r)
	if not rack.has("dye"):
		var row := HBoxContainer.new()
		v.add_child(row)
		btn(row, "‹", func(): page = (page + pages - 1) % pages; build()).custom_minimum_size = Vector2(36, 120)
		var grid := GridContainer.new()
		grid.columns = 4
		row.add_child(grid)
		var cur := mall.current(girl, rack)
		for i in range(page * PER_PAGE, mini(n, page * PER_PAGE + PER_PAGE)):
			var b := btn(grid, "", func(): mall.apply(girl, rack, i); changed(), i == cur)
			b.custom_minimum_size = Vector2(PHOTO + 8, PHOTO + 8)
			var img := TextureRect.new()
			img.position = Vector2(4, 4)
			img.size = Vector2(PHOTO, PHOTO)
			img.mouse_filter = Control.MOUSE_FILTER_IGNORE
			b.add_child(img)
			var key: String = "p" + JSON.stringify(girl) + place["id"] + rack["name"] + str(i) + str(undressed)
			picture(key, mall.photo_spec(girl, place, rack, i, PHOTO, undressed), false, func(t):
				if is_instance_valid(img): img.texture = t)
		btn(row, "›", func(): page = (page + 1) % pages; build()).custom_minimum_size = Vector2(36, 120)
	if not rack.has("fixed") and not rack.has("dye") and not rack.has("presets"):
		var row := HBoxContainer.new()
		v.add_child(row)
		btn(row, "Take off" if mall.worn(girl, rack) else "Put on", func(): mall.toggle(girl, rack); changed())
	# colours: one button per colour slot unfolds Godot's colour picker (alpha below full makes the item
	# see-through, showing what it covers), with the scenario's palette as its swatches
	var colours := HBoxContainer.new()
	colours.add_theme_constant_override("separation", 14)
	var rows := mall.color_rows(rack)
	if not rows.is_empty(): v.add_child(colours)
	var picker_row: ColorPicker = null
	for slot in rows:
		var now = mall.first_set(mall.slot_colors(girl, rack, slot))
		if now == null: now = mall.palette(rack)[0] if not mall.palette(rack).is_empty() else "FFFFFF"
		var first: bool = slot == null or slot == 0
		var key: String = "%s/%s" % [rack["name"], slot]
		var label := "Dye" if rack.has("dye") else ("Colour" if first else "Colour %d" % (slot + 1))
		btn(colours, label, func(): open_pick = null if open_pick == key else key; build(), open_pick == key)
		var swatch := StyleBoxFlat.new()
		swatch.bg_color = Color(now)
		var chip := Panel.new()
		chip.custom_minimum_size = Vector2(30, 30)
		chip.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		chip.add_theme_stylebox_override("panel", swatch)
		colours.add_child(chip)
		if open_pick != key: continue
		var picker := ColorPicker.new()
		picker.color = Color(now)
		picker.edit_alpha = not rack.has("dye")
		picker.picker_shape = ColorPicker.SHAPE_NONE
		picker.color_mode = ColorPicker.MODE_HSV
		picker.sampler_visible = false
		picker.color_modes_visible = false
		picker.hex_visible = false
		picker.presets_visible = true
		picker.custom_minimum_size = Vector2(420, 0)
		for hex in mall.palette(rack): picker.add_preset(Color(hex))
		var wait := Timer.new()
		wait.one_shot = true
		wait.wait_time = 0.3
		picker.add_child(wait)
		wait.timeout.connect(func():
			var c := picker.color
			mall.paint(girl, rack, c.to_html(false).to_upper(), slot, int(round(c.a * 255)))
			swatch.bg_color = c
			draw_girl())
		picker.color_changed.connect(func(_c): wait.start())
		picker_row = picker
	if picker_row != null: v.add_child(picker_row)
	if place.has("animations"):
		var a: Dictionary = place["animations"]
		var row := HBoxContainer.new()
		v.add_child(row)
		for mv in a["moves"]:
			var mv_name: String = mv["name"]
			btn(row, mv_name, func(): anim = null if anim == mv_name else mv_name; changed(), anim == mv_name)
		btn(row, "Blink", func(): blink = not blink; changed(), blink)
		var fr := HBoxContainer.new()
		v.add_child(fr)
		for f in a["fps"]:
			var fi := int(f)
			btn(fr, "%d fps" % fi, func(): fps = fi; changed(), fps == fi)
	var foot := HBoxContainer.new()
	v.add_child(foot)
	if place.has("undress"):
		btn(foot, place["undress"]["off"] if undressed else place["undress"]["on"], func(): undressed = not undressed; changed())
	btn(foot, "Done", func(): panel.visible = false; shop_done.emit())
	panel.visible = true


func auto_shop(place: Dictionary) -> void:
	await wait_idle()
	var racks: Array = place["racks"]
	if place.has("animations"):
		anim = "Wave"
		changed()
		await wait_idle()
		for k in 6:
			shot("wave%d.png" % k)
			print("autotest: loop %d frames, t %.2f" % [loop["frames"].size(), loop["t"]])
			await get_tree().create_timer(0.13).timeout
	else:
		mall.apply(girl, racks[0], 5)
		for rk in racks:
			if rk.has("dye"):
				mall.paint(girl, rk, "E04080", null)
				break
		# a see-through blazer: the vest and shirt under it show
		if mall.places.has("boutique"): mall.set_alpha(girl, mall.places["boutique"]["racks"][0], 0, 64)
		changed()
		await wait_idle()
	shot(place["id"] + ".png")
	print("autotest: ", place["id"], " done, error '", uki.last_error(), "'")
	panel.visible = false
	shop_done.emit()

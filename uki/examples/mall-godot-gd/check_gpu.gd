# Headless check of the GDExtension's graphics card path:
#   godot --headless --path uki/examples/mall-godot-gd --script res://check_gpu.gd
# Adds a pattern tile from an SVG file, renders the default character on the CPU and on the card, then keeps her
# layers and re-mixes a see-through item.
extends SceneTree


func _init() -> void:
	var uki := Uki.new()
	if not uki.load_packs(PackedStringArray(["res://uki/kkl.ukpack"])):
		printerr("load: ", uki.last_error())
		quit(1)
		return
	# a pattern tile straight from an SVG file (no add-on pack)
	var tile := FileAccess.open("user://dots.svg", FileAccess.WRITE)
	tile.store_string('<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><g id="color1_0"><circle cx="3" cy="3" r="2.2" fill="#fff"/></g></svg>')
	tile.close()
	if not uki.add_pattern("game:dots", "user://dots.svg", 0, 0):
		printerr("add_pattern: ", uki.last_error())
		quit(1)
		return
	# dots in the skirt's second colour over its first (the default skirt has both alike: pick two)
	var skirt := {"copies": uki.info()["default_copies"], "colors": {"Skirt": ["283C5A", "FAFAFA", null]}}
	var plain: Image = uki.render_image(skirt, {"scale": 1.0})
	skirt["patterns"] = [{"tab": "Skirt", "slot": 0, "pattern": "game:dots"}]
	var dotted: Image = uki.render_image(skirt, {"scale": 1.0})
	print("pattern: ", uki.info()["patterns"], ", picture changed: ", plain.get_data() != dotted.get_data())
	var ch := {"copies": uki.info()["default_copies"]}
	var opt := {"scale": 2.0}
	var t := Time.get_ticks_usec()
	var cpu: Image = uki.render_image(ch, opt)
	var cpu_ms := (Time.get_ticks_usec() - t) / 1000.0
	if not uki.use_gpu(true):
		printerr("no graphics card: ", uki.last_error())
		quit(1)
		return
	print("card: ", uki.gpu_info())
	uki.render_image(ch, opt)
	t = Time.get_ticks_usec()
	var gpu: Image = uki.render_image(ch, opt)
	var gpu_ms := (Time.get_ticks_usec() - t) / 1000.0
	var off := 0
	for y in cpu.get_height():
		for x in cpu.get_width():
			var a := cpu.get_pixel(x, y)
			var b := gpu.get_pixel(x, y)
			if maxf(maxf(absf(a.r - b.r), absf(a.g - b.g)), maxf(absf(a.b - b.b), absf(a.a - b.a))) > 16.0 / 255.0: off += 1
	print("cpu %s %.1f ms, card %s %.1f ms, pixels off >16: %d" % [cpu.get_size(), cpu_ms, gpu.get_size(), gpu_ms, off])
	var owners := uki.keep_layers(ch, opt)
	print("owners: ", owners)
	t = Time.get_ticks_usec()
	var m: Image
	for a in [0.0, 0.3, 0.6, 1.0]:
		m = uki.mix({"Jacket": a})
	print("mix %s, %.1f ms each" % [m.get_size(), (Time.get_ticks_usec() - t) / 4000.0])
	var dir := OS.get_environment("GPU_SHOTS")
	if dir != "":
		cpu.save_png(dir.path_join("godot_cpu.png"))
		gpu.save_png(dir.path_join("godot_gpu.png"))
		uki.mix({"Jacket": 0.3}).save_png(dir.path_join("godot_mix.png"))
	quit(0 if m != null and gpu != null else 1)

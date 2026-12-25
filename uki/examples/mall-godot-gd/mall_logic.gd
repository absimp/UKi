# Mall Day game rules over UKi: the GDScript twin of mall-godot/MallLogic.cs, mall-renpy/game/mall_logic.py and
# mall-twine/src/mall_logic.js. The girl is a plain UKi character Dictionary; pictures are render requests
# ([character, options]).
class_name MallLogic
extends RefCounted

var info: Dictionary
var data: Dictionary
var places := {}
var tabs := {}
var sliders := {}
var families := {}
## the sprite is drawn this many times the scenario's size, so it stays sharp when the window is big
var sprite_detail := 2.0


func _init(pack_info: Dictionary, scenario: Dictionary) -> void:
	info = pack_info
	data = scenario
	for p in data["places"]: places[p["id"]] = p
	for t in info["tabs"]: tabs[t["name"]] = t
	for s in info["sliders"]: sliders[s["name"]] = s
	for a in info["accessories"]: families[a["name"]] = a


static func strings(v) -> Array:
	return [] if v == null else Array(v)


static func get_or(d, k: String, fallback = null):
	return d[k] if d is Dictionary and d.has(k) and d[k] != null else fallback


# ---- the girl ----
func new_girl() -> Dictionary:
	return {"options": {}, "worn": {}, "settings": {}, "colors": {}, "sliders": {},
		"copies": info["default_copies"].duplicate(true)}


func palette(rack: Dictionary) -> Array:
	var p = get_or(rack, "palette")
	if p == null: return []
	if p is String: return Array(data["palettes"][p])
	return Array(p)


## colour slots that get a swatch row (null = a dye's own slots)
func color_rows(rack: Dictionary) -> Array:
	if palette(rack).is_empty(): return []
	if rack.has("dye"): return [null]
	if rack.has("family"): return [0]
	var n := maxi(1, int(tabs[rack["tabs"][0]]["slots"]))
	return range(n)


func count(rack: Dictionary) -> int:
	if rack.has("presets"): return rack["presets"].size()
	if rack.has("family"): return int(families[rack["family"]]["count"]) + 1  # 0 = none
	return int(tabs[rack["tabs"][0]]["count"])


func tab_option(girl: Dictionary, t: String) -> int:
	return int(girl["options"][t]) if girl["options"].has(t) else int(tabs[t]["default"])


func slider_value(girl: Dictionary, s: String) -> int:
	return int(girl["sliders"][s]) if girl["sliders"].has(s) else int(sliders[s]["default"])


func current(girl: Dictionary, rack: Dictionary) -> int:
	if rack.has("presets"):
		var ps: Array = rack["presets"]
		for i in ps.size():
			var all := true
			for k in get_or(ps[i], "sliders", {}):
				if slider_value(girl, k) != int(ps[i]["sliders"][k]): all = false
			if all: return i
		return -1
	if rack.has("family"):
		for c in girl["copies"]:
			if c["family"] == rack["family"]: return int(c["option"]) + 1
		return 0
	return tab_option(girl, rack["tabs"][0])


func worn(girl: Dictionary, rack: Dictionary) -> bool:
	if rack.has("presets"): return true
	if rack.has("family"): return current(girl, rack) > 0
	var t: String = rack["tabs"][0]
	if girl["worn"].has(t): return bool(girl["worn"][t])
	if girl["options"].has(t): return int(girl["options"][t]) != int(tabs[t]["default"])
	return bool(tabs[t]["worn"])


func apply(girl: Dictionary, rack: Dictionary, i: int) -> void:
	if rack.has("presets"):
		var p: Dictionary = rack["presets"][i]
		for k in get_or(p, "sliders", {}): girl["sliders"][k] = int(p["sliders"][k])
		for k in get_or(p, "options", {}): girl["options"][k] = int(p["options"][k])
		return
	if rack.has("family"):
		var fam: String = rack["family"]
		var old := []
		var arr := []
		for c in girl["copies"]:
			if c["family"] == fam: old.append(c.duplicate(true))
			else: arr.append(c.duplicate(true))
		if i > 0:
			var c = old[0] if not old.is_empty() else null
			if c == null:
				for d in info["default_copies"]:
					if d["family"] == fam:
						c = d.duplicate(true)
						break
			if c == null:
				var f: Dictionary = families[fam]
				c = {"family": fam, "attach": int(f["default_attach"]), "depth": int(f["default_depth"]), "sides": 0,
					"sliders": {}, "colors": [null, null, null]}
			c["option"] = i - 1
			arr.append(c)
		girl["copies"] = arr
		return
	for t in strings(get_or(rack, "tabs")) + strings(get_or(rack, "with")): girl["worn"][t] = true
	var set_: Dictionary = get_or(rack, "set", {})
	for k in set_:
		girl["options"][k] = int(set_[k])
		girl["worn"][k] = true
	for t in strings(get_or(rack, "tabs")): girl["options"][t] = i


func toggle(girl: Dictionary, rack: Dictionary) -> void:
	if rack.has("family"):
		apply(girl, rack, 0 if worn(girl, rack) else 1)
		return
	var w := not worn(girl, rack)
	for t in strings(get_or(rack, "tabs")): girl["worn"][t] = w


func rack_families(rack: Dictionary) -> Array:
	var fams := strings(get_or(rack, "families"))
	if rack.has("family"): fams.append(rack["family"])
	return fams


func slot_colors(girl: Dictionary, rack: Dictionary, slot) -> Array:
	var k: int = slot if slot != null else (int(rack["slots"][0]) if rack.has("slots") else 0)
	var out := []
	for t in strings(get_or(rack, "tabs")):
		out.append(girl["colors"][t][k] if girl["colors"].has(t) else null)
	var fams := rack_families(rack)
	for c in girl["copies"]:
		if c["family"] in fams: out.append(c["colors"][k] if get_or(c, "colors") != null else null)
	return out


func first_set(list: Array):
	for x in list:
		if x != null: return x
	return null


## opacity (0..255) of a rack's colour slot: the AA of an RRGGBBAA colour, 255 when solid or unset
func alpha_of(girl: Dictionary, rack: Dictionary, slot) -> int:
	var h = first_set(slot_colors(girl, rack, slot))
	return h.substr(6).hex_to_int() if h != null and h.length() == 8 else 255


## make a colour slot see-through, keeping its colour (the rack's first swatch when none is picked)
func set_alpha(girl: Dictionary, rack: Dictionary, slot, a: int) -> void:
	var b = first_set(slot_colors(girl, rack, slot))
	if b == null and not palette(rack).is_empty(): b = palette(rack)[0]
	if b != null: paint(girl, rack, b.substr(0, 6), slot, a)


## the items (tabs and "family:n" copies) wearing a see-through colour
static func see_through(girl: Dictionary) -> Array:
	var clear := func(cs) -> bool:
		if cs == null: return false
		for x in cs:
			if x != null and x.length() == 8 and not x.to_upper().ends_with("FF"): return true
		return false
	var s := []
	for k in girl["colors"]:
		if clear.call(girl["colors"][k]): s.append(k)
	var n := {}
	for c in girl["copies"]:
		var f: String = c["family"]
		n[f] = n[f] + 1 if n.has(f) else 0
		if clear.call(get_or(c, "colors")): s.append("%s:%d" % [f, n[f]])
	return s


func paint(girl: Dictionary, rack: Dictionary, hex: String, slot, alpha = null) -> void:
	var a: int = alpha if alpha != null else alpha_of(girl, rack, slot)
	hex = hex.substr(0, 6) + ("%02X" % a if a < 255 else "")
	var slots := []
	if slot == null:
		slots = rack["slots"].map(func(x): return int(x)) if rack.has("slots") else [0]
	else:
		slots = [slot]
	for t in strings(get_or(rack, "tabs")):
		var c: Array = girl["colors"][t].duplicate() if girl["colors"].has(t) else [null, null, null]
		var ks := slots
		var ts = get_or(rack, "tab_slots")
		if slot == null and ts != null and ts.has(t): ks = ts[t].map(func(x): return int(x))
		for k in ks: c[k] = hex
		girl["colors"][t] = c
		var wear_opt := rack.has("wear_option")
		if wear_opt and not (girl["worn"].has(t) and girl["worn"][t]): girl["options"][t] = int(rack["wear_option"])
		if not rack.has("dye") or wear_opt: girl["worn"][t] = true
	var fams := rack_families(rack)
	for c in girl["copies"]:
		if not c["family"] in fams: continue
		var cols: Array = c["colors"].duplicate() if get_or(c, "colors") != null else [null, null, null]
		for k in slots: cols[k] = hex
		c["colors"] = cols


func take_pill(girl: Dictionary, pill: Dictionary) -> void:
	if pill.has("tab"):
		var t: String = pill["tab"]
		girl["options"][t] = clampi(tab_option(girl, t) + int(pill["step"]), 0, int(tabs[t]["count"]) - 1)
		return
	var s: String = pill["slider"]
	girl["sliders"][s] = clampi(slider_value(girl, s) + int(pill["step"]), 0, int(sliders[s]["range"]))


# ---- animation: the game samples keys over time; UKi draws single frames ----
func pose_at(girl: Dictionary, move, t: float, blink) -> Dictionary:
	var g := girl.duplicate(true)
	if move != null:
		var keys: Array = move["keys"]
		var t0 := fmod(t, float(move["length"]))
		for i in keys.size() - 1:
			var ta := float(keys[i][0])
			var tb := float(keys[i + 1][0])
			if ta <= t0 and t0 <= tb:
				var f := 0.0 if tb == ta else (t0 - ta) / (tb - ta)
				var a: Dictionary = keys[i][1]
				var b: Dictionary = keys[i + 1][1]
				for k in a:
					var va := float(a[k])
					var vb := float(b[k]) if b.has(k) else va
					g["sliders"][k] = int(round(va + (vb - va) * f))
				break
	if blink != null:
		var every := float(blink["every"])
		var length := float(blink["length"])
		var ph := fmod(t, every) - (every - length)  # blink at the end of the cycle
		if ph >= 0:
			var f := 1.0 - absf(ph / length * 2.0 - 1.0)
			var v := int(round(float(blink["open"]) + (float(blink["closed"]) - float(blink["open"])) * f))
			for s in strings(blink["slider"]): g["sliders"][s] = v
	return g


func loop_length(move, blink) -> float:
	var m := float(move["length"]) if move != null else 0.0
	if blink == null: return m if m > 0 else 1.0
	if m == 0: return float(blink["every"])
	var n := 1
	while n * m < float(blink["every"]) - 1e-6: n += 1
	return n * m


# ---- pictures (render requests: [character, options]) ----
func hidden(place, undressed: bool) -> Array:
	if place != null and place.has("undress") and undressed: return Array(place["undress"]["tabs"])
	return []


func sprite_spec(girl: Dictionary, place, undressed: bool) -> Array:
	var sp: Dictionary = data["sprite"]
	var c: Dictionary = sp["canvas"]
	var k := sprite_detail
	return [girl, {"scale": float(sp["scale"]) * k, "hide": hidden(place, undressed),
		"canvas": {"width": int(float(c["width"]) * k), "height": int(float(c["height"]) * k),
			"x": float(c["x"]) * k, "y": float(c["y"]) * k}}]


func mannequin(girl, with_tabs: Array) -> Dictionary:
	var m: Dictionary = data["mannequin"]
	var g := {"options": m["options"].duplicate(true), "worn": {}, "settings": {}, "colors": m["colors"].duplicate(true),
		"sliders": {}, "copies": []}
	var wear := strings(get_or(m, "wear"))
	for t in info["tabs"]:
		if t["switch"]: g["worn"][t["name"]] = t["name"] in wear
	for t in with_tabs:
		g["worn"][t] = true
		if girl != null and girl["options"].has(t): g["options"][t] = int(girl["options"][t])
		if girl != null and girl["colors"].has(t): g["colors"][t] = girl["colors"][t].duplicate()
	return g


func photo_spec(girl: Dictionary, place: Dictionary, rack: Dictionary, i: int, size: int, undressed: bool) -> Array:
	var view: Dictionary = data["views"][get_or(rack, "view", "full")]
	var focus := {"node": view["node"], "size": float(view["size"]), "dx": float(get_or(view, "dx", 0)),
		"dy": float(get_or(view, "dy", 0))}
	var scale := size / float(focus["size"])
	if get_or(place, "photos") == "girl":
		var g := girl.duplicate(true)
		apply(g, rack, i)
		return [g, {"scale": scale, "padding": 0, "focus": focus,
			"hide": hidden(place, undressed or rack.has("undressed"))}]
	var mq := mannequin(girl, strings(get_or(rack, "with")))
	var mc: Dictionary = get_or(rack, "mannequin_colors", {})
	for k in mc: mq["colors"][k] = mc[k].duplicate()
	apply(mq, rack, i)
	var m: Dictionary = data["mannequin"]
	var keep := strings(get_or(rack, "keep_nodes"))
	var nodes := strings(get_or(m, "hide_nodes"))
	for n in strings(get_or(m, "hair_nodes")):
		if not n in keep: nodes.append(n)
	return [mq, {"scale": scale, "padding": 0, "focus": focus, "hide_nodes": nodes}]

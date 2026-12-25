//! UKi for Godot 4 (GDExtension). One class, `Uki` (RefCounted):
//!
//! ```gdscript
//! var uki := Uki.new()
//! if not uki.load_packs(["res://uki/kkl.ukpack", "user://packs"]):   # base pack, then add-ons (files or folders)
//!     push_error(uki.last_error())
//! var ch := {"options": {"Hair": 3}}                                 # a character: Dictionary or JSON text
//! $Sprite2D.texture = uki.render_texture(ch, {"scale": 0.5})
//! for l in uki.render_layers(ch, {})["layers"]:                     # clothes as separate layers
//!     add_layer(l.texture, Vector2(l.x, l.y), l.owner)
//! ```
//!
//! Characters and options are the same JSON as every other wrapper (`uki/release/docs`). Renders run on the
//! calling thread (the engine itself uses all cores); a game can call them from a WorkerThreadPool task.

use godot::classes::image::Format;
use godot::classes::{DirAccess, FileAccess, IRefCounted, Image, ImageTexture, Json, Marshalls, ProjectSettings, RefCounted};
use godot::prelude::*;
use serde_json::{json, Value};
use uki_engine::Engine;
use uki::Handle;

struct UkiExtension;

#[gdextension]
unsafe impl ExtensionLibrary for UkiExtension {}

/// A UKi engine: one loaded base pack plus its stacked add-ons.
#[derive(GodotClass)]
#[class(base = RefCounted)]
pub struct Uki {
    handle: Option<Handle>,
    error: String,
    report: Value,
    gpu: Option<uki_gpu::GpuRenderer>,
    kept: Option<uki::gpu::GpuLayers>,
    base: Base<RefCounted>,
}

#[godot_api]
impl IRefCounted for Uki {
    fn init(base: Base<RefCounted>) -> Self {
        Uki { handle: None, error: String::new(), report: Value::Null, gpu: None, kept: None, base }
    }
}

/// A character or options argument: a Dictionary (or Array) is turned into JSON text, a String is used as is.
fn json_text(v: &Variant) -> String {
    match v.get_type() {
        VariantType::NIL => "{}".into(),
        VariantType::STRING | VariantType::STRING_NAME => v.to_string(),
        // Godot keeps every number as a float and writes 3 as "3.0"; the engine reads whole numbers as integers
        _ => match serde_json::from_str::<Value>(&Json::stringify(v).to_string()) {
            Ok(mut j) => {
                whole_numbers(&mut j);
                j.to_string()
            }
            Err(_) => Json::stringify(v).to_string(),
        },
    }
}

fn whole_numbers(v: &mut Value) {
    match v {
        Value::Number(n) => {
            if let Some(f) = n.as_f64().filter(|f| n.is_f64() && f.fract() == 0.0 && f.abs() < 9e15) {
                *v = json!(f as i64);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(whole_numbers),
        Value::Object(o) => o.values_mut().for_each(whole_numbers),
        _ => {}
    }
}

fn value(v: &Variant) -> Result<Value, String> {
    serde_json::from_str(&json_text(v)).map_err(|e| e.to_string())
}

/// JSON text as a Godot value (Dictionary, Array...).
fn to_variant(text: &str) -> Variant {
    Json::parse_string(text)
}

fn image(width: u32, height: u32, rgba: &[u8]) -> Option<Gd<Image>> {
    if width == 0 || height == 0 {
        return None;
    }
    Image::create_from_data(width as i32, height as i32, false, Format::RGBA8, &PackedByteArray::from(rgba))
}

fn global(path: &str) -> String {
    ProjectSettings::singleton().globalize_path(path).to_string()
}

#[godot_api]
impl Uki {
    /// Load the base pack (first path, a `.ukpack`), then stack the rest: packed add-ons or add-on folders (a folder
    /// with a `pack.json` is one add-on, any other folder is a packs folder with an optional `load-order.txt`).
    /// res:// and user:// paths work; folders must be real folders (not inside an exported .pck). False on failure
    /// (see `last_error`); add-on problems do not fail the load, they are in `stack_report()`.
    #[func]
    fn load_packs(&mut self, paths: PackedStringArray) -> bool {
        let paths: Vec<String> = paths.as_slice().iter().map(|p| p.to_string()).collect();
        let Some(first) = paths.first() else { return self.fail("load_packs: no pack given") };
        let bytes = FileAccess::get_file_as_bytes(first.as_str());
        if bytes.is_empty() {
            return self.fail(&format!("cannot read pack {first}"));
        }
        // the built-in add-ons (UKiAddons: preset patterns) come along
        let engine = match uki::builtin::engine_with_builtins(bytes.as_slice()) {
            Ok(e) => e,
            Err(e) => return self.fail(&format!("{first}: {e}")),
        };
        self.handle = Some(Handle::new(engine));
        self.kept = None;
        self.report = Value::Null;
        for p in &paths[1..] {
            if !self.add_pack_path(p) {
                return false;
            }
        }
        self.error.clear();
        true
    }

    /// Stack one more add-on (packed file or folder) onto the loaded pack. False on failure (see `last_error`).
    #[func]
    fn add_pack(&mut self, path: GString) -> bool {
        self.add_pack_path(&path.to_string())
    }

    /// A pattern tile from an SVG or PNG file (res://, user:// or a disk path), no add-on pack needed. Characters
    /// then use it: `"patterns": [{"tab": "Skirt", "slot": 0, "pattern": id, "scale": 1, "angle": 0, "x": 0, "y": 0}]`.
    /// Pieces with ids color0_0 / color1_0 / color2_0 take the item's colours. width / height (the repeat cell): 0 =
    /// the file's own size. False on failure (see `last_error`).
    #[func]
    fn add_pattern(&mut self, id: GString, path: GString, width: f32, height: f32) -> bool {
        let path = path.to_string();
        let bytes = FileAccess::get_file_as_bytes(path.as_str());
        if bytes.is_empty() {
            return self.fail(&format!("cannot read pattern {path}"));
        }
        let png = path.to_ascii_lowercase().ends_with(".png");
        let data = if png {
            format!("data:image/png;base64,{}", Marshalls::singleton().raw_to_base64(&bytes))
        } else {
            String::from_utf8_lossy(bytes.as_slice()).into_owned()
        };
        let file = if png { "tile.png" } else { "tile.svg" };
        let req = json!({ "id": id.to_string(), "file": file, "data": data, "width": width, "height": height }).to_string();
        let Some(h) = self.handle.as_mut() else { return self.fail("add_pattern: load a pack first") };
        match uki::add_pattern(h, &req) {
            Ok(_) => {
                self.kept = None;
                true
            }
            Err(e) => self.fail(&format!("{path}: {e}")),
        }
    }

    /// The report of the last add-on stacking: {loaded, skipped, conflicts, errors, items} (see the C# AddPacks).
    #[func]
    fn stack_report(&self) -> Variant {
        to_variant(&self.report.to_string())
    }

    /// True once a pack is loaded.
    #[func]
    fn is_loaded(&self) -> bool {
        self.handle.is_some()
    }

    /// The last error as text ("" when none).
    #[func]
    fn last_error(&self) -> GString {
        GString::from(self.error.as_str())
    }

    /// What the pack offers: {tabs, sliders, accessories, default_copies, menu, layer_items, ...}.
    #[func]
    fn info(&self) -> Variant {
        match &self.handle {
            Some(h) => to_variant(&uki::pack_info(&h.engine).to_string()),
            None => Variant::nil(),
        }
    }

    /// The character as an Image (straight-alpha RGBA8). Options as every wrapper: scale, padding, hide, hide_nodes,
    /// focus, canvas, alpha, see_through. Null on failure (see `last_error`).
    #[func]
    fn render_image(&mut self, character: Variant, options: Variant) -> Option<Gd<Image>> {
        let (c, o) = (json_text(&character), json_text(&options));
        let r = match (self.handle.as_ref(), self.gpu.as_mut()) {
            (None, _) => Err("no pack loaded".to_string()),
            (Some(h), Some(g)) => uki::gpu::render(g, &h.engine, &c, &o),
            (Some(h), None) => uki::prepare(&h.engine, &c, &o).map(|(ch, opt, ov)| uki::picture(&h.engine, &ch, &opt, &ov)),
        }
        .and_then(|img| image(img.width, img.height, &img.rgba).ok_or_else(|| "empty picture".to_string()));
        self.ok(r)
    }

    /// Draw `render_image` / `render_texture` / `mix` on the graphics card (true) or the CPU (false). Returns whether
    /// the card is in use (false when there is none). Same pictures; edges may differ slightly.
    #[func]
    fn use_gpu(&mut self, on: bool) -> bool {
        if !on {
            self.gpu = None;
        } else if self.gpu.is_none() {
            match uki::gpu::open() {
                Ok(g) => self.gpu = Some(g),
                Err(e) => {
                    self.fail(&e);
                }
            }
        }
        self.gpu.is_some()
    }

    /// The card in use: {adapter, samples}, or null.
    #[func]
    fn gpu_info(&self) -> Variant {
        self.gpu.as_ref().map(|g| to_variant(&uki::gpu::info(g))).unwrap_or_default()
    }

    /// Build a character's layers once and keep them, so `mix` can redraw her with other item opacities fast.
    /// Returns the items that own layers ("Tab" or "family:n"): the keys `mix` takes. Empty on failure.
    #[func]
    fn keep_layers(&mut self, character: Variant, options: Variant) -> PackedStringArray {
        let (c, o) = (json_text(&character), json_text(&options));
        let r = self.engine().and_then(|e| uki::gpu::layers(e, &c, &o).map(|l| (uki::gpu::owners(e, &l), l)));
        match self.ok(r) {
            Some((owners, l)) => {
                self.kept = Some(l);
                owners.iter().map(|x| GString::from(x.as_str())).collect()
            }
            None => PackedStringArray::new(),
        }
    }

    /// The kept layers with item opacities ({"Jacket": 0.3}; 0 = off, between = see-through, missing = 1), in the
    /// layers' whole frame. Needs `use_gpu(true)`. Null on failure.
    #[func]
    fn mix(&mut self, opacity: Variant) -> Option<Gd<Image>> {
        let a = json_text(&opacity);
        let r = match (self.gpu.as_mut(), self.kept.as_ref(), self.handle.as_ref()) {
            (Some(g), Some(l), Some(h)) => uki::gpu::mix(g, &h.engine, l, &a),
            (None, _, _) => Err("mix needs use_gpu(true)".into()),
            _ => Err("no layers kept (keep_layers first)".into()),
        };
        self.ok(r).and_then(|img| image(img.width, img.height, &img.rgba))
    }

    /// `render_image` as an ImageTexture, ready for a Sprite2D or TextureRect.
    #[func]
    fn render_texture(&mut self, character: Variant, options: Variant) -> Option<Gd<ImageTexture>> {
        self.render_image(character, options).and_then(|i| ImageTexture::create_from_image(&i))
    }

    /// The picture as layers, bottom first: {width, height, origin: Vector2, layers: [{z, owner, under, blend, x, y,
    /// image, texture}]}. `owner` null = body; a layer with `under` holds what those items hide (show it when one is
    /// see-through or torn). Options as `render_image` plus `layers` (list of tabs / accessory families).
    #[func]
    fn render_layers(&mut self, character: Variant, options: Variant) -> VarDictionary {
        let (c, o) = (json_text(&character), json_text(&options));
        let r = self.engine().and_then(|e| {
            let (ch, opt, ov) = uki::prepare(e, &c, &o)?;
            let n = e.names();
            let tabs: Vec<String> = match ov["layers"].as_array() {
                Some(l) => l.iter().filter_map(|t| uki::item_internal(n, t.as_str()?)).collect(),
                None => e.layer_items().to_vec(),
            };
            let l = e.render_layers(&ch, &opt, &tabs);
            let mut layers = VarArray::new();
            for (z, x) in l.layers.iter().enumerate() {
                let mut d = VarDictionary::new();
                d.set("z", &(z as i64).to_variant());
                d.set("owner", &x.owner.as_ref().map(|o| uki::item_name(n, o).to_variant()).unwrap_or_default());
                d.set("under", &if x.under.is_empty() { Variant::nil() } else {
                    x.under.iter().map(|u| GString::from(uki::item_name(n, u).as_str())).collect::<PackedStringArray>().to_variant()
                });
                d.set("blend", &if x.blend == uki_format::Blend::Normal { Variant::nil() } else { format!("{:?}", x.blend).to_lowercase().to_variant() });
                d.set("x", &(x.x as i64).to_variant());
                d.set("y", &(x.y as i64).to_variant());
                if let Some(img) = image(x.image.width, x.image.height, &x.image.rgba) {
                    d.set("texture", &ImageTexture::create_from_image(&img).map(|t| t.to_variant()).unwrap_or_default());
                    d.set("image", &img.to_variant());
                }
                layers.push(&d.to_variant());
            }
            let mut out = VarDictionary::new();
            out.set("width", &(l.width as i64).to_variant());
            out.set("height", &(l.height as i64).to_variant());
            out.set("origin", &Vector2::new(l.origin.0, l.origin.1).to_variant());
            out.set("layers", &layers.to_variant());
            Ok(out)
        });
        self.ok(r).unwrap_or_default()
    }

    /// The picture as SVG text (same options; `layers` true or a list gives one group per layer).
    #[func]
    fn render_svg(&mut self, character: Variant, options: Variant) -> GString {
        let (c, o) = (json_text(&character), json_text(&options));
        let r = self.engine().and_then(|e| uki::render_svg(e, &c, &o));
        GString::from(self.ok(r).unwrap_or_default().as_str())
    }

    /// The picture as drawing commands (JSON text, see the release docs "Draw lists") for a game's own drawer.
    #[func]
    fn draw_list(&mut self, character: Variant, options: Variant) -> GString {
        let (c, o) = (json_text(&character), json_text(&options));
        let r = self.engine().and_then(|e| {
            let (ch, opt, _) = uki::prepare(e, &c, &o)?;
            Ok(uki::drawlist::draw_list_json(e, &ch, &opt))
        });
        GString::from(self.ok(r).unwrap_or_default().as_str())
    }

    /// A Kisekae code as a character Dictionary. Null on failure.
    #[func]
    fn import_code(&mut self, code: GString) -> Variant {
        let r = match &self.handle {
            Some(h) => uki::import_code(h, &code.to_string()),
            None => Err("no pack loaded".into()),
        };
        self.ok(r).map(|t| to_variant(&t)).unwrap_or_default()
    }

    /// A character (Dictionary or JSON text) as a Kisekae code ("" on failure).
    #[func]
    fn export_code(&mut self, character: Variant) -> GString {
        let c = json_text(&character);
        let r = match &self.handle {
            Some(h) => uki::export_code(h, &c),
            None => Err("no pack loaded".into()),
        };
        GString::from(self.ok(r).unwrap_or_default().as_str())
    }

    /// The outfit of a character: clothes, accessories, ears, horns, tail, wings, held items and their patterns, as a Dictionary of
    /// the same shape with "kind": "outfit" (README "Saving characters and outfits"). Null on failure.
    #[func]
    fn outfit(&mut self, character: Variant) -> Variant {
        let r = self.engine().and_then(|e| uki::saves::outfit(e, &value(&character)?));
        self.ok(r).map(|v| to_variant(&v.to_string())).unwrap_or_default()
    }

    /// The character in an outfit (or in another character's), as a new Dictionary. add false: its clothes come off
    /// first, it wears exactly the outfit; true: the outfit's items go on in place of the same items, the rest stays.
    #[func]
    fn wear(&mut self, character: Variant, outfit: Variant, add: bool) -> Variant {
        let r = self.engine().and_then(|e| uki::saves::wear(e, &value(&character)?, &value(&outfit)?, add));
        self.ok(r).map(|v| to_variant(&v.to_string())).unwrap_or_default()
    }

    /// A character or outfit as file bytes: a PNG picture with the data inside (an outfit on a gray mannequin; options
    /// as render_image), or options {"format": "json"}. Empty on failure.
    #[func]
    fn save_bytes(&mut self, data: Variant, options: Variant) -> PackedByteArray {
        let r = self.engine().and_then(|e| uki::saves::save(e, &json_text(&data), &json_text(&options)));
        PackedByteArray::from(self.ok(r).unwrap_or_default())
    }

    /// Your own PNG bytes (`Image.save_png_to_buffer()`) with a character or outfit put inside. Empty on failure.
    #[func]
    fn tag_png(&mut self, png: PackedByteArray, data: Variant) -> PackedByteArray {
        let r = self.engine().and_then(|e| uki::saves::tag_png(e, png.as_slice(), &json_text(&data)));
        PackedByteArray::from(self.ok(r).unwrap_or_default())
    }

    /// A saved file's bytes (`FileAccess.get_file_as_bytes`): {kind: "character" | "outfit", data, missing: {packs: [{id,
    /// label}], items}}; `missing` is what the loaded packs do not have (not drawn). Null for any other file.
    #[func]
    fn open_bytes(&mut self, file: PackedByteArray) -> Variant {
        let r = self.engine().and_then(|e| uki::saves::open(e, file.as_slice()));
        self.ok(r).map(|v| to_variant(&v.to_string())).unwrap_or_default()
    }
}

impl Uki {
    fn engine(&self) -> Result<&Engine, String> {
        self.handle.as_ref().map(|h| &h.engine).ok_or_else(|| "no pack loaded".to_string())
    }

    fn fail(&mut self, e: &str) -> bool {
        self.error = e.to_string();
        godot_warn!("UKi: {e}");
        false
    }

    fn ok<T>(&mut self, r: Result<T, String>) -> Option<T> {
        match r {
            Ok(v) => Some(v),
            Err(e) => {
                self.fail(&e);
                None
            }
        }
    }

    fn add_pack_path(&mut self, path: &str) -> bool {
        self.kept = None; // kept layers belong to the old engine
        let Some(h) = self.handle.as_mut() else { return self.fail("add_pack: load a base pack first") };
        let report = if DirAccess::dir_exists_absolute(path) {
            uki::add_packs_folder(h, &global(path))
        } else {
            let bytes = FileAccess::get_file_as_bytes(path);
            if bytes.is_empty() {
                return self.fail(&format!("cannot read add-on {path}"));
            }
            let b64 = Marshalls::singleton().raw_to_base64(&bytes).to_string();
            uki::add_packs(h, &json!({ "packs": [{ "packed": b64 }] }).to_string())
        };
        match report {
            Ok(r) => {
                self.report = serde_json::from_str(&r).unwrap_or(Value::Null);
                true
            }
            Err(e) => self.fail(&format!("{path}: {e}")),
        }
    }
}

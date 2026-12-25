//! The graphics card path in the C interface (desktop builds; the web build draws with `bindings/js/uki_webgl.js`).
//!
//! - `uki_gpu_new` opens the best graphics card (null when there is none: use the CPU calls then).
//! - `uki_gpu_render_rgba`: `uki_render_rgba` drawn on the card (same options, `see_through` included).
//! - Kept layers, for opacity changes without building the character again: `uki_gpu_layers` builds a character's
//!   layers once (on the CPU, ~4 ms), `uki_gpu_mix` draws them with item opacities (on the card, a few ms) as often
//!   as wanted, `uki_gpu_layers_free` drops them.
//!
//! A card handle is used from one thread at a time. It may serve several engines; its caches follow the engine.

use crate::{give, item_internal, item_name, picture_image_bytes, prepare, set_error, text, Handle};
use serde_json::{json, Value};
use std::collections::HashMap;
use uki_engine::{DrawLayers, Engine, Image};
use uki_gpu::GpuRenderer;

/// A character's layers kept for `uki_gpu_mix`.
pub struct GpuLayers {
    pub layers: DrawLayers,
}

/// The best graphics card, or an error when there is none.
pub fn open() -> Result<GpuRenderer, String> {
    GpuRenderer::new().ok_or_else(|| "no usable graphics card (use the CPU render calls)".to_string())
}

/// What the card is: `{"adapter": "<name (backend)>", "samples": 4}`.
pub fn info(gpu: &GpuRenderer) -> String {
    json!({ "adapter": gpu.adapter_name, "samples": gpu.samples }).to_string()
}

/// `render_rgba`'s picture drawn on the card (same options; `see_through` mixed on the card).
pub fn render(gpu: &mut GpuRenderer, engine: &Engine, character_json: &str, options_json: &str) -> Result<Image, String> {
    let (ch, opt, o) = prepare(engine, character_json, options_json)?;
    let items: Vec<(String, f32)> = o["see_through"].as_object().into_iter().flatten()
        .filter_map(|(k, v)| Some((item_internal(engine.names(), k)?, v.as_f64()? as f32))).collect();
    Ok(if items.is_empty() { gpu.render(engine, &ch, &opt) } else { gpu.render_see_through(engine, &ch, &opt, &items) })
}

/// A character's layers for `mix`: options as `layer_draw_lists_json` (`layers`: the tabs / families that get
/// their own layer; left out = the pack's list).
pub fn layers(engine: &Engine, character_json: &str, options_json: &str) -> Result<GpuLayers, String> {
    let (ch, opt, o) = prepare(engine, character_json, options_json)?;
    let n = engine.names();
    let tabs: Vec<String> = match o["layers"].as_array() {
        Some(l) => l.iter().filter_map(|t| item_internal(n, t.as_str()?)).collect(),
        None => engine.layer_items().to_vec(),
    };
    Ok(GpuLayers { layers: engine.layer_draw_lists(&ch, &opt, &tabs) })
}

/// The layers' owners, readable (`"<tab>"` or `"<family>:<n>"`), each once, bottom first: the keys `mix` takes.
pub fn owners(engine: &Engine, l: &GpuLayers) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for o in l.layers.layers.iter().filter_map(|x| x.owner.as_ref()) {
        let r = item_name(engine.names(), o);
        if !out.contains(&r) {
            out.push(r);
        }
    }
    out
}

/// The kept layers drawn with item opacities (`{"<tab or family:n>": 0..1}`, missing = 1; 0 = taken off, between:
/// see-through, showing what the item hides). The layers' whole frame, straight-alpha RGBA.
pub fn mix(gpu: &mut GpuRenderer, engine: &Engine, l: &GpuLayers, alpha_json: &str) -> Result<Image, String> {
    let v: Value = if alpha_json.trim().is_empty() { json!({}) } else { serde_json::from_str(alpha_json).map_err(|e| format!("opacity JSON: {e}"))? };
    let alpha: HashMap<String, f32> = v.as_object().into_iter().flatten()
        .filter_map(|(k, a)| Some((item_internal(engine.names(), k)?, a.as_f64()? as f32))).collect();
    let d = &l.layers;
    let px = gpu.draw_layers(engine, d, &alpha);
    Ok(engine.image_from_premultiplied(d.width.max(1), d.height.max(1), &px, d.origin, None))
}

// ---- C interface ----

fn image_result(r: Result<Image, String>, out_len: *mut usize) -> *mut u8 {
    match r {
        Ok(img) => give(picture_image_bytes(&img), out_len),
        Err(e) => {
            set_error(e);
            unsafe { *out_len = 0 };
            std::ptr::null_mut()
        }
    }
}

/// Open the best graphics card. Null when there is none (see `uki_last_error`).
#[no_mangle]
pub extern "C" fn uki_gpu_new() -> *mut GpuRenderer {
    match open() {
        Ok(g) => Box::into_raw(Box::new(g)),
        Err(e) => {
            set_error(e);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn uki_gpu_free(gpu: *mut GpuRenderer) {
    if !gpu.is_null() {
        drop(Box::from_raw(gpu));
    }
}

/// The card as UTF-8 JSON: `{"adapter", "samples"}`.
#[no_mangle]
pub unsafe extern "C" fn uki_gpu_info(gpu: *const GpuRenderer, out_len: *mut usize) -> *mut u8 {
    give(info(&*gpu).into_bytes(), out_len)
}

/// `uki_render_rgba` drawn on the card: same arguments and result (8-byte header, straight RGBA rows).
#[no_mangle]
pub unsafe extern "C" fn uki_gpu_render_rgba(gpu: *mut GpuRenderer, engine: *const Handle, json: *const u8, json_len: usize, options: *const u8, options_len: usize, out_len: *mut usize) -> *mut u8 {
    image_result(render(&mut *gpu, &(*engine).engine, text(json, json_len), text(options, options_len)), out_len)
}

/// Build a character's layers once for `uki_gpu_mix`. Null on failure. Free with `uki_gpu_layers_free`; they belong
/// to this engine (stacking add-ons makes them stale: build again).
#[no_mangle]
pub unsafe extern "C" fn uki_gpu_layers(engine: *const Handle, json: *const u8, json_len: usize, options: *const u8, options_len: usize) -> *mut GpuLayers {
    match layers(&(*engine).engine, text(json, json_len), text(options, options_len)) {
        Ok(l) => Box::into_raw(Box::new(l)),
        Err(e) => {
            set_error(e);
            std::ptr::null_mut()
        }
    }
}

/// The kept layers' owners as a UTF-8 JSON list (the keys `uki_gpu_mix` takes).
#[no_mangle]
pub unsafe extern "C" fn uki_gpu_layers_owners(engine: *const Handle, layers: *const GpuLayers, out_len: *mut usize) -> *mut u8 {
    give(json!(owners(&(*engine).engine, &*layers)).to_string().into_bytes(), out_len)
}

#[no_mangle]
pub unsafe extern "C" fn uki_gpu_layers_free(layers: *mut GpuLayers) {
    if !layers.is_null() {
        drop(Box::from_raw(layers));
    }
}

/// Draw kept layers with item opacities (UTF-8 JSON `{"<tab or family:n>": 0..1}`, empty = all 1) on the card.
/// Result as `uki_render_rgba` (the layers' whole frame). Null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_gpu_mix(gpu: *mut GpuRenderer, engine: *const Handle, layers: *const GpuLayers, alpha: *const u8, alpha_len: usize, out_len: *mut usize) -> *mut u8 {
    image_result(mix(&mut *gpu, &(*engine).engine, &*layers, text(alpha, alpha_len)), out_len)
}

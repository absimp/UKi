//! Very basic character editor: a local web page over the engine.
//!   editor <pack> [port]   then open http://127.0.0.1:<port>/ (default 8770)
//! The page lists every tab, setting, slider and accessory family of the pack; each change posts the
//! character as JSON to /render and shows the PNG the engine draws.
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

use serde_json::{json, Value};
use uki_engine::{AccessoryCopy, Character, Engine, RenderOptions};
use uki_format::Rgba;

const PAGE: &str = include_str!("editor.html");

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pack_path = a.get(1).expect("usage: editor <pack> [port]");
    let port = a.get(2).map_or(8770, |p| p.parse().unwrap());
    let engine = Engine::from_bytes(&std::fs::read(pack_path).unwrap()).unwrap();
    let mut info = pack_info(&engine);
    // KKL's random-button rules (tools/kkl_random.py) next to the pack, for the Random button
    if let Some(r) = std::path::Path::new(pack_path).parent().map(|d| d.join("random.json")).and_then(|f| std::fs::read_to_string(f).ok()) {
        info["random"] = serde_json::from_str(&r).unwrap_or(Value::Null);
    }
    let info = info.to_string();
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    println!("editor on http://127.0.0.1:{port}/");
    for stream in listener.incoming().flatten() {
        if let Err(e) = serve(stream, &engine, &info) {
            eprintln!("request failed: {e}");
        }
    }
}

fn pack_info(engine: &Engine) -> Value {
    let p = engine.pack();
    let tabs: Vec<Value> = p.tabs.iter().map(|t| json!({
        "name": t.name, "category": t.category, "label": t.label, "count": t.options.len(),
        "default": t.default, "worn": t.worn, "switch": !t.show.is_empty() || t.hide.iter().any(|h| !h.is_empty()),
        "slots": t.color_slots, "part_of": t.part_of,
        "settings": t.settings.iter().map(|s| {
            let mut v: Vec<i32> = s.values.iter().map(|x| x.value).collect();
            if !v.contains(&s.default) { v.push(s.default); }
            v.sort();
            json!({"field": s.field, "default": s.default, "values": v})
        }).collect::<Vec<_>>(),
    })).collect();
    // sliders rules set (arm frame) are hidden; number inputs only rules read (forearm angle) are shown as sliders
    let mut sliders: Vec<Value> = p.sliders.iter().filter(|s| !p.computed.contains(&s.name))
        .map(|s| json!({"name": s.name, "category": s.category, "range": s.range, "default": s.default})).collect();
    for s in &p.inputs {
        if !sliders.iter().any(|x| x["name"] == s.name.as_str()) {
            sliders.push(json!({"name": s.name, "category": s.category, "range": s.range, "default": s.default}));
        }
    }
    let depths = |f: &uki_format::Accessory| {
        let mut d: Vec<i32> = f.attach.iter().flat_map(|a| a.mounts.iter().map(|m| m.depth)).collect();
        d.sort();
        d.dedup();
        d
    };
    let accessories: Vec<Value> = p.accessories.iter().map(|f| json!({
        "name": f.name, "count": f.options.len(), "attach": f.attach.iter().map(|a| a.value).collect::<Vec<_>>(),
        "default_attach": f.default_attach, "default_depth": f.default_depth,
        "depths": depths(f),
        "sliders": f.sliders.iter().map(|s| json!({"name": s.name, "range": s.range, "default": s.default})).collect::<Vec<_>>(),
    })).collect();
    let default_copies: Vec<Value> = p.default_copies.iter().map(|d| json!({"family": d.family, "option": d.option, "attach": d.attach, "depth": d.depth, "sides": d.sides, "sliders": d.sliders, "turn": d.turn, "colors": [null, null, null]})).collect();
    json!({"tabs": tabs, "sliders": sliders, "accessories": accessories, "default_copies": default_copies})
}

fn hex(v: &Value) -> Option<Rgba> {
    let n = u32::from_str_radix(v.as_str()?.trim_start_matches('#'), 16).ok()?;
    Some(Rgba((n >> 16) as u8, (n >> 8) as u8, n as u8, 255))
}

fn colors(v: &Value) -> Vec<Option<Rgba>> {
    let mut c = vec![None; 3];
    for (i, x) in v.as_array().into_iter().flatten().enumerate() {
        if i >= c.len() { c.push(None); }
        c[i] = hex(x);
    }
    c
}

fn character(v: &Value) -> Character {
    let mut ch = Character::default();
    let map = |k: &str| v[k].as_object().cloned().unwrap_or_default();
    for (t, o) in map("options") {
        if let Some(o) = o.as_u64() { ch.options.insert(t, o as u32); }
    }
    for (t, w) in map("worn") {
        if let Some(w) = w.as_bool() { ch.worn.insert(t, w); }
    }
    for (t, s) in map("settings") {
        let e: HashMap<String, i32> = s.as_object().into_iter().flatten().filter_map(|(f, x)| Some((f.clone(), x.as_i64()? as i32))).collect();
        ch.settings.insert(t, e);
    }
    for (t, c) in map("colors") {
        ch.colors.insert(t, colors(&c));
    }
    for (s, x) in map("sliders") {
        if let Some(x) = x.as_i64() { ch.sliders.insert(s, x as i32); }
    }
    for c in v["copies"].as_array().into_iter().flatten() {
        ch.copies.push(AccessoryCopy {
            family: c["family"].as_str().unwrap_or("").to_string(),
            option: c["option"].as_u64().unwrap_or(0) as u32,
            attach: c["attach"].as_i64().map(|x| x as i32),
            depth: c["depth"].as_i64().map(|x| x as i32),
            sides: c["sides"].as_u64().unwrap_or(0) as u8,
            sliders: c["sliders"].as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), x.as_i64()? as i32))).collect(),
            colors: colors(&c["colors"]),
            line_color: None,
            settings: c["settings"].as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), x.as_i64()? as i32))).collect(),
            turn: c["turn"].as_bool().unwrap_or(false),
            ..Default::default()
        });
    }
    ch
}

fn serve(stream: TcpStream, engine: &Engine, info: &str) -> std::io::Result<()> {
    let mut r = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut len = 0;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? <= 2 { break; }
        if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
            len = v.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body)?;
    let path = line.split_whitespace().nth(1).unwrap_or("/");
    let (ctype, data): (&str, Vec<u8>) = match path {
        "/" => ("text/html; charset=utf-8", PAGE.as_bytes().to_vec()),
        "/pack" => ("application/json", info.as_bytes().to_vec()),
        "/render" => {
            let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let scale = v["scale"].as_f64().unwrap_or(1.0) as f32;
            let img = engine.render(&character(&v), &RenderOptions { scale, padding: 8, threads: 0, focus: None, canvas: None });
            ("image/png", img.to_png())
        }
        _ => ("text/plain", b"not found".to_vec()),
    };
    let mut s = stream;
    write!(s, "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", data.len())?;
    s.write_all(&data)?;
    Ok(())
}

//! render <pack> <out.png> [Tab=option ...] [Tab:slot=RRGGBB ...] [scale=N]
//!   [copy=Family/option/attach/depth/sides/Slider:v;Slider:v/RRGGBB;RRGGBB;RRGGBB/turn/line:N;extra:N ...] (accessory copies;
//!   empty fields = defaults)
//!   [canvas=W,H,X,Y] (a fixed picture with the anchor at X, Y)
//! render <pack> --batch: stdin lines "<out.png>\t<arg>\t<arg>..." (pack loaded once; one line "ok <out>" per job)
use std::time::Instant;
use uki_engine::{CanvasSpec, Character, Engine, RenderOptions};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if let Some(n) = std::env::var("UKI_SS").ok().and_then(|v| v.parse().ok()) {
        uki_render::SUPERSAMPLE.store(n, std::sync::atomic::Ordering::Relaxed);
    }
    let t = Instant::now();
    let engine = Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    println!("pack loaded in {:?}", t.elapsed());
    if a[2] == "--batch" {
        use std::io::{BufRead, Write};
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            let line = line.unwrap();
            let mut parts = line.split('\t').filter(|x| !x.is_empty());
            let Some(out) = parts.next() else { continue };
            let args: Vec<String> = parts.map(String::from).collect();
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let (ch, scale, canvas) = character(&engine, &args);
                let img = engine.render(&ch, &RenderOptions { scale, padding: 4, threads: 0, focus: None, canvas });
                std::fs::write(out, img.to_png()).unwrap();
                if std::env::var_os("UKI_ORIGIN").is_some() {
                    println!("origin {} {}", img.origin.0, img.origin.1);
                }
            }));
            println!("{} {out}", if r.is_ok() { "ok" } else { "failed" });
            std::io::stdout().flush().ok();
        }
        return;
    }
    let (ch, scale, canvas) = character(&engine, &a[3..]);
    let opt = RenderOptions { scale, padding: 4, threads: 0, focus: None, canvas };
    let mut img = engine.render(&ch, &opt);
    let t = Instant::now();
    for _ in 0..10 { img = engine.render(&ch, &opt); }
    println!("render {}x{}: {:?} per frame", img.width, img.height, t.elapsed() / 10);
    std::fs::write(&a[2], img.to_png()).unwrap();
}

pub fn character(engine: &Engine, args: &[String]) -> (Character, f32, Option<CanvasSpec>) {
    let mut scale = 1.0;
    let mut canvas = None;
    let rest: Vec<String> = args
        .iter()
        .filter(|kv| {
            if let Some(v) = kv.strip_prefix("scale=") {
                scale = v.parse().unwrap();
                return false;
            }
            if let Some(v) = kv.strip_prefix("canvas=") {
                let n: Vec<f32> = v.split(',').map(|x| x.parse().unwrap()).collect();
                canvas = Some(CanvasSpec { width: n[0] as u32, height: n[1] as u32, x: n[2], y: n[3] });
                return false;
            }
            true
        })
        .cloned()
        .collect();
    (Character::from_args(engine, &rest).unwrap(), scale, canvas)
}

//! Code import/export through the library interface, on saved KKL codes.
//! `codetest <pack> <dir with <id>.json {"code": ...}> [<out dir for exported codes>]`
//! For each code: import -> picture A; the same character in KisekaeImporter's nine-slot scene form -> must
//! equal A; export -> import again -> picture B (round trip; differences are reported with their pixel count).
use std::time::Instant;
use uki::{export_code, import_code, render_png, Handle};

fn pixels(png: &[u8]) -> Vec<u8> {
    let d = png::Decoder::new(std::io::Cursor::new(png));
    let mut r = d.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    let mut v = (info.width as u64).to_le_bytes().to_vec();
    v.extend(buf);
    v
}

fn differ(a: &[u8], b: &[u8]) -> usize {
    if a.len() != b.len() {
        return usize::MAX;
    }
    a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x.iter().zip(y.iter()).any(|(p, q)| p.abs_diff(*q) > 2)).count()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let pack = std::fs::read(&args[1]).unwrap();
    let h = Handle::new(uki_engine::Engine::from_bytes(&pack).unwrap());
    let mut files: Vec<_> = std::fs::read_dir(&args[2]).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x == "json")).collect();
    files.sort();
    let (mut n, mut same_scene, mut same_rt, mut fails) = (0, 0, 0, 0);
    let mut t_import = 0.0;
    for f in &files {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
        let Some(code) = v["code"].as_str() else { continue };
        n += 1;
        let t0 = Instant::now();
        let ch = match import_code(&h, code) {
            Ok(c) => c,
            Err(e) => {
                fails += 1;
                println!("{}: import failed: {e}", f.display());
                continue;
            }
        };
        t_import += t0.elapsed().as_secs_f64();
        let a = pixels(&render_png(&h.engine, &ch, 0.5).unwrap());
        // KisekaeImporter's form: version***character*0*0*0*0*0*0*0*0#/]scene
        let (ver, body) = code.split_once("**").unwrap();
        let scene = format!("{ver}***{body}{}#/]ua1.0.0.0.100_uf0.3.0.0", "*0".repeat(8));
        let b = pixels(&render_png(&h.engine, &import_code(&h, &scene).unwrap(), 0.5).unwrap());
        let ds = differ(&a, &b);
        if ds == 0 { same_scene += 1 } else { println!("{}: scene form differs ({ds} px)", f.display()) }
        let code2 = export_code(&h, &ch).unwrap();
        if let Some(out) = args.get(3) {
            std::fs::create_dir_all(out).unwrap();
            std::fs::write(std::path::Path::new(out).join(f.file_stem().unwrap()).with_extension("txt"), &code2).unwrap();
        }
        let ch2 = import_code(&h, &code2).unwrap();
        let c = pixels(&render_png(&h.engine, &ch2, 0.5).unwrap());
        let dr = differ(&a, &c);
        if dr == 0 { same_rt += 1 } else { println!("{}: round trip differs ({dr} px)", f.display()) }
        if n % 50 == 0 {
            eprintln!("{n}/{}", files.len());
        }
    }
    println!("{n} codes: {fails} failed, scene form identical {same_scene}, round trip identical {same_rt}; import {:.1} ms each", t_import * 1000.0 / n.max(1) as f64);
}

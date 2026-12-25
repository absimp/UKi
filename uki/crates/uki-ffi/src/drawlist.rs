//! Draw lists for games that draw on their own graphics card: the picture as commands (`draw_list_json`) and each
//! pack path as triangles (`path_mesh_json`), made once per pack and reused every frame.
use serde_json::{json, Value};
use uki_engine::{DrawCmd, DrawPaint, Engine};
use uki_format::{Affine, Blend, Spread, Verb};

use lyon_tessellation::{self as lt, geom::point, path::Path as LPath, BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, StrokeOptions, StrokeTessellator, StrokeVertex, VertexBuffers};

fn m6(m: &Affine) -> Value {
    json!(m.0)
}

fn stops(s: &[(f32, [u8; 4])]) -> Value {
    Value::Array(s.iter().map(|(o, c)| json!([o, c[0], c[1], c[2], c[3]])).collect())
}

fn spread(s: Spread) -> &'static str {
    match s {
        Spread::Pad => "pad",
        Spread::Reflect => "reflect",
        Spread::Repeat => "repeat",
    }
}

fn paint(p: &DrawPaint) -> Value {
    match p {
        DrawPaint::Solid(c) => json!({ "solid": c }),
        DrawPaint::Linear { transform, stops: s, spread: sp } => json!({ "linear": { "transform": m6(transform), "stops": stops(s), "spread": spread(*sp) } }),
        DrawPaint::Radial { transform, focal, stops: s, spread: sp } => json!({ "radial": { "transform": m6(transform), "focal": focal, "stops": stops(s), "spread": spread(*sp) } }),
        DrawPaint::Image { shape, image, transform, repeat, smooth, alpha } => json!({ "image": { "shape": shape, "image": image, "transform": m6(transform), "repeat": repeat, "smooth": smooth, "alpha": alpha } }),
    }
}

/// The picture as drawing commands (UTF-8 JSON): `{"width", "height", "origin": [x, y], "cmds": [...]}` with, in
/// drawing order: `{"fill": [shape, path], "transform": [a, b, c, d, e, f], "paint"}`,
/// `{"stroke": [shape, path], "transform", "width", "round", "paint"}`, `{"clip": [[shape, path, transform], ...]}`
/// ... `{"clip_end": true}`, `{"layer": "normal"|"multiply"|"screen", "alpha"}` ... `{"layer_end": true}`.
/// Paints: `{"solid": [r, g, b, a]}`, `{"linear": {"transform", "stops": [[offset, r, g, b, a], ...], "spread"}}`,
/// `{"radial": {"transform", "focal", "stops", "spread"}}`, `{"image": {"shape", "image", "transform", "repeat",
/// "smooth", "alpha"}}`. Transforms map path space to output pixels (x' = a x + c y + e, y' = b x + d y + f).
pub fn draw_list_json(engine: &Engine, ch: &uki_engine::Character, opt: &uki_engine::RenderOptions) -> String {
    let list = engine.draw_list(ch, opt);
    json!({ "width": list.width, "height": list.height, "origin": [list.origin.0, list.origin.1], "cmds": cmds_json(&list.cmds) }).to_string()
}

/// Commands as JSON values (format: `draw_list_json`).
pub fn cmds_json(cmds: &[DrawCmd]) -> Vec<Value> {
    cmds.iter().map(|c| match c {
        DrawCmd::Fill { shape, path, transform, paint: p } => json!({ "fill": [shape, path], "transform": m6(transform), "paint": paint(p) }),
        DrawCmd::Stroke { shape, path, transform, width, round, paint: p } => json!({ "stroke": [shape, path], "transform": m6(transform), "width": width, "round": round, "paint": paint(p) }),
        DrawCmd::ClipPush { paths } => json!({ "clip": paths.iter().map(|(s, p, m)| json!([s, p, m6(m)])).collect::<Vec<_>>() }),
        DrawCmd::ClipPop => json!({ "clip_end": true }),
        DrawCmd::LayerPush { blend, alpha } => json!({ "layer": match blend { Blend::Normal => "normal", Blend::Multiply => "multiply", Blend::Screen => "screen" }, "alpha": alpha }),
        DrawCmd::LayerPop => json!({ "layer_end": true }),
    }).collect()
}

/// A pack bitmap (an image paint's `shape`, `image`): 8 bytes width and height (u32 little-endian), then straight
/// RGBA8 rows top to bottom.
pub fn bitmap(engine: &Engine, shape: u32, image: u32) -> Result<Vec<u8>, String> {
    let sr = engine.shape(shape).ok_or_else(|| format!("no shape {shape}"))?;
    let im = sr.art().images.get(image as usize).ok_or_else(|| format!("no image {image} in shape {shape}"))?;
    let mut out = Vec::with_capacity(8 + im.rgba.len());
    out.extend_from_slice(&im.width.to_le_bytes());
    out.extend_from_slice(&im.height.to_le_bytes());
    // stored premultiplied
    for px in im.rgba.chunks_exact(4) {
        let a = px[3] as u32;
        let un = |c: u8| if a == 0 { 0 } else { ((c as u32 * 255 + a / 2) / a).min(255) as u8 };
        out.extend_from_slice(&[un(px[0]), un(px[1]), un(px[2]), px[3]]);
    }
    Ok(out)
}

fn lyon_path(p: &uki_format::Path, m: &Affine) -> LPath {
    let mut b = LPath::builder();
    let mut i = 0;
    let mut open = false;
    let pt = |i: usize| {
        let (x, y) = m.apply(p.points[i], p.points[i + 1]);
        point(x, y)
    };
    for v in &p.verbs {
        match v {
            Verb::Move => {
                if open {
                    b.end(false);
                }
                b.begin(pt(i));
                open = true;
                i += 2;
            }
            Verb::Line => {
                if open {
                    b.line_to(pt(i));
                } else {
                    b.begin(pt(i));
                    open = true;
                }
                i += 2;
            }
            Verb::Quad => {
                if open {
                    b.quadratic_bezier_to(pt(i), pt(i + 2));
                } else {
                    b.begin(pt(i + 2));
                    open = true;
                }
                i += 4;
            }
            Verb::Close => {
                if open {
                    b.end(true);
                    open = false;
                }
            }
        }
    }
    if open {
        b.end(false);
    }
    b.build()
}

/// One pack path as triangles in path space (UTF-8 JSON `{"vertices": [x, y, ...], "indices": [...]}`): its fill
/// (even-odd) when `stroke_width` <= 0, else its stroke of that width in path units (round or butt/miter).
/// `tolerance`: the largest distance from the curve, in path units (0 = 0.05). `stretch`: put on the path first (an
/// outline under a slanted transform, `Affine::stretch`); the triangles are in that space.
pub fn path_mesh_json(engine: &Engine, shape: u32, path: u32, stroke_width: f32, round: bool, tolerance: f32, stretch: (i32, i32)) -> Result<String, String> {
    let sr = engine.shape(shape).ok_or_else(|| format!("no shape {shape}"))?;
    let p = sr.art().paths.get(path as usize).ok_or_else(|| format!("no path {path} in shape {shape}"))?;
    let lp = lyon_path(p, &Affine::stretch(stretch));
    let tol = if tolerance > 0.0 { tolerance } else { 0.05 };
    let mut out: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    if stroke_width > 0.0 {
        let (cap, join) = if round { (lt::LineCap::Round, lt::LineJoin::Round) } else { (lt::LineCap::Butt, lt::LineJoin::Miter) };
        let opts = StrokeOptions::tolerance(tol.min(stroke_width * 0.25)).with_line_width(stroke_width).with_line_cap(cap).with_line_join(join);
        StrokeTessellator::new().tessellate_path(&lp, &opts, &mut BuffersBuilder::new(&mut out, |v: StrokeVertex| v.position().to_array())).map_err(|e| format!("{e:?}"))?;
    } else {
        FillTessellator::new()
            .tessellate_path(&lp, &FillOptions::tolerance(tol).with_fill_rule(FillRule::EvenOdd), &mut BuffersBuilder::new(&mut out, |v: FillVertex| v.position().to_array()))
            .map_err(|e| format!("{e:?}"))?;
    }
    let verts: Vec<f32> = out.vertices.iter().flatten().copied().collect();
    Ok(json!({ "vertices": verts, "indices": out.indices }).to_string())
}

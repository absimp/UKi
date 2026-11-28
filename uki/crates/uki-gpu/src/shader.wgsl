// UKi draw list on the graphics card. Colours are premultiplied RGBA in 0..1, blended source-over unless a layer
// composite says otherwise.

struct View {
    size: vec2<f32>,
    _pad: vec2<f32>,
};

// One draw: path space -> pixels (m), paint kind and its parameters.
struct Draw {
    m: vec4<f32>,      // a b c d
    t: vec4<f32>,      // tx ty kind spread
    color: vec4<f32>,  // straight rgba (solid)
    inv: vec4<f32>,    // pixels -> paint space: a b c d
    inv_t: vec4<f32>,  // tx ty focal alpha
    info: vec4<u32>,   // first stop, stop count, image width, image height
};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> draws: array<Draw>;
// stops: (t, 0, 0, 0) then (r, g, b, a) straight
@group(0) @binding(2) var<storage, read> stops: array<vec4<f32>>;
@group(1) @binding(0) var image: texture_2d<f32>;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) id: u32,
};

@vertex
fn vs(@location(0) p: vec2<f32>, @builtin(instance_index) id: u32) -> VOut {
    let d = draws[id];
    let px = vec2<f32>(d.m.x * p.x + d.m.z * p.y + d.t.x, d.m.y * p.x + d.m.w * p.y + d.t.y);
    var o: VOut;
    o.pos = vec4<f32>(px.x / view.size.x * 2.0 - 1.0, 1.0 - px.y / view.size.y * 2.0, 0.0, 1.0);
    o.id = id;
    return o;
}

fn spread(t: f32, mode: f32) -> f32 {
    if (mode < 0.5) {
        return clamp(t, 0.0, 1.0);
    }
    if (mode < 1.5) {
        // reflect
        let r = t - 2.0 * floor(t * 0.5);
        return select(r, 2.0 - r, r > 1.0);
    }
    return t - floor(t);
}

fn gradient(d: Draw, t: f32) -> vec4<f32> {
    let first = d.info.x;
    let n = d.info.y;
    var c = stops[first * 2u + 1u];
    if (t <= stops[first * 2u].x) {
        c = stops[first * 2u + 1u];
    } else {
        c = stops[(first + n - 1u) * 2u + 1u];
        for (var i = 1u; i < n; i = i + 1u) {
            let t1 = stops[(first + i) * 2u].x;
            if (t <= t1) {
                let t0 = stops[(first + i - 1u) * 2u].x;
                let c0 = stops[(first + i - 1u) * 2u + 1u];
                let c1 = stops[(first + i) * 2u + 1u];
                let f = select((t - t0) / (t1 - t0), 0.0, t1 <= t0);
                c = mix(c0, c1, f);
                break;
            }
        }
    }
    return c;
}

fn premul(c: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(c.rgb * c.a, c.a);
}

fn texel(d: Draw, x: i32, y: i32, repeat: bool) -> vec4<f32> {
    let w = i32(d.info.z);
    let h = i32(d.info.w);
    var xx = x;
    var yy = y;
    if (repeat) {
        xx = ((x % w) + w) % w;
        yy = ((y % h) + h) % h;
    } else {
        xx = clamp(x, 0, w - 1);
        yy = clamp(y, 0, h - 1);
    }
    return textureLoad(image, vec2<i32>(xx, yy), 0);
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    let d = draws[i.id];
    let kind = d.t.z;
    let p = i.pos.xy;
    let q = vec2<f32>(d.inv.x * p.x + d.inv.z * p.y + d.inv_t.x, d.inv.y * p.x + d.inv.w * p.y + d.inv_t.y);
    if (kind < 0.5) {
        return premul(d.color);
    }
    if (kind < 1.5) {
        // linear: x from -1 to 1
        return premul(gradient(d, spread((q.x + 1.0) * 0.5, d.t.w)));
    }
    if (kind < 2.5) {
        // radial from the focal point (f, 0) to the unit circle
        let f = vec2<f32>(d.inv_t.z, 0.0);
        let v = q - f;
        let len = length(v);
        var t = 0.0;
        if (len > 0.0) {
            let dir = v / len;
            let b = dot(f, dir);
            let s = -b + sqrt(max(b * b - (dot(f, f) - 1.0), 0.0));
            t = select(len / s, 0.0, s <= 0.0);
        }
        return premul(gradient(d, spread(t, d.t.w)));
    }
    if (kind < 3.5) {
        // bitmap (premultiplied): q in bitmap pixels; t.w: 0 nearest pad, 1 nearest repeat, 2 smooth pad, 3 smooth repeat
        let mode = u32(d.t.w + 0.5);
        let repeat = (mode & 1u) == 1u;
        var c: vec4<f32>;
        if ((mode & 2u) == 0u) {
            c = texel(d, i32(floor(q.x)), i32(floor(q.y)), repeat);
        } else {
            let s = q - vec2<f32>(0.5, 0.5);
            let b = floor(s);
            let f = s - b;
            let x = i32(b.x);
            let y = i32(b.y);
            c = mix(mix(texel(d, x, y, repeat), texel(d, x + 1, y, repeat), f.x), mix(texel(d, x, y + 1, repeat), texel(d, x + 1, y + 1, repeat), f.x), f.y);
        }
        return c * d.inv_t.w;
    }
    // layer composite: the layer's pixel times the layer's opacity
    let lc = textureLoad(image, vec2<i32>(i32(p.x), i32(p.y)), 0);
    return lc * d.inv_t.w;
}

// a full-frame quad for layer composites
@vertex
fn vs_full(@builtin(vertex_index) vi: u32, @builtin(instance_index) id: u32) -> VOut {
    var xy = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    var o: VOut;
    o.pos = vec4<f32>(xy[vi], 0.0, 1.0);
    o.id = id;
    return o;
}

//! Draws UKi pictures on the graphics card (wgpu: Vulkan, DirectX 12, Metal, WebGPU).
//!
//! [`GpuRenderer::draw`] takes an engine draw list ([`uki_engine::DrawList`]) and returns premultiplied RGBA pixels;
//! [`GpuRenderer::render`] is the GPU counterpart of `Engine::render`. Path triangles are made once per pack path and
//! kept on the card; strokes are made per frame (their width depends on the frame's scale). Edges are smoothed by
//! the card (4x multisampling), clips use the stencil buffer, blend modes draw into layers.
use std::collections::HashMap;

use lyon_tessellation::{self as lt, geom::point, path::Path as LPath, BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, StrokeOptions, StrokeTessellator, StrokeVertex, VertexBuffers};
use uki_engine::{Character, DrawCmd, DrawLayers, DrawList, DrawPaint, Engine, Image, RenderOptions};
use uki_format::{Affine, Blend, Spread, Verb};
use wgpu::util::DeviceExt;

/// multisamples per pixel when the card can do no more (every card can do 4)
const SAMPLES: u32 = 4;
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const STENCIL: wgpu::TextureFormat = wgpu::TextureFormat::Stencil8;
/// curve flattening tolerance in path units (pack art is in pixels at scale 1)
const TOLERANCE: f32 = 0.02;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Default)]
struct GpuDraw {
    m: [f32; 4],
    t: [f32; 4],
    color: [f32; 4],
    inv: [f32; 4],
    inv_t: [f32; 4],
    info: [u32; 4],
}

/// Where one path's triangles are in the shared buffers.
#[derive(Clone, Copy)]
struct Mesh {
    first: u32,
    count: u32,
    base: i32,
}

struct Target {
    msaa: wgpu::Texture,
    resolved: wgpu::Texture,
    bind: wgpu::BindGroup,
}

pub struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub adapter_name: String,
    /// multisamples per pixel
    pub samples: u32,
    layout0: wgpu::BindGroupLayout,
    layout1: wgpu::BindGroupLayout,
    draw_pipe: wgpu::RenderPipeline,
    clip_push: wgpu::RenderPipeline,
    clip_pop: wgpu::RenderPipeline,
    comp_normal: wgpu::RenderPipeline,
    comp_screen: wgpu::RenderPipeline,
    comp_mul_a: wgpu::RenderPipeline,
    comp_mul_b: wgpu::RenderPipeline,
    comp_add: wgpu::RenderPipeline,
    // path triangles of the pack, made on first use
    verts: Vec<[f32; 2]>,
    idx: Vec<u32>,
    meshes: HashMap<(u32, u32), Option<Mesh>>,
    /// `Engine::shape_epoch` the meshes and images were made for
    epoch: (u64, u64),
    strokes: HashMap<(u32, u32, bool, i32, (i32, i32)), Option<Mesh>>,
    mesh_buf: Option<(wgpu::Buffer, wgpu::Buffer, usize, usize)>,
    images: HashMap<(u32, u32), (wgpu::BindGroup, u32, u32)>,
    dummy: wgpu::BindGroup,
    // per frame size
    size: (u32, u32),
    stencil: Option<wgpu::Texture>,
    targets: Vec<Target>,
    /// where `draw_mix` adds its pictures up
    accum: Option<Target>,
}

fn affine_inverse(m: &Affine) -> Affine {
    let [a, b, c, d, tx, ty] = m.0;
    let det = a * d - b * c;
    if det.abs() < 1e-12 {
        return Affine([0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
    Affine([ia, ib, ic, id, -(ia * tx + ic * ty), -(ib * tx + id * ty)])
}

fn lyon_path(p: &uki_format::Path, m: Option<&Affine>) -> LPath {
    let mut b = LPath::builder();
    let mut i = 0;
    let mut open = false;
    let pt = |i: usize| {
        let (x, y) = (p.points[i], p.points[i + 1]);
        let (x, y) = match m {
            Some(m) => m.apply(x, y),
            None => (x, y),
        };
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
                if !open {
                    b.begin(pt(i));
                    open = true;
                } else {
                    b.line_to(pt(i));
                }
                i += 2;
            }
            Verb::Quad => {
                if !open {
                    b.begin(pt(i + 2));
                    open = true;
                } else {
                    b.quadratic_bezier_to(pt(i), pt(i + 2));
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

fn spread_num(s: Spread) -> f32 {
    match s {
        Spread::Pad => 0.0,
        Spread::Reflect => 1.0,
        Spread::Repeat => 2.0,
    }
}

impl GpuRenderer {
    /// A renderer on the best graphics card; None when there is none.
    pub fn new() -> Option<GpuRenderer> {
        pollster::block_on(Self::new_async())
    }

    pub async fn new_async() -> Option<GpuRenderer> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() }).await?;
        let adapter_name = format!("{} ({:?})", adapter.get_info().name, adapter.get_info().backend);
        // 4 samples per pixel: the closest to the CPU's 2x2 supersampled edges (8 measured further off, no faster);
        // UKI_GPU_SAMPLES=1/2/4/8 picks (8 where the card has it for both formats)
        let can8 = adapter.features().contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
            && [COLOR, STENCIL].iter().all(|f| adapter.get_texture_format_features(*f).flags.sample_count_supported(8));
        let want = std::env::var("UKI_GPU_SAMPLES").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(SAMPLES);
        let samples = match want {
            8 if can8 => 8,
            1 | 2 => want,
            _ => SAMPLES,
        };
        let features = if samples == 8 { wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES } else { wgpu::Features::empty() };
        let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor { label: Some("uki"), required_features: features, ..Default::default() }, None).await.ok()?;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("uki"), source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()) });
        let layout0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None },
            ],
        });
        let layout1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None }],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&layout0, &layout1], push_constant_ranges: &[] });
        let premul = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
        };
        let face = |compare, pass_op| wgpu::StencilFaceState { compare, fail_op: wgpu::StencilOperation::Keep, depth_fail_op: wgpu::StencilOperation::Keep, pass_op };
        let make = |vs: &str, full: bool, blend: Option<wgpu::BlendState>, write: wgpu::ColorWrites, compare: wgpu::CompareFunction, op: wgpu::StencilOperation| {
            let vb = [wgpu::VertexBufferLayout { array_stride: 8, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x2] }];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(vs), compilation_options: Default::default(), buffers: if full { &[] } else { &vb } },
                fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: COLOR, blend, write_mask: write })] }),
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: STENCIL,
                    depth_write_enabled: false,
                    depth_compare: wgpu::CompareFunction::Always,
                    stencil: wgpu::StencilState { front: face(compare, op), back: face(compare, op), read_mask: 0xff, write_mask: 0xff },
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false },
                multiview: None,
                cache: None,
            })
        };
        use wgpu::{BlendComponent as BC, BlendFactor as F, BlendOperation as O, CompareFunction as C, StencilOperation as S};
        let bs = |cs, cd, as_, ad| wgpu::BlendState { color: BC { src_factor: cs, dst_factor: cd, operation: O::Add }, alpha: BC { src_factor: as_, dst_factor: ad, operation: O::Add } };
        let draw_pipe = make("vs", false, Some(premul), wgpu::ColorWrites::ALL, C::Equal, S::Keep);
        let clip_push = make("vs", false, None, wgpu::ColorWrites::empty(), C::Equal, S::IncrementClamp);
        let clip_pop = make("vs", false, None, wgpu::ColorWrites::empty(), C::Equal, S::DecrementClamp);
        let comp_normal = make("vs_full", true, Some(premul), wgpu::ColorWrites::ALL, C::Always, S::Keep);
        // screen: S + D - S*D
        let comp_screen = make("vs_full", true, Some(bs(F::OneMinusDst, F::One, F::OneMinusDstAlpha, F::One)), wgpu::ColorWrites::ALL, C::Always, S::Keep);
        // multiply: S*D + S*(1-Da) + D*(1-Sa), in two steps (the first keeps the alpha)
        let comp_mul_a = make("vs_full", true, Some(bs(F::Dst, F::OneMinusSrcAlpha, F::Dst, F::OneMinusSrcAlpha)), wgpu::ColorWrites::ALL, C::Always, S::Keep);
        let comp_mul_b = make("vs_full", true, Some(bs(F::OneMinusDstAlpha, F::One, F::OneMinusDstAlpha, F::One)), wgpu::ColorWrites::ALL, C::Always, S::Keep);
        // add: a weighted picture onto the sum
        let comp_add = make("vs_full", true, Some(bs(F::One, F::One, F::One, F::One)), wgpu::ColorWrites::ALL, C::Always, S::Keep);
        let dummy_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &layout1, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&dummy_tex.create_view(&Default::default())) }] });
        Some(GpuRenderer {
            device,
            queue,
            adapter_name,
            samples,
            layout0,
            layout1,
            draw_pipe,
            clip_push,
            clip_pop,
            comp_normal,
            comp_screen,
            comp_mul_a,
            comp_mul_b,
            comp_add,
            verts: Vec::new(),
            idx: Vec::new(),
            meshes: HashMap::new(),
            epoch: (0, 0),
            strokes: HashMap::new(),
            mesh_buf: None,
            images: HashMap::new(),
            dummy,
            size: (0, 0),
            stencil: None,
            targets: Vec::new(),
            accum: None,
        })
    }

    /// `Engine::render` on the graphics card (same frame, trim and anchor).
    pub fn render(&mut self, engine: &Engine, ch: &Character, opt: &RenderOptions) -> Image {
        let list = engine.draw_list(ch, opt);
        let px = self.draw(engine, &list);
        let trim = (opt.focus.is_none() && opt.canvas.is_none()).then_some(opt.padding);
        engine.image_from_premultiplied(list.width, list.height, &px, list.origin, trim)
    }

    /// `Engine::render_see_through` on the graphics card: `items` = (tab or `<family>:<n>`, opacity 0..1). Builds
    /// the layers, then mixes them on the card. To redraw at other opacities without building again, keep
    /// `Engine::layer_draw_lists` and call `draw_layers`.
    pub fn render_see_through(&mut self, engine: &Engine, ch: &Character, opt: &RenderOptions, items: &[(String, f32)]) -> Image {
        let mut names: Vec<String> = Vec::new();
        for (n, _) in items {
            let fam = n.rsplit_once(':').filter(|(_, k)| k.parse::<usize>().is_ok()).map(|(f, _)| f).unwrap_or(n);
            if !names.iter().any(|x| x == fam) {
                names.push(fam.to_string());
            }
        }
        let layers = engine.layer_draw_lists(ch, opt, &names);
        let alpha: HashMap<String, f32> = items.iter().cloned().collect();
        let px = self.draw_layers(engine, &layers, &alpha);
        let trim = (opt.focus.is_none() && opt.canvas.is_none()).then_some(opt.padding);
        engine.image_from_premultiplied(layers.width.max(1), layers.height.max(1), &px, layers.origin, trim)
    }

    /// Layers stacked with these item opacities (item -> 0..1, missing = 1), see `DrawLayers::mix`. Premultiplied
    /// RGBA rows of the layers' frame.
    pub fn draw_layers(&mut self, engine: &Engine, layers: &DrawLayers, alpha: &HashMap<String, f32>) -> Vec<u8> {
        self.draw_mix(engine, &layers.mix(alpha))
    }

    fn mesh(&mut self, engine: &Engine, shape: u32, path: u32) -> Option<Mesh> {
        if let Some(m) = self.meshes.get(&(shape, path)) {
            return *m;
        }
        let made = (|| {
            let sr = engine.shape(shape)?;
            let p = sr.art().paths.get(path as usize)?;
            let lp = lyon_path(p, None);
            let mut out: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
            FillTessellator::new()
                .tessellate_path(&lp, &FillOptions::tolerance(TOLERANCE).with_fill_rule(FillRule::EvenOdd), &mut BuffersBuilder::new(&mut out, |v: FillVertex| v.position().to_array()))
                .ok()?;
            if out.indices.is_empty() {
                return None;
            }
            let m = Mesh { first: self.idx.len() as u32, count: out.indices.len() as u32, base: self.verts.len() as i32 };
            self.verts.extend_from_slice(&out.vertices);
            self.idx.extend_from_slice(&out.indices);
            Some(m)
        })();
        self.meshes.insert((shape, path), made);
        made
    }

    /// A stroke's triangles in path space stretched by `stretch`; `step`: the width there as round(log2(width) * 8).
    fn stroke_mesh(&mut self, engine: &Engine, shape: u32, path: u32, round: bool, step: i32, stretch: (i32, i32)) -> Option<Mesh> {
        if let Some(m) = self.strokes.get(&(shape, path, round, step, stretch)) {
            return *m;
        }
        let made = (|| {
            let sr = engine.shape(shape)?;
            let p = sr.art().paths.get(path as usize)?;
            let lp = lyon_path(p, Some(&Affine::stretch(stretch)));
            let width = 2f32.powf(step as f32 / 8.0);
            let (cap, join) = if round { (lt::LineCap::Round, lt::LineJoin::Round) } else { (lt::LineCap::Butt, lt::LineJoin::Miter) };
            let opts = StrokeOptions::tolerance((width * 0.05).min(TOLERANCE)).with_line_width(width).with_line_cap(cap).with_line_join(join);
            let mut out: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
            StrokeTessellator::new().tessellate_path(&lp, &opts, &mut BuffersBuilder::new(&mut out, |v: StrokeVertex| v.position().to_array())).ok()?;
            if out.indices.is_empty() {
                return None;
            }
            let m = Mesh { first: self.idx.len() as u32, count: out.indices.len() as u32, base: self.verts.len() as i32 };
            self.verts.extend_from_slice(&out.vertices);
            self.idx.extend_from_slice(&out.indices);
            Some(m)
        })();
        self.strokes.insert((shape, path, round, step, stretch), made);
        made
    }

    fn image(&mut self, engine: &Engine, shape: u32, image: u32) -> Option<(u32, u32)> {
        if let Some((_, w, h)) = self.images.get(&(shape, image)) {
            return Some((*w, *h));
        }
        let sr = engine.shape(shape)?;
        let im = sr.art().images.get(image as usize)?;
        let (w, h) = (im.width.max(1), im.height.max(1));
        if im.rgba.len() < (w * h * 4) as usize {
            return None;
        }
        let tex = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COLOR,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &im.rgba,
        );
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.layout1, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&tex.create_view(&Default::default())) }] });
        self.images.insert((shape, image), (bind, w, h));
        Some((w, h))
    }

    fn target(&self, w: u32, h: u32) -> Target {
        let tex = |samples: u32, usage| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format: COLOR,
                usage,
                view_formats: &[],
            })
        };
        let msaa = tex(self.samples, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let resolved = tex(1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC);
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.layout1, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&resolved.create_view(&Default::default())) }] });
        Target { msaa, resolved, bind }
    }

    /// Draw a list; premultiplied RGBA rows, `width * height * 4` bytes.
    pub fn draw(&mut self, engine: &Engine, list: &DrawList) -> Vec<u8> {
        let mut enc = self.device.create_command_encoder(&Default::default());
        self.encode(engine, list, &mut enc);
        self.read_back(enc, 0)
    }

    /// The weighted sum of several lists' pixels (one size: the first list's), added up on the card:
    /// `DrawLayers::mix` output, so a see-through picture is one GPU frame. Premultiplied RGBA rows.
    pub fn draw_mix(&mut self, engine: &Engine, lists: &[(DrawList, f32)]) -> Vec<u8> {
        let Some((first, _)) = lists.first() else { return Vec::new() };
        if lists.len() == 1 && lists[0].1 >= 1.0 {
            return self.draw(engine, first);
        }
        let (w, h) = (first.width.max(1), first.height.max(1));
        let mut enc = self.device.create_command_encoder(&Default::default());
        for (k, (list, weight)) in lists.iter().enumerate() {
            let one = DrawList { width: w, height: h, origin: list.origin, cmds: list.cmds.clone() };
            self.encode(engine, &one, &mut enc);
            if self.accum.is_none() {
                self.accum = Some(self.target(w, h));
            }
            let draw = GpuDraw { inv_t: [0.0, 0.0, 0.0, *weight], t: [0.0, 0.0, 4.0, 0.0], ..Default::default() };
            let view_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&[w as f32, h as f32, 0.0, 0.0]), usage: wgpu::BufferUsages::UNIFORM });
            let draw_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&[draw]), usage: wgpu::BufferUsages::STORAGE });
            let stop_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&[[0f32; 4]]), usage: wgpu::BufferUsages::STORAGE });
            let bind0 = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.layout0,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: view_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: draw_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: stop_buf.as_entire_binding() },
                ],
            });
            let acc = self.accum.as_ref().unwrap();
            let (mv, rv) = (acc.msaa.create_view(&Default::default()), acc.resolved.create_view(&Default::default()));
            let sv = self.stencil.as_ref().unwrap().create_view(&Default::default());
            let load = if k == 0 { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &mv, resolve_target: Some(&rv), ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &sv, depth_ops: None, stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }) }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &bind0, &[]);
            pass.set_bind_group(1, &self.targets[0].bind, &[]);
            pass.set_pipeline(&self.comp_add);
            pass.draw(0..3, 0..1);
        }
        self.read_back(enc, usize::MAX)
    }

    /// Forget meshes and pictures made for another engine or before its made shapes started over.
    fn check_epoch(&mut self, engine: &Engine) {
        let e = engine.shape_epoch();
        if e != self.epoch {
            self.epoch = e;
            self.verts.clear();
            self.idx.clear();
            self.meshes.clear();
            self.strokes.clear();
            self.mesh_buf = None;
            self.images.clear();
        }
    }

    /// Record a list's drawing into `targets[0]`.
    fn encode(&mut self, engine: &Engine, list: &DrawList, enc: &mut wgpu::CommandEncoder) {
        self.check_epoch(engine);
        let (w, h) = (list.width.max(1), list.height.max(1));
        if self.size != (w, h) {
            self.size = (w, h);
            self.targets.clear();
            self.accum = None;
            self.stencil = Some(self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: self.samples,
                dimension: wgpu::TextureDimension::D2,
                format: STENCIL,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            }));
        }
        let max_depth = {
            let (mut d, mut m) = (0usize, 0usize);
            for c in &list.cmds {
                match c {
                    DrawCmd::LayerPush { .. } => {
                        d += 1;
                        m = m.max(d);
                    }
                    DrawCmd::LayerPop => d = d.saturating_sub(1),
                    _ => {}
                }
            }
            m
        };
        while self.targets.len() < max_depth + 1 {
            let t = self.target(w, h);
            self.targets.push(t);
        }

        // 1. geometry and per-draw data
        enum Op {
            Draw { id: u32, mesh: Mesh, stroke: bool, image: Option<(u32, u32)> },
            ClipPush(Vec<(u32, Mesh)>),
            ClipPop(Vec<(u32, Mesh)>),
            LayerPush,
            LayerPop { id: u32, blend: Blend },
        }
        let mut draws: Vec<GpuDraw> = Vec::new();
        let mut stops: Vec<[f32; 4]> = Vec::new();
        let mut sverts: Vec<[f32; 2]> = Vec::new();
        let mut sidx: Vec<u32> = Vec::new();
        let mut ops: Vec<Op> = Vec::new();
        let mut clip_stack: Vec<Vec<(u32, Mesh)>> = Vec::new();
        let geom = |d: &mut Vec<GpuDraw>, m: &Affine| -> u32 {
            let [a, b, c, dd, tx, ty] = m.0;
            d.push(GpuDraw { m: [a, b, c, dd], t: [tx, ty, 0.0, 0.0], ..Default::default() });
            d.len() as u32 - 1
        };
        let paint_draw = |d: &mut Vec<GpuDraw>, stops: &mut Vec<[f32; 4]>, m: &Affine, p: &DrawPaint, image_size: Option<(u32, u32)>| -> u32 {
            let [a, b, c, dd, tx, ty] = m.0;
            let mut g = GpuDraw { m: [a, b, c, dd], t: [tx, ty, 0.0, 0.0], ..Default::default() };
            let col = |c: [u8; 4]| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0];
            let set_inv = |g: &mut GpuDraw, pm: &Affine| {
                let i = affine_inverse(pm).0;
                g.inv = [i[0], i[1], i[2], i[3]];
                g.inv_t[0] = i[4];
                g.inv_t[1] = i[5];
            };
            match p {
                DrawPaint::Solid(c) => g.color = col(*c),
                DrawPaint::Linear { transform, stops: st, spread } | DrawPaint::Radial { transform, stops: st, spread, .. } => {
                    g.t[2] = if matches!(p, DrawPaint::Linear { .. }) { 1.0 } else { 2.0 };
                    g.t[3] = spread_num(*spread);
                    set_inv(&mut g, transform);
                    if let DrawPaint::Radial { focal, .. } = p {
                        g.inv_t[2] = *focal;
                    }
                    g.info = [(stops.len() / 2) as u32, st.len() as u32, 0, 0];
                    for (t, c) in st {
                        stops.push([*t, 0.0, 0.0, 0.0]);
                        stops.push(col(*c));
                    }
                }
                DrawPaint::Image { transform, repeat, smooth, alpha, .. } => {
                    g.t[2] = 3.0;
                    g.t[3] = (*repeat as u32 + 2 * *smooth as u32) as f32;
                    set_inv(&mut g, transform);
                    g.inv_t[3] = *alpha;
                    let (iw, ih) = image_size.unwrap_or((1, 1));
                    g.info = [0, 0, iw, ih];
                }
            }
            d.push(g);
            d.len() as u32 - 1
        };
        for c in &list.cmds {
            match c {
                DrawCmd::Fill { shape, path, transform, paint } => {
                    let Some(mesh) = self.mesh(engine, *shape, *path) else { continue };
                    let image = match paint {
                        DrawPaint::Image { shape, image, .. } => match self.image(engine, *shape, *image) {
                            Some(_) => Some((*shape, *image)),
                            None => continue,
                        },
                        _ => None,
                    };
                    let size = image.and_then(|k| self.images.get(&k)).map(|(_, w, h)| (*w, *h));
                    let id = paint_draw(&mut draws, &mut stops, transform, paint, size);
                    ops.push(Op::Draw { id, mesh, stroke: false, image });
                }
                DrawCmd::Stroke { shape, path, transform, width, round, paint } => {
                    // made in the path's space with the matrix's stretch put in (the line keeps one width) and cached: the
                    // width there is the pixel width over the scale that is left, in steps of ~9% so animated scales
                    // reuse meshes
                    let stretch = transform.stretch_steps();
                    let transform = &Affine::stretch(stretch).inverse().then(transform);
                    let [a, b, c, d, ..] = transform.0;
                    let rms = ((a * a + b * b + c * c + d * d) / 2.0).sqrt();
                    if rms <= 1e-6 {
                        continue;
                    }
                    let step = ((width.max(1.0) / rms).log2() * 8.0).round() as i32;
                    let Some(mesh) = self.stroke_mesh(engine, *shape, *path, *round, step, stretch) else { continue };
                    let id = paint_draw(&mut draws, &mut stops, transform, paint, None);
                    ops.push(Op::Draw { id, mesh, stroke: false, image: None });
                }
                DrawCmd::ClipPush { paths } => {
                    let list: Vec<(u32, Mesh)> = paths.iter().filter_map(|(s, p, m)| self.mesh(engine, *s, *p).map(|mesh| (geom(&mut draws, m), mesh))).collect();
                    clip_stack.push(list.clone());
                    ops.push(Op::ClipPush(list));
                }
                DrawCmd::ClipPop => {
                    if let Some(list) = clip_stack.pop() {
                        ops.push(Op::ClipPop(list));
                    }
                }
                DrawCmd::LayerPush { .. } => ops.push(Op::LayerPush),
                // blend and opacity are filled in below from the matching push
                DrawCmd::LayerPop => ops.push(Op::LayerPop { id: 0, blend: Blend::Normal }),
            }
        }
        // layer pops: fill in blend and opacity from their pushes (a second pass over the commands)
        {
            let mut stack: Vec<(Blend, f32)> = Vec::new();
            let mut pops = Vec::new();
            for c in &list.cmds {
                match c {
                    DrawCmd::LayerPush { blend, alpha } => stack.push((*blend, *alpha)),
                    DrawCmd::LayerPop => pops.push(stack.pop().unwrap_or((Blend::Normal, 1.0))),
                    _ => {}
                }
            }
            let mut k = 0;
            for op in ops.iter_mut() {
                if let Op::LayerPop { id, blend } = op {
                    let (b, a) = pops[k];
                    k += 1;
                    *blend = b;
                    draws.push(GpuDraw { inv_t: [0.0, 0.0, 0.0, a], t: [0.0, 0.0, 4.0, 0.0], ..Default::default() });
                    *id = draws.len() as u32 - 1;
                }
            }
        }
        if draws.is_empty() {
            draws.push(GpuDraw::default());
        }
        if stops.is_empty() {
            stops.push([0.0; 4]);
        }

        // 2. buffers
        if self.mesh_buf.as_ref().is_none_or(|(_, _, nv, ni)| *nv != self.verts.len() || *ni != self.idx.len()) && !self.verts.is_empty() {
            let vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&self.verts), usage: wgpu::BufferUsages::VERTEX });
            let ib = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&self.idx), usage: wgpu::BufferUsages::INDEX });
            self.mesh_buf = Some((vb, ib, self.verts.len(), self.idx.len()));
        }
        if sverts.is_empty() {
            sverts.push([0.0; 2]);
            sidx.extend_from_slice(&[0, 0, 0]);
        }
        let svb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&sverts), usage: wgpu::BufferUsages::VERTEX });
        let sib = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&sidx), usage: wgpu::BufferUsages::INDEX });
        let view_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&[w as f32, h as f32, 0.0, 0.0]), usage: wgpu::BufferUsages::UNIFORM });
        let draw_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&draws), usage: wgpu::BufferUsages::STORAGE });
        let stop_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&stops), usage: wgpu::BufferUsages::STORAGE });
        let bind0 = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout0,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: view_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: draw_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: stop_buf.as_entire_binding() },
            ],
        });

        // 3. passes: one per run of commands on the same layer
        let stencil_view = self.stencil.as_ref().unwrap().create_view(&Default::default());
        let views: Vec<(wgpu::TextureView, wgpu::TextureView)> = self.targets.iter().map(|t| (t.msaa.create_view(&Default::default()), t.resolved.create_view(&Default::default()))).collect();
        let mut level = 0usize;
        let mut clip_depth: u32 = 0;
        let mut fresh = vec![true; views.len()];
        let mut i = 0;
        let mut first_pass = true;
        while i < ops.len() || first_pass {
            // a pass on `level` until the next layer change
            {
                let load = if fresh[level] { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load };
                fresh[level] = false;
                let stencil_load = if first_pass { wgpu::LoadOp::Clear(0) } else { wgpu::LoadOp::Load };
                first_pass = false;
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &views[level].0, resolve_target: Some(&views[level].1), ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &stencil_view, depth_ops: None, stencil_ops: Some(wgpu::Operations { load: stencil_load, store: wgpu::StoreOp::Store }) }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_bind_group(0, &bind0, &[]);
                pass.set_bind_group(1, &self.dummy, &[]);
                let (mvb, mib) = match &self.mesh_buf {
                    Some((v, ix, ..)) => (Some(v), Some(ix)),
                    None => (None, None),
                };
                let mut bound: Option<bool> = None; // Some(true) = stroke buffers bound
                let bind_geo = |pass: &mut wgpu::RenderPass, stroke: bool, bound: &mut Option<bool>| {
                    if *bound != Some(stroke) {
                        if stroke {
                            pass.set_vertex_buffer(0, svb.slice(..));
                            pass.set_index_buffer(sib.slice(..), wgpu::IndexFormat::Uint32);
                        } else if let (Some(v), Some(ix)) = (mvb, mib) {
                            pass.set_vertex_buffer(0, v.slice(..));
                            pass.set_index_buffer(ix.slice(..), wgpu::IndexFormat::Uint32);
                        }
                        *bound = Some(stroke);
                    }
                };
                let mut layer_change = false;
                while i < ops.len() {
                    match &ops[i] {
                        Op::Draw { id, mesh, stroke, image } => {
                            bind_geo(&mut pass, *stroke, &mut bound);
                            pass.set_pipeline(&self.draw_pipe);
                            pass.set_stencil_reference(clip_depth);
                            match image.and_then(|k| self.images.get(&k)) {
                                Some((b, ..)) => pass.set_bind_group(1, b, &[]),
                                None => pass.set_bind_group(1, &self.dummy, &[]),
                            }
                            pass.draw_indexed(mesh.first..mesh.first + mesh.count, mesh.base, *id..*id + 1);
                        }
                        Op::ClipPush(list) | Op::ClipPop(list) => {
                            let push = matches!(ops[i], Op::ClipPush(_));
                            bind_geo(&mut pass, false, &mut bound);
                            pass.set_pipeline(if push { &self.clip_push } else { &self.clip_pop });
                            // push: where the stencil is the current depth, add one; pop: where it is the current
                            // depth, take one away (overlapping paths of one clip touch each pixel once)
                            pass.set_stencil_reference(clip_depth);
                            for (id, mesh) in list {
                                pass.draw_indexed(mesh.first..mesh.first + mesh.count, mesh.base, *id..*id + 1);
                            }
                            if push {
                                clip_depth += 1;
                            } else {
                                clip_depth = clip_depth.saturating_sub(1);
                            }
                        }
                        Op::LayerPush | Op::LayerPop { .. } => {
                            layer_change = true;
                            break;
                        }
                    }
                    i += 1;
                }
                drop(pass);
                if !layer_change {
                    break;
                }
            }
            match &ops[i] {
                Op::LayerPush => {
                    level += 1;
                    fresh[level] = true;
                }
                Op::LayerPop { id, blend } => {
                    // the layer is resolved (its pass ended); put it on the level below
                    let src = level;
                    level -= 1;
                    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: None,
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &views[level].0, resolve_target: Some(&views[level].1), ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &stencil_view, depth_ops: None, stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }) }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    pass.set_bind_group(0, &bind0, &[]);
                    pass.set_bind_group(1, &self.targets[src].bind, &[]);
                    let pipes: Vec<&wgpu::RenderPipeline> = match blend {
                        Blend::Normal => vec![&self.comp_normal],
                        Blend::Screen => vec![&self.comp_screen],
                        Blend::Multiply => vec![&self.comp_mul_a, &self.comp_mul_b],
                    };
                    for p in pipes {
                        pass.set_pipeline(p);
                        pass.draw(0..3, *id..*id + 1);
                    }
                }
                _ => unreachable!(),
            }
            i += 1;
        }

    }

    /// Submit and read a target back: 0 = `targets[0]`, usize::MAX = the mix target.
    fn read_back(&self, mut enc: wgpu::CommandEncoder, which: usize) -> Vec<u8> {
        let (w, h) = self.size;
        let tex = if which == usize::MAX { &self.accum.as_ref().unwrap().resolved } else { &self.targets[which].resolved };
        let row = (w * 4).div_ceil(256) * 256;
        let out_buf = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &out_buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));
        let slice = out_buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::Maintain::Wait);
        let data = slice.get_mapped_range();
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            px.extend_from_slice(&data[y * row as usize..y * row as usize + w as usize * 4]);
        }
        px
    }
}

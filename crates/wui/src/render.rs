//! Drawing a [`Scene`] with wgpu: one pipeline for shapes (rounded rectangles, arcs, segments by signed distance) and
//! one for textured quads (glyphs from an atlas, images). Painting order is kept by batching consecutive primitives.

use std::collections::HashMap;

use crate::geom::{Color, Rect};
use crate::scene::{Prim, Scene};
use crate::text::{rasterize, FaceId, Fonts};
use ab_glyph::GlyphId;

const SHADER: &str = r#"
struct Globals { viewport: vec2<f32>, pad: vec2<f32> };
@group(0) @binding(0) var<uniform> g: Globals;

fn to_ndc(px: vec2<f32>) -> vec4<f32> {
  return vec4<f32>(px.x / g.viewport.x * 2.0 - 1.0, 1.0 - px.y / g.viewport.y * 2.0, 0.0, 1.0);
}

struct ShapeIn {
  @location(0) rect: vec4<f32>,
  @location(1) color: vec4<f32>,
  @location(2) border_color: vec4<f32>,
  @location(3) p: vec4<f32>,
  @location(4) q: vec4<f32>,
};
struct ShapeOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) px: vec2<f32>,
  @location(1) @interpolate(flat) rect: vec4<f32>,
  @location(2) @interpolate(flat) color: vec4<f32>,
  @location(3) @interpolate(flat) border_color: vec4<f32>,
  @location(4) @interpolate(flat) p: vec4<f32>,
  @location(5) @interpolate(flat) q: vec4<f32>,
};

@vertex fn vs_shape(@builtin(vertex_index) vi: u32, i: ShapeIn) -> ShapeOut {
  let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
  let px = i.rect.xy + corner * i.rect.zw;
  var o: ShapeOut;
  o.pos = to_ndc(px);
  o.px = px;
  o.rect = i.rect;
  o.color = i.color;
  o.border_color = i.border_color;
  o.p = i.p;
  o.q = i.q;
  return o;
}

fn sd_rrect(p: vec2<f32>, c: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
  let q = abs(p - c) - half + vec2<f32>(r);
  return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}
fn sd_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
  let pa = p - a;
  let ba = b - a;
  let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
  return length(pa - ba * h);
}
const TAU: f32 = 6.28318530718;

@fragment fn fs_shape(o: ShapeOut) -> @location(0) vec4<f32> {
  let kind = o.p.z;
  var col = o.color;
  var d: f32;
  if (kind < 0.5) {
    let half = o.rect.zw * 0.5;
    let c = o.rect.xy + half;
    let r = min(o.p.x, min(half.x, half.y));
    d = sd_rrect(o.px, c, half, r);
    let border = o.p.y;
    if (border > 0.0) {
      let inner = d + border;
      col = mix(o.border_color, o.color, clamp(0.5 - inner, 0.0, 1.0));
    }
  } else if (kind < 1.5) {
    let c = o.rect.xy + o.rect.zw * 0.5;
    let ro = o.q.x;
    let w = o.q.y;
    let mid = ro - w * 0.5;
    let v = o.px - c;
    var a = atan2(v.x, -v.y);
    if (a < 0.0) { a = a + TAU; }
    var rel = a - o.q.z;
    rel = rel - floor(rel / TAU) * TAU;
    if (rel <= o.q.w) {
      d = abs(length(v) - mid) - w * 0.5;
    } else {
      let s = o.q.z;
      let e = o.q.z + o.q.w;
      let p1 = c + vec2<f32>(sin(s), -cos(s)) * mid;
      let p2 = c + vec2<f32>(sin(e), -cos(e)) * mid;
      d = min(length(o.px - p1), length(o.px - p2)) - w * 0.5;
    }
  } else {
    d = sd_segment(o.px, o.q.xy, o.q.zw) - o.p.x;
  }
  let a = clamp(0.5 - d, 0.0, 1.0) * col.a;
  return vec4<f32>(col.rgb * a, a);
}

struct TexIn {
  @location(0) p01: vec4<f32>,
  @location(1) p23: vec4<f32>,
  @location(2) uv: vec4<f32>,
  @location(3) color: vec4<f32>,
  @location(4) mode: vec4<f32>,
};
struct TexOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) uv: vec2<f32>,
  @location(1) @interpolate(flat) color: vec4<f32>,
  @location(2) @interpolate(flat) mode: vec4<f32>,
};
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;

@vertex fn vs_tex(@builtin(vertex_index) vi: u32, i: TexIn) -> TexOut {
  var px: vec2<f32>;
  if (vi == 0u) { px = i.p01.xy; } else if (vi == 1u) { px = i.p01.zw; } else if (vi == 2u) { px = i.p23.xy; } else { px = i.p23.zw; }
  let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
  var o: TexOut;
  o.pos = to_ndc(px);
  o.uv = i.uv.xy + corner * i.uv.zw;
  o.color = i.color;
  o.mode = i.mode;
  return o;
}

@fragment fn fs_tex(o: TexOut) -> @location(0) vec4<f32> {
  let t = textureSample(tex, smp, o.uv);
  if (o.mode.x < 0.5) {
    let a = t.r * o.color.a;
    return vec4<f32>(o.color.rgb * a, a);
  }
  if (o.mode.y > 0.5) {
    let m = t.a * o.color.a;
    return vec4<f32>(o.color.rgb * m, m);
  }
  let a = t.a * o.color.a;
  return vec4<f32>(t.rgb * a, a);
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct ShapeInst {
    rect: [f32; 4],
    color: [f32; 4],
    border_color: [f32; 4],
    p: [f32; 4],
    q: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TexInst {
    p01: [f32; 4],
    p23: [f32; 4],
    uv: [f32; 4],
    color: [f32; 4],
    mode: [f32; 4],
}

fn bytes<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: plain `repr(C)` structs of f32, no padding.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), std::mem::size_of_val(v)) }
}

fn rgba(c: Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a]
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    face: FaceId,
    id: GlyphId,
    /// Size in quarter pixels.
    px4: u32,
}

#[derive(Clone, Copy)]
struct AtlasSlot {
    /// Texel rect in the atlas; width 0 for a glyph with no ink (a space).
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    left: i32,
    top: i32,
}

const ATLAS: u32 = 1024;

/// A shelf packer for the glyph atlas.
struct Shelves {
    x: u32,
    y: u32,
    row_h: u32,
}

impl Shelves {
    fn place(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        if self.x + w + 1 > ATLAS {
            self.x = 0;
            self.y += self.row_h + 1;
            self.row_h = 0;
        }
        if self.y + h + 1 > ATLAS {
            return None;
        }
        let at = (self.x, self.y);
        self.x += w + 1;
        self.row_h = self.row_h.max(h);
        Some(at)
    }
}

struct Image {
    bind: wgpu::BindGroup,
}

enum Cmd {
    Shapes(std::ops::Range<u32>),
    Tex { image: Option<u32>, range: std::ops::Range<u32> },
    Scissor([u32; 4]),
}

/// Draws scenes onto a target of a given format. Device pixels = vp × `scale`.
pub struct Renderer {
    pub scale: f32,
    shapes: wgpu::RenderPipeline,
    textured: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    tex_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    atlas: wgpu::Texture,
    atlas_bind: wgpu::BindGroup,
    shelves: Shelves,
    glyphs: HashMap<GlyphKey, AtlasSlot>,
    images: HashMap<u32, Image>,
    shape_buf: Option<wgpu::Buffer>,
    tex_buf: Option<wgpu::Buffer>,
    /// Frames drawn and the time of the last, for benchmarks.
    pub frames: u64,
}

impl Renderer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, scale: f32) -> Renderer {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("wui"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wui globals"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let g_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &g_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }],
        });
        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let blend = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
        };
        let target = [Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })];
        let strip = wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() };
        let attrs = |n: u32| -> Vec<wgpu::VertexAttribute> {
            (0..n).map(|i| wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: u64::from(i) * 16, shader_location: i }).collect()
        };
        let shape_attrs = attrs(5);
        let tex_attrs = attrs(5);
        let shapes_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&g_layout)], immediate_size: 0 });
        let tex_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&g_layout), Some(&tex_layout)], immediate_size: 0 });
        let shapes = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("wui shapes"),
            layout: Some(&shapes_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_shape"),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: 80, step_mode: wgpu::VertexStepMode::Instance, attributes: &shape_attrs })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs_shape"), targets: &target, compilation_options: Default::default() }),
            primitive: strip,
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let textured = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("wui textured"),
            layout: Some(&tex_pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_tex"),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: 80, step_mode: wgpu::VertexStepMode::Instance, attributes: &tex_attrs })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs_tex"), targets: &target, compilation_options: Default::default() }),
            primitive: strip,
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wui atlas"),
            size: wgpu::Extent3d { width: ATLAS, height: ATLAS, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let atlas_bind = Self::bind_texture(device, &tex_layout, &sampler, &atlas);
        Renderer {
            scale,
            shapes,
            textured,
            globals,
            globals_bind,
            tex_layout,
            sampler,
            atlas,
            atlas_bind,
            shelves: Shelves { x: 0, y: 0, row_h: 0 },
            glyphs: HashMap::new(),
            images: HashMap::new(),
            shape_buf: None,
            tex_buf: None,
            frames: 0,
        }
    }

    fn bind_texture(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, t: &wgpu::Texture) -> wgpu::BindGroup {
        let view = t.create_view(&Default::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        })
    }

    /// Set image `id` from straight RGBA pixels, replacing any image of that id.
    pub fn set_image(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, id: u32, width: u32, height: u32, rgba: &[u8]) {
        if width == 0 || height == 0 || rgba.len() < (width * height * 4) as usize {
            return;
        }
        let t = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wui image"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &rgba[..(width * height * 4) as usize],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * width), rows_per_image: Some(height) },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        let bind = Self::bind_texture(device, &self.tex_layout, &self.sampler, &t);
        self.images.insert(id, Image { bind });
    }

    pub fn remove_image(&mut self, id: u32) {
        self.images.remove(&id);
    }

    pub fn has_image(&self, id: u32) -> bool {
        self.images.contains_key(&id)
    }

    fn glyph(&mut self, queue: &wgpu::Queue, fonts: &Fonts, face: FaceId, id: GlyphId, px: f32) -> Option<AtlasSlot> {
        let key = GlyphKey { face, id, px4: (px * 4.0).round() as u32 };
        if let Some(s) = self.glyphs.get(&key) {
            return Some(*s);
        }
        let slot = match rasterize(fonts, face, id, key.px4 as f32 / 4.0) {
            None => AtlasSlot { x: 0, y: 0, w: 0, h: 0, left: 0, top: 0 },
            Some(r) => {
                let (x, y) = match self.shelves.place(r.width, r.height) {
                    Some(p) => p,
                    None => {
                        // Full: start again. Glyphs drawn this frame before now are redrawn next frame.
                        self.glyphs.clear();
                        self.shelves = Shelves { x: 0, y: 0, row_h: 0 };
                        self.shelves.place(r.width, r.height)?
                    }
                };
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo { texture: &self.atlas, mip_level: 0, origin: wgpu::Origin3d { x, y, z: 0 }, aspect: wgpu::TextureAspect::All },
                    &r.coverage,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(r.width), rows_per_image: Some(r.height) },
                    wgpu::Extent3d { width: r.width, height: r.height, depth_or_array_layers: 1 },
                );
                AtlasSlot { x, y, w: r.width, h: r.height, left: r.left, top: r.top }
            }
        };
        self.glyphs.insert(key, slot);
        Some(slot)
    }

    /// Draw `scene` onto `view`, `size` device pixels.
    pub fn draw(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, view: &wgpu::TextureView, size: (u32, u32), fonts: &Fonts, scene: &Scene) {
        let s = self.scale;
        queue.write_buffer(&self.globals, 0, bytes(&[size.0 as f32, size.1 as f32, 0.0, 0.0]));
        let mut shapes: Vec<ShapeInst> = Vec::new();
        let mut texs: Vec<TexInst> = Vec::new();
        let mut cmds: Vec<Cmd> = Vec::new();
        let mut clips: Vec<[u32; 4]> = Vec::new();
        let full = [0, 0, size.0, size.1];
        let push_shape = |cmds: &mut Vec<Cmd>, shapes: &mut Vec<ShapeInst>, inst: ShapeInst| {
            let i = shapes.len() as u32;
            shapes.push(inst);
            if let Some(Cmd::Shapes(r)) = cmds.last_mut() {
                if r.end == i {
                    r.end = i + 1;
                    return;
                }
            }
            cmds.push(Cmd::Shapes(i..i + 1));
        };
        let push_tex = |cmds: &mut Vec<Cmd>, texs: &mut Vec<TexInst>, image: Option<u32>, inst: TexInst| {
            let i = texs.len() as u32;
            texs.push(inst);
            if let Some(Cmd::Tex { image: im, range }) = cmds.last_mut() {
                if *im == image && range.end == i {
                    range.end = i + 1;
                    return;
                }
            }
            cmds.push(Cmd::Tex { image, range: i..i + 1 });
        };
        for p in &scene.prims {
            match p {
                Prim::Rect { rect, color, radius, border, border_color } => {
                    push_shape(&mut cmds, &mut shapes, ShapeInst {
                        rect: [rect.x * s, rect.y * s, rect.w * s, rect.h * s],
                        color: rgba(*color),
                        border_color: rgba(*border_color),
                        p: [radius * s, border * s, 0.0, 0.0],
                        q: [0.0; 4],
                    });
                }
                Prim::Arc { center, radius, width, start, sweep, color } => {
                    let r = radius * s;
                    push_shape(&mut cmds, &mut shapes, ShapeInst {
                        rect: [center.0 * s - r - 1.0, center.1 * s - r - 1.0, 2.0 * r + 2.0, 2.0 * r + 2.0],
                        color: rgba(*color),
                        border_color: [0.0; 4],
                        p: [0.0, 0.0, 1.0, 0.0],
                        q: [r, width * s, *start, *sweep],
                    });
                }
                Prim::Segment { a, b, width, color } => {
                    let hw = width * s / 2.0;
                    let (ax, ay, bx, by) = (a.0 * s, a.1 * s, b.0 * s, b.1 * s);
                    let (x0, y0) = (ax.min(bx) - hw - 1.0, ay.min(by) - hw - 1.0);
                    let (x1, y1) = (ax.max(bx) + hw + 1.0, ay.max(by) + hw + 1.0);
                    push_shape(&mut cmds, &mut shapes, ShapeInst {
                        rect: [x0, y0, x1 - x0, y1 - y0],
                        color: rgba(*color),
                        border_color: [0.0; 4],
                        p: [hw, 0.0, 2.0, 0.0],
                        q: [ax, ay, bx, by],
                    });
                }
                Prim::Glyph { face, id, x, y, size, color } => {
                    let Some(slot) = self.glyph(queue, fonts, *face, *id, size * s) else { continue };
                    if slot.w == 0 {
                        continue;
                    }
                    let gx = (x * s).round() + slot.left as f32;
                    let gy = (y * s).round() + slot.top as f32;
                    let (w, h) = (slot.w as f32, slot.h as f32);
                    let a = ATLAS as f32;
                    push_tex(&mut cmds, &mut texs, None, TexInst {
                        p01: [gx, gy, gx + w, gy],
                        p23: [gx, gy + h, gx + w, gy + h],
                        uv: [slot.x as f32 / a, slot.y as f32 / a, w / a, h / a],
                        color: rgba(*color),
                        mode: [0.0; 4],
                    });
                }
                Prim::Image { id, corners, opacity } => {
                    if !self.images.contains_key(id) {
                        continue;
                    }
                    let c = corners.map(|(x, y)| (x * s, y * s));
                    push_tex(&mut cmds, &mut texs, Some(*id), TexInst {
                        p01: [c[0].0, c[0].1, c[1].0, c[1].1],
                        p23: [c[2].0, c[2].1, c[3].0, c[3].1],
                        uv: [0.0, 0.0, 1.0, 1.0],
                        color: [1.0, 1.0, 1.0, *opacity],
                        mode: [1.0, 0.0, 0.0, 0.0],
                    });
                }
                Prim::Mask { id, corners, color } => {
                    if !self.images.contains_key(id) {
                        continue;
                    }
                    let c = corners.map(|(x, y)| (x * s, y * s));
                    push_tex(&mut cmds, &mut texs, Some(*id), TexInst {
                        p01: [c[0].0, c[0].1, c[1].0, c[1].1],
                        p23: [c[2].0, c[2].1, c[3].0, c[3].1],
                        uv: [0.0, 0.0, 1.0, 1.0],
                        color: rgba(*color),
                        mode: [1.0, 1.0, 0.0, 0.0],
                    });
                }
                Prim::PushClip(r) => {
                    let px = Rect::new(r.x * s, r.y * s, r.w * s, r.h * s);
                    let cur = clips.last().copied().unwrap_or(full);
                    let cur = Rect::new(cur[0] as f32, cur[1] as f32, cur[2] as f32, cur[3] as f32);
                    let i = px.intersect(&cur);
                    let c = [i.x.floor() as u32, i.y.floor() as u32, i.w.ceil() as u32, i.h.ceil() as u32];
                    clips.push(c);
                    cmds.push(Cmd::Scissor(c));
                }
                Prim::PopClip => {
                    clips.pop();
                    cmds.push(Cmd::Scissor(clips.last().copied().unwrap_or(full)));
                }
            }
        }
        let upload = |device: &wgpu::Device, slot: &mut Option<wgpu::Buffer>, data: &[u8]| {
            if data.is_empty() {
                return;
            }
            let need = data.len() as u64;
            if slot.as_ref().is_none_or(|b| b.size() < need) {
                *slot = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("wui instances"),
                    size: need.next_power_of_two(),
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
            }
            if let Some(b) = slot {
                queue.write_buffer(b, 0, data);
            }
        };
        upload(device, &mut self.shape_buf, bytes(&shapes));
        upload(device, &mut self.tex_buf, bytes(&texs));

        let mut enc = device.create_command_encoder(&Default::default());
        {
            let c = scene.clear;
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("wui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: f64::from(c.r), g: f64::from(c.g), b: f64::from(c.b), a: f64::from(c.a) }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_bind_group(0, &self.globals_bind, &[]);
            for cmd in &cmds {
                match cmd {
                    Cmd::Scissor(r) => {
                        if r[2] > 0 && r[3] > 0 {
                            let x = r[0].min(size.0);
                            let y = r[1].min(size.1);
                            pass.set_scissor_rect(x, y, r[2].min(size.0 - x), r[3].min(size.1 - y));
                        }
                    }
                    Cmd::Shapes(range) => {
                        if let Some(b) = &self.shape_buf {
                            pass.set_pipeline(&self.shapes);
                            pass.set_vertex_buffer(0, b.slice(..));
                            pass.draw(0..4, range.clone());
                        }
                    }
                    Cmd::Tex { image, range } => {
                        let bind = match image {
                            None => &self.atlas_bind,
                            Some(id) => match self.images.get(id) {
                                Some(im) => &im.bind,
                                None => continue,
                            },
                        };
                        if let Some(b) = &self.tex_buf {
                            pass.set_pipeline(&self.textured);
                            pass.set_bind_group(1, bind, &[]);
                            pass.set_vertex_buffer(0, b.slice(..));
                            pass.draw(0..4, range.clone());
                        }
                    }
                }
            }
        }
        queue.submit([enc.finish()]);
        self.frames += 1;
    }
}

/// A GPU and a renderer with no window, for tests and the gallery: draws a scene and reads it back.
pub struct Headless {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub renderer: Renderer,
    pub size: (u32, u32),
    target: wgpu::Texture,
}

impl Headless {
    pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

    pub fn new(size: (u32, u32), scale: f32) -> Result<Headless, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).map_err(|e| format!("device: {e}"))?;
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wui headless"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let renderer = Renderer::new(&device, Self::FORMAT, scale);
        Ok(Headless { device, queue, renderer, size, target })
    }

    pub fn set_image(&mut self, id: u32, width: u32, height: u32, rgba: &[u8]) {
        self.renderer.set_image(&self.device, &self.queue, id, width, height, rgba);
    }

    /// Draw and read back straight RGBA rows.
    pub fn render(&mut self, fonts: &Fonts, scene: &Scene) -> Vec<u8> {
        let view = self.target.create_view(&Default::default());
        self.renderer.draw(&self.device, &self.queue, &view, self.size, fonts, scene);
        let (w, h) = self.size;
        let row = (w * 4).div_ceil(256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &self.target, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let Ok(data) = slice.get_mapped_range() else { return Vec::new() };
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let start = (y * row) as usize;
            out.extend_from_slice(&data[start..start + (w * 4) as usize]);
        }
        drop(data);
        buf.unmap();
        // Premultiplied over an opaque clear stays opaque; nothing to undo.
        out
    }
}

//! The wgpu stage: draws a pane's shapes into an offscreen
//! texture with our own pipeline, adds bloom, and composites the
//! result into egui's frame through a paint callback.
//!
//! Per pane and frame:
//!
//! 1. **Scene:** the triangles from [`crate::draw::Canvas`], drawn onto black
//!    at full resolution. The washes come first and fill a depth buffer. Then
//!    the dots and the lines are drawn twice: faintly where a wash is in front of them, and
//!    brightly where none is. Fog comes between the washes and the lines, from
//!    a texture of half the size.
//! 2. **Bright pass:** what is brighter than [`BLOOM_THRESHOLD`], at half
//!    resolution.
//! 3. **Tight layer:** a Gaussian blur at half resolution.
//! 4. **Wide layer:** the tight layer, downsampled to quarter resolution and
//!    blurred again with a wider step.
//! 5. **Composite:** scene plus both layers at [`BLOOM_STRENGTH`], drawn into
//!    egui's render pass. Labels are painted by egui after it, so text is crisp.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{self, Color32, Rect, Shape};
use eframe::egui_wgpu::wgpu::util::DeviceExt;
use eframe::egui_wgpu::{self, wgpu};

use crate::fog::Volume;

/// Bloom keeps what is brighter than this (27% luma).
pub const BLOOM_THRESHOLD: f32 = 0.27;
/// Strength of each of the two blur layers at a glow of 1.
pub const BLOOM_STRENGTH: f32 = 1.0 / 3.0;
/// Blur steps, in texels of each layer. The shader's kernel is 3 steps wide
/// (sigma), so the tight layer spreads about 3 px and the wide one about 12 px
/// (at one pixel per point).
const TIGHT_STEP: f32 = 0.5;
const WIDE_STEP: f32 = 1.0;

/// Offscreen color format: float, so bloom sums do not band or clip early.
const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Bytes per vertex: position (3 × f32) and two colors (4 × u8 each).
const VERTEX_SIZE: usize = 20;
/// Bytes per dot: 8 × f32 and a color.
const DOT_SIZE: usize = 36;

/// A pane's stage geometry, ready for the GPU: triangles whose positions are
/// already in the pane's clip space (-1..1, y up; depth 1 near, 0 far).
#[derive(Debug, Clone, Default)]
pub struct StageMesh {
    vertices: Vec<u8>,
    washes: Vec<u32>,
    lines: Vec<u32>,
    dots: Vec<u8>,
    pub fog: Option<StageFog>,
}

/// Fog as the GPU takes it: see `Fog` in `stage.wgsl`.
#[derive(Debug, Clone)]
pub struct StageFog {
    pub volume: Arc<Volume>,
    pub params: Vec<f32>,
}

/// A round dot that faces the eye.
pub struct StageDot {
    pub at: [f32; 3],
    /// Across and up, in clip space.
    pub radius: [f32; 2],
    /// The share of the radius over which it fades away.
    pub rim: f32,
    /// In view, and behind a wash.
    pub alpha: [f32; 2],
    /// Opaque.
    pub color: Color32,
}

impl StageMesh {
    /// Adds a vertex, colored `seen` in view and `hidden` behind a wash.
    pub fn vertex(&mut self, at: [f32; 3], seen: Color32, hidden: Color32) -> u32 {
        let index = (self.vertices.len() / VERTEX_SIZE) as u32;
        for v in at {
            self.vertices.extend_from_slice(&v.to_ne_bytes());
        }
        self.vertices.extend_from_slice(&seen.to_array());
        self.vertices.extend_from_slice(&hidden.to_array());
        index
    }

    /// Dots go over the washes and under the lines, in the order they are added.
    pub fn dot(&mut self, d: &StageDot) {
        let [x, y, z] = d.at;
        let ([w, h], [seen, hidden]) = (d.radius, d.alpha);
        for v in [x, y, z, w, h, d.rim, seen, hidden] {
            self.dots.extend_from_slice(&v.to_ne_bytes());
        }
        self.dots.extend_from_slice(&d.color.to_array());
    }

    /// Of washes only the nearest shows.
    pub fn wash_triangle(&mut self, t: [u32; 3]) {
        self.washes.extend(t);
    }

    /// Lines go over the washes, in the order they are added.
    pub fn line_triangle(&mut self, t: [u32; 3]) {
        self.lines.extend(t);
    }
}

/// The paint callback for one pane. Put it on the stage with
/// [`StageCallback::shape`].
pub struct StageCallback {
    /// Which pane: each keeps its own offscreen textures.
    pub key: u64,
    pub mesh: Arc<StageMesh>,
    /// Size of the pane in physical pixels.
    pub size_px: [u32; 2],
    /// Strength of the bloom, in units of [`BLOOM_STRENGTH`].
    pub glow: f32,
}

impl StageCallback {
    pub fn new(
        key: u64,
        mesh: Arc<StageMesh>,
        rect: Rect,
        pixels_per_point: f32,
        glow: f32,
    ) -> Self {
        let px = |v: f32| ((v * pixels_per_point).round() as u32).max(1);
        StageCallback {
            key,
            mesh,
            size_px: [px(rect.width()), px(rect.height())],
            glow,
        }
    }

    /// The egui shape that runs this callback over `rect`.
    pub fn shape(self, rect: Rect) -> Shape {
        Shape::Callback(egui_wgpu::Callback::new_paint_callback(rect, self))
    }
}

impl egui_wgpu::CallbackTrait for StageCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(stage) = resources.get_mut::<StageRenderer>() {
            stage.prepare(device, queue, self);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(stage) = resources.get::<StageRenderer>() {
            stage.paint(pass, self.key);
        }
    }
}

/// Pipelines and per-pane textures. Create one at startup and insert it into
/// egui-wgpu's callback resources.
pub struct StageRenderer {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    wash: wgpu::RenderPipeline,
    hidden: wgpu::RenderPipeline,
    seen: wgpu::RenderPipeline,
    /// Behind a wash, and in view.
    dots: [wgpu::RenderPipeline; 2],
    fog_layout: wgpu::BindGroupLayout,
    fog: wgpu::RenderPipeline,
    /// Lays the fog over the scene.
    over: wgpu::RenderPipeline,
    bright: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    copy: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    targets: HashMap<u64, Targets>,
}

/// A pane's offscreen textures, buffers and bind groups.
struct Targets {
    size: [u32; 2],
    scene: wgpu::TextureView,
    depth: wgpu::TextureView,
    half: [wgpu::TextureView; 2],
    quarter: [wgpu::TextureView; 2],
    /// Fog before it is laid over the scene, and the group for that.
    fog: (wgpu::TextureView, wgpu::BindGroup),
    /// The volume on the GPU, and the group that goes with it.
    volume: Option<(Arc<Volume>, wgpu::Buffer, wgpu::BindGroup)>,
    /// Bright, tight h, tight v, down, wide h, wide v: (group, output).
    passes: Vec<(wgpu::BindGroup, Post)>,
    composite: wgpu::BindGroup,
    composite_params: wgpu::Buffer,
    vertices: Option<wgpu::Buffer>,
    indices: Option<wgpu::Buffer>,
    dots: Option<wgpu::Buffer>,
    /// Indices of washes, then of lines, and the dots.
    counts: [u32; 3],
    /// The mesh now in the buffers.
    uploaded: Option<Arc<StageMesh>>,
    /// Whether there was bloom when the textures were last rendered with.
    rendered_bloom: Option<bool>,
}

/// Which pipeline and output texture a post pass uses.
#[derive(Clone, Copy)]
enum Post {
    Bright,
    TightH,
    TightV,
    Down,
    WideH,
    WideV,
}

impl StageRenderer {
    /// `format` is the format of the render pass the composite draws into
    /// (egui-wgpu's `target_format`). The composite assumes egui's default
    /// pass: one sample and no depth buffer.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("block_stage"),
            source: wgpu::ShaderSource::Wgsl(include_str!("stage.wgsl").into()),
        });
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                multisampled: false,
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("block_post"),
            entries: &[
                texture(0),
                texture(1),
                texture(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("block_post"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("block_scene"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let post_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("block_post"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: VERTEX_SIZE as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4, 2 => Unorm8x4],
        };
        // Premultiplied alpha, as egui blends.
        let premultiplied = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };
        let pipeline = |label: &str,
                        layout: &wgpu::PipelineLayout,
                        vs: &str,
                        buffers: &[Option<wgpu::VertexBufferLayout>],
                        fs: &str,
                        format: wgpu::TextureFormat,
                        blend: Option<wgpu::BlendState>,
                        depth: Option<(wgpu::CompareFunction, bool)>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    buffers,
                    compilation_options: Default::default(),
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: depth.map(|(compare, write)| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let scene = |label, vs, blend, compare, write| {
            pipeline(
                label,
                &scene_layout,
                vs,
                &[Some(vertex_layout.clone())],
                "fs_scene",
                HDR,
                blend,
                Some((compare, write)),
            )
        };
        // Depth is 1 near and 0 far, so nearer is greater.
        use wgpu::CompareFunction::{Greater, GreaterEqual, Less};
        let lines = Some(premultiplied);
        let wash = scene("block_wash", "vs_seen", None, Greater, true);
        let hidden = scene("block_hidden", "vs_hidden", lines, Less, false);
        let seen = scene("block_seen", "vs_seen", lines, GreaterEqual, false);
        let dot_layout = wgpu::VertexBufferLayout {
            array_stride: DOT_SIZE as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3, 1 => Float32x2, 2 => Float32, 3 => Float32x2, 4 => Unorm8x4
            ],
        };
        let dots = [("vs_dot_hidden", Less), ("vs_dot_seen", GreaterEqual)].map(|(vs, compare)| {
            pipeline(
                "block_dots",
                &scene_layout,
                vs,
                &[Some(dot_layout.clone())],
                "fs_dot",
                HDR,
                lines,
                Some((compare, false)),
            )
        });
        let fog_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("block_fog"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                    },
                    ..texture(0)
                },
                wgpu::BindGroupLayoutEntry {
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    ..texture(1)
                },
                wgpu::BindGroupLayoutEntry {
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    ..texture(3)
                },
                wgpu::BindGroupLayoutEntry {
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    ..texture(4)
                },
            ],
        });
        let fog_group = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("block_fog"),
            bind_group_layouts: &[Some(&fog_layout)],
            immediate_size: 0,
        });
        let fog = pipeline(
            "block_fog",
            &fog_group,
            "vs_full",
            &[],
            "fs_fog",
            HDR,
            None,
            None,
        );
        let over = pipeline(
            "block_over",
            &post_layout,
            "vs_full",
            &[],
            "fs_over",
            HDR,
            lines,
            Some((wgpu::CompareFunction::Always, false)),
        );
        let post = |label, fs| pipeline(label, &post_layout, "vs_full", &[], fs, HDR, None, None);
        let bright = post("block_bright", "fs_bright");
        let blur = post("block_blur", "fs_blur");
        let copy = post("block_copy", "fs_copy");
        let composite = pipeline(
            "block_composite",
            &post_layout,
            "vs_full",
            &[],
            if format.is_srgb() {
                "fs_composite_linear"
            } else {
                "fs_composite_gamma"
            },
            format,
            None,
            None,
        );

        StageRenderer {
            layout,
            sampler,
            wash,
            hidden,
            seen,
            dots,
            fog_layout,
            fog,
            over,
            bright,
            blur,
            copy,
            composite,
            targets: HashMap::new(),
        }
    }

    /// Uploads the pane's mesh and draws the scene and bloom textures.
    ///
    /// This submits its own commands. eframe throws away egui's encoder when
    /// the window has no frame to show (covered or minimized), and the
    /// textures, taken for up to date, would then stay blank.
    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, call: &StageCallback) {
        let stale = self
            .targets
            .get(&call.key)
            .is_none_or(|t| t.size != call.size_px);
        if stale {
            let targets = self.make_targets(device, call.size_px);
            self.targets.insert(call.key, targets);
        }
        let t = self.targets.get_mut(&call.key).expect("inserted above");

        let strength = call.glow * BLOOM_STRENGTH;
        let bloom = call.glow > 0.0;
        queue.write_buffer(&t.composite_params, 0, &params([0.0, 0.0, strength, 0.0]));
        // The app reuses its mesh while nothing moves, so most frames (hover,
        // panel clicks) upload nothing.
        let same_mesh = t
            .uploaded
            .as_ref()
            .is_some_and(|m| Arc::ptr_eq(m, &call.mesh));
        // Same mesh, same bloom: the offscreen textures already hold this
        // frame, so only the composite runs.
        if same_mesh && t.rendered_bloom == Some(bloom) {
            return;
        }
        t.rendered_bloom = Some(bloom);
        if !same_mesh {
            t.uploaded = Some(Arc::clone(&call.mesh));
            upload(
                device,
                queue,
                &mut t.vertices,
                &call.mesh.vertices,
                wgpu::BufferUsages::VERTEX,
            );
            let indices: Vec<u8> = call
                .mesh
                .washes
                .iter()
                .chain(&call.mesh.lines)
                .flat_map(|i| i.to_ne_bytes())
                .collect();
            upload(
                device,
                queue,
                &mut t.indices,
                &indices,
                wgpu::BufferUsages::INDEX,
            );
            upload(
                device,
                queue,
                &mut t.dots,
                &call.mesh.dots,
                wgpu::BufferUsages::VERTEX,
            );
            let [washes, lines] = [&call.mesh.washes, &call.mesh.lines].map(|i| i.len() as u32);
            t.counts = [washes, lines, (call.mesh.dots.len() / DOT_SIZE) as u32];
        }

        if let Some(fog) = &call.mesh.fog {
            let params: Vec<u8> = fog.params.iter().flat_map(|f| f.to_ne_bytes()).collect();
            match &t.volume {
                Some((v, buffer, _)) if Arc::ptr_eq(v, &fog.volume) => {
                    queue.write_buffer(buffer, 0, &params);
                }
                _ => {
                    let made = make_volume(
                        device,
                        queue,
                        &self.fog_layout,
                        &self.sampler,
                        &t.depth,
                        &fog.volume,
                        &params,
                    );
                    t.volume = Some((Arc::clone(&fog.volume), made.0, made.1));
                }
            }
        } else {
            t.volume = None;
        }

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("block_stage"),
        });
        {
            let [washes, lines, dots] = t.counts;
            let mut pass = begin(&mut encoder, &t.scene, Some(&t.depth), true, "block_scene");
            if let (Some(v), Some(i)) = (&t.vertices, &t.indices) {
                pass.set_vertex_buffer(0, v.slice(..));
                pass.set_index_buffer(i.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.wash);
                pass.draw_indexed(0..washes, 0, 0..1);
            }
            if let Some((_, _, group)) = &t.volume {
                // The fog has to know how far away the washes are.
                drop(pass);
                let mut fog = begin(&mut encoder, &t.fog.0, None, true, "block_fog");
                fog.set_pipeline(&self.fog);
                fog.set_bind_group(0, group, &[]);
                fog.draw(0..3, 0..1);
                drop(fog);
                pass = begin(&mut encoder, &t.scene, Some(&t.depth), false, "block_scene");
                pass.set_pipeline(&self.over);
                pass.set_bind_group(0, &t.fog.1, &[]);
                pass.draw(0..3, 0..1);
            }
            if let Some(d) = &t.dots {
                pass.set_vertex_buffer(0, d.slice(..));
                for pipeline in &self.dots {
                    pass.set_pipeline(pipeline);
                    pass.draw(0..6, 0..dots);
                }
            }
            if let (Some(v), Some(i)) = (&t.vertices, &t.indices) {
                pass.set_vertex_buffer(0, v.slice(..));
                pass.set_index_buffer(i.slice(..), wgpu::IndexFormat::Uint32);
                for pipeline in [&self.hidden, &self.seen] {
                    pass.set_pipeline(pipeline);
                    pass.draw_indexed(washes..washes + lines, 0, 0..1);
                }
            }
        }
        // With bloom off the composite ignores the layers, so skip them.
        let passes = if bloom { &t.passes[..] } else { &[] };
        for (group, post) in passes {
            let (pipeline, out) = match post {
                Post::Bright => (&self.bright, &t.half[0]),
                Post::TightH => (&self.blur, &t.half[1]),
                Post::TightV => (&self.blur, &t.half[0]),
                Post::Down => (&self.copy, &t.quarter[0]),
                Post::WideH => (&self.blur, &t.quarter[1]),
                Post::WideV => (&self.blur, &t.quarter[0]),
            };
            let mut pass = begin(&mut encoder, out, None, true, "block_post");
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
    }

    /// Draws the pane's composite into the current pass, over its viewport.
    pub fn paint(&self, pass: &mut wgpu::RenderPass<'_>, key: u64) {
        if let Some(t) = self.targets.get(&key) {
            pass.set_pipeline(&self.composite);
            pass.set_bind_group(0, &t.composite, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// The same into a texture, for a picture that is not on screen.
    pub fn paint_into(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        key: u64,
    ) {
        let mut pass = begin(encoder, target, None, true, "block_export");
        self.paint(&mut pass, key);
    }

    fn make_targets(&self, device: &wgpu::Device, size: [u32; 2]) -> Targets {
        let tex = |w: u32, h: u32, format, label| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: w.max(1),
                        height: h.max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let [w, h] = size;
        let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
        let (qw, qh) = (hw.div_ceil(2), hh.div_ceil(2));
        let scene = tex(w, h, HDR, "block_scene");
        let depth = tex(w, h, DEPTH, "block_depth");
        let half = [
            tex(hw, hh, HDR, "block_half"),
            tex(hw, hh, HDR, "block_half"),
        ];
        let quarter = [
            tex(qw, qh, HDR, "block_quarter"),
            tex(qw, qh, HDR, "block_quarter"),
        ];

        let group = |src: &wgpu::TextureView,
                     t1: &wgpu::TextureView,
                     t2: &wgpu::TextureView,
                     p: [f32; 4]| {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("block_params"),
                contents: &params(p),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("block_post"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(src),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(t1),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(t2),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: buffer.as_entire_binding(),
                    },
                ],
            });
            (group, buffer)
        };
        let (hx, hy) = (TIGHT_STEP / hw as f32, TIGHT_STEP / hh as f32);
        let (qx, qy) = (WIDE_STEP / qw as f32, WIDE_STEP / qh as f32);
        // Unused texture slots get the scene view; the shaders ignore them.
        let passes = vec![
            (
                group(&scene, &scene, &scene, [0.0, 0.0, 0.0, BLOOM_THRESHOLD]).0,
                Post::Bright,
            ),
            (
                group(&half[0], &scene, &scene, [hx, 0.0, 0.0, 0.0]).0,
                Post::TightH,
            ),
            (
                group(&half[1], &scene, &scene, [0.0, hy, 0.0, 0.0]).0,
                Post::TightV,
            ),
            (group(&half[0], &scene, &scene, [0.0; 4]).0, Post::Down),
            (
                group(&quarter[0], &scene, &scene, [qx, 0.0, 0.0, 0.0]).0,
                Post::WideH,
            ),
            (
                group(&quarter[1], &scene, &scene, [0.0, qy, 0.0, 0.0]).0,
                Post::WideV,
            ),
        ];
        let (composite, composite_params) = group(
            &scene,
            &half[0],
            &quarter[0],
            [0.0, 0.0, BLOOM_STRENGTH, 0.0],
        );
        let fog = tex(hw, hh, HDR, "block_fog");
        let over = group(&fog, &fog, &fog, [0.0; 4]).0;
        Targets {
            size,
            fog: (fog, over),
            volume: None,
            scene,
            depth,
            half,
            quarter,
            passes,
            composite,
            composite_params,
            vertices: None,
            indices: None,
            dots: None,
            counts: [0; 3],
            uploaded: None,
            rendered_bloom: None,
        }
    }
}

fn params(p: [f32; 4]) -> Vec<u8> {
    p.iter().flat_map(|f| f.to_ne_bytes()).collect()
}

/// Writes `data` into `buffer`, growing it (to a power of two) if needed.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffer: &mut Option<wgpu::Buffer>,
    data: &[u8],
    usage: wgpu::BufferUsages,
) {
    if data.is_empty() {
        return;
    }
    let needed = data.len() as u64;
    if buffer.as_ref().is_none_or(|b| b.size() < needed) {
        *buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("block_mesh"),
            size: needed.next_power_of_two(),
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
    }
    queue.write_buffer(buffer.as_ref().expect("made above"), 0, data);
}

/// The buffer for the parameters of a fog, and its bind group.
fn make_volume(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    depth: &wgpu::TextureView,
    volume: &Volume,
    params: &[u8],
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let [width, height, depth_or_array_layers] = volume.size;
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("block_volume"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: HDR,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &volume.texels,
    );
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("block_fog"),
        contents: params,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let view = texture.create_view(&Default::default());
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("block_fog"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(depth),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: buffer.as_entire_binding(),
            },
        ],
    });
    (buffer, group)
}

/// A render pass that clears `view` to black, and `depth` to far away. Or that
/// goes on where the last one ended, if not `fresh`.
fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &'a wgpu::TextureView,
    depth: Option<&'a wgpu::TextureView>,
    fresh: bool,
    label: &str,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            resolve_target: None,
            ops: wgpu::Operations {
                load: if fresh {
                    wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                } else {
                    wgpu::LoadOp::Load
                },
                store: wgpu::StoreOp::Store,
            },
            depth_slice: None,
        })],
        depth_stencil_attachment: depth.map(|view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: if fresh {
                    wgpu::LoadOp::Clear(0.0)
                } else {
                    wgpu::LoadOp::Load
                },
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        occlusion_query_set: None,
        timestamp_writes: None,
        multiview_mask: None,
    })
}

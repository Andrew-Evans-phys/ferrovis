//! The wgpu stage: draws a pane's shapes into an offscreen
//! texture with our own pipeline, adds bloom, and composites the
//! result into egui's frame through a paint callback.
//!
//! Per pane and frame:
//!
//! 1. **Scene:** the shapes from [`crate::block::block_shapes`],
//!    tessellated by egui's tessellator (so lines look as before), drawn onto
//!    black at full resolution.
//! 2. **Bright pass:** what is brighter than [`BLOOM_THRESHOLD`], at half
//!    resolution.
//! 3. **Tight layer:** a Gaussian blur at half resolution.
//! 4. **Wide layer:** the tight layer, downsampled to quarter resolution and
//!    blurred again with a wider step.
//! 5. **Composite:** scene plus both layers at [`BLOOM_STRENGTH`], drawn into
//!    egui's render pass. Labels are painted by egui after it, so text is crisp.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::epaint::{Mesh, TessellationOptions, Tessellator};
use eframe::egui::{self, Rect, Shape};
use eframe::egui_wgpu::wgpu::util::DeviceExt;
use eframe::egui_wgpu::{self, wgpu};

/// Bloom keeps what is brighter than this (27% luma).
pub const BLOOM_THRESHOLD: f32 = 0.27;
/// Strength of each of the two blur layers.
pub const BLOOM_STRENGTH: f32 = 1.0 / 3.0;
/// Blur steps, in texels of each layer. The shader's kernel is 3 steps wide
/// (sigma), so the tight layer spreads about 3 px and the wide one about 12 px
/// (at one pixel per point).
const TIGHT_STEP: f32 = 0.5;
const WIDE_STEP: f32 = 1.0;

/// Offscreen color format: float, so bloom sums do not band or clip early.
const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Bytes per vertex: position (2 × f32) and color (4 × u8).
const VERTEX_SIZE: usize = 12;

/// A pane's stage geometry, ready for the GPU: triangles whose positions are
/// already in the pane's clip space (-1..1, y up).
#[derive(Debug, Clone, Default)]
pub struct StageMesh {
    vertices: Vec<u8>,
    indices: Vec<u32>,
}

impl StageMesh {
    /// Tessellates screen-space `shapes` drawn in `rect` (in points).
    pub fn tessellate(shapes: Vec<Shape>, rect: Rect, pixels_per_point: f32) -> Self {
        // The stage has no text, so the font texture size does not matter.
        let mut tess = Tessellator::new(
            pixels_per_point,
            TessellationOptions::default(),
            [1, 1],
            Vec::new(),
        );
        tess.set_clip_rect(rect.expand(2.0));
        let mut mesh = Mesh::default();
        for shape in shapes {
            tess.tessellate_shape(shape, &mut mesh);
        }
        let mut vertices = Vec::with_capacity(mesh.vertices.len() * VERTEX_SIZE);
        for v in &mesh.vertices {
            let x = (v.pos.x - rect.left()) / rect.width() * 2.0 - 1.0;
            let y = 1.0 - (v.pos.y - rect.top()) / rect.height() * 2.0;
            vertices.extend_from_slice(&x.to_ne_bytes());
            vertices.extend_from_slice(&y.to_ne_bytes());
            vertices.extend_from_slice(&v.color.to_array());
        }
        StageMesh {
            vertices,
            indices: mesh.indices,
        }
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
    pub bloom: bool,
}

impl StageCallback {
    pub fn new(
        key: u64,
        mesh: Arc<StageMesh>,
        rect: Rect,
        pixels_per_point: f32,
        bloom: bool,
    ) -> Self {
        let px = |v: f32| ((v * pixels_per_point).round() as u32).max(1);
        StageCallback {
            key,
            mesh,
            size_px: [px(rect.width()), px(rect.height())],
            bloom,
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
    scene: wgpu::RenderPipeline,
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
    half: [wgpu::TextureView; 2],
    quarter: [wgpu::TextureView; 2],
    /// Bright, tight h, tight v, down, wide h, wide v: (group, output).
    passes: Vec<(wgpu::BindGroup, Post)>,
    composite: wgpu::BindGroup,
    composite_params: wgpu::Buffer,
    vertices: Option<wgpu::Buffer>,
    indices: Option<wgpu::Buffer>,
    index_count: u32,
    /// The mesh now in the buffers.
    uploaded: Option<Arc<StageMesh>>,
    /// The bloom setting the textures were last rendered with.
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
            attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4],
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
                        blend: Option<wgpu::BlendState>| {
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
                depth_stencil: None,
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
        let scene = pipeline(
            "block_scene",
            &scene_layout,
            "vs_scene",
            &[Some(vertex_layout)],
            "fs_scene",
            HDR,
            Some(premultiplied),
        );
        let post = |label, fs| pipeline(label, &post_layout, "vs_full", &[], fs, HDR, None);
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
        );

        StageRenderer {
            layout,
            sampler,
            scene,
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

        let strength = if call.bloom { BLOOM_STRENGTH } else { 0.0 };
        queue.write_buffer(&t.composite_params, 0, &params([0.0, 0.0, strength, 0.0]));
        // The app reuses its mesh while nothing moves, so most frames (hover,
        // panel clicks) upload nothing.
        let same_mesh = t
            .uploaded
            .as_ref()
            .is_some_and(|m| Arc::ptr_eq(m, &call.mesh));
        // Same mesh, same bloom: the offscreen textures already hold this
        // frame, so only the composite runs.
        if same_mesh && t.rendered_bloom == Some(call.bloom) {
            return;
        }
        t.rendered_bloom = Some(call.bloom);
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
                .indices
                .iter()
                .flat_map(|i| i.to_ne_bytes())
                .collect();
            upload(
                device,
                queue,
                &mut t.indices,
                &indices,
                wgpu::BufferUsages::INDEX,
            );
            t.index_count = call.mesh.indices.len() as u32;
        }

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("block_stage"),
        });
        {
            let mut pass = begin(&mut encoder, &t.scene, "block_scene");
            if t.index_count > 0
                && let (Some(v), Some(i)) = (&t.vertices, &t.indices)
            {
                pass.set_pipeline(&self.scene);
                pass.set_vertex_buffer(0, v.slice(..));
                pass.set_index_buffer(i.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..t.index_count, 0, 0..1);
            }
        }
        // With bloom off the composite ignores the layers, so skip them.
        let passes = if call.bloom { &t.passes[..] } else { &[] };
        for (group, post) in passes {
            let (pipeline, out) = match post {
                Post::Bright => (&self.bright, &t.half[0]),
                Post::TightH => (&self.blur, &t.half[1]),
                Post::TightV => (&self.blur, &t.half[0]),
                Post::Down => (&self.copy, &t.quarter[0]),
                Post::WideH => (&self.blur, &t.quarter[1]),
                Post::WideV => (&self.blur, &t.quarter[0]),
            };
            let mut pass = begin(&mut encoder, out, "block_post");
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

    fn make_targets(&self, device: &wgpu::Device, size: [u32; 2]) -> Targets {
        let tex = |w: u32, h: u32, label| {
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
                    format: HDR,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let [w, h] = size;
        let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
        let (qw, qh) = (hw.div_ceil(2), hh.div_ceil(2));
        let scene = tex(w, h, "block_scene");
        let half = [tex(hw, hh, "block_half"), tex(hw, hh, "block_half")];
        let quarter = [tex(qw, qh, "block_quarter"), tex(qw, qh, "block_quarter")];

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
        Targets {
            size,
            scene,
            half,
            quarter,
            passes,
            composite,
            composite_params,
            vertices: None,
            indices: None,
            index_count: 0,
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

/// A render pass that clears `view` to black.
fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &'a wgpu::TextureView,
    label: &str,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
            depth_slice: None,
        })],
        depth_stencil_attachment: None,
        occlusion_query_set: None,
        timestamp_writes: None,
        multiview_mask: None,
    })
}

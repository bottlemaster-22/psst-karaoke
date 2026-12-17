//! The renderer. Per frame the CPU writes one small uniform block, the line states and a few
//! dozen shapes, then records two passes: the backdrop at a fraction of the window size, and the
//! window itself. Glyphs and textures are uploaded only when they change.

use std::borrow::Cow;

use bytemuck::{Pod, Zeroable};

use crate::{cover::Cover, text::Atlas};

/// Line slots in the uniform array; the first [`UI_SLOTS`] hold labels.
pub const MAX_LINES: usize = 512;
pub const UI_SLOTS: usize = 8;

/// Fraction of the window size the backdrop is drawn at.
const BACKDROP_DIVISOR: u32 = 5;

pub const FLAG_COLOR: u32 = 1;
pub const FLAG_STATIC: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Globals {
    pub screen: [f32; 4],
    pub time: [f32; 4],
    pub fill: [f32; 4],
    pub glow: [f32; 4],
    pub bg: [f32; 4],
    pub fade: [f32; 4],
    pub text: [f32; 4],
    pub misc: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct LineState {
    /// x, y, scale, opacity
    pub a: [f32; 4],
    /// blur px, active 0..1, height, exempt from the edge fade
    pub b: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct GlyphInstance {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    pub word: [f32; 4],
    pub extra: [f32; 4],
    pub meta: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct ShapeInstance {
    pub rect: [f32; 4],
    pub color: [f32; 4],
    pub params: [f32; 4],
    /// kind, corner radius, padding, unused
    pub kind: [f32; 4],
}

pub mod shape {
    pub const RECT: f32 = 0.0;
    pub const COVER: f32 = 1.0;
    pub const SHADOW: f32 = 2.0;
    pub const DOT: f32 = 3.0;
    pub const PLAY: f32 = 4.0;
    pub const PAUSE: f32 = 5.0;
    pub const NEXT: f32 = 6.0;
    pub const PREVIOUS: f32 = 7.0;
    pub const PROGRESS: f32 = 8.0;
    pub const CIRCLE: f32 = 9.0;
}

/// What one frame draws.
pub struct Frame<'a> {
    pub globals: Globals,
    pub lines: &'a [LineState],
    pub shapes: &'a [ShapeInstance],
    /// Shapes from this index on are drawn above the lyrics (toasts, the help panel).
    pub overlay_from: usize,
    /// The backdrop moved since the last frame.
    pub redraw_backdrop: bool,
}

struct ArtTextures {
    cover: wgpu::TextureView,
    backdrop: wgpu::TextureView,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    srgb_output: bool,

    globals: wgpu::Buffer,
    lines: wgpu::Buffer,
    lyric_glyphs: GlyphBuffer,
    label_glyphs: GlyphBuffer,
    shapes: wgpu::Buffer,
    shape_capacity: usize,

    clamp_sampler: wgpu::Sampler,
    mirror_sampler: wgpu::Sampler,

    atlas: wgpu::TextureView,
    atlas_texture: wgpu::Texture,
    atlas_generation: u32,
    atlas_size: u32,

    art_now: ArtTextures,
    art_before: ArtTextures,

    backdrop: wgpu::TextureView,
    backdrop_size: (u32, u32),
    backdrop_valid: bool,

    backdrop_pipeline: wgpu::RenderPipeline,
    composite_pipeline: wgpu::RenderPipeline,
    shape_pipeline: wgpu::RenderPipeline,
    glyph_pipeline: wgpu::RenderPipeline,

    backdrop_layout: wgpu::BindGroupLayout,
    composite_layout: wgpu::BindGroupLayout,
    shape_layout: wgpu::BindGroupLayout,
    glyph_layout: wgpu::BindGroupLayout,

    groups: Option<Groups>,
}

/// Glyph instances that change only when the text does.
struct GlyphBuffer {
    label: &'static str,
    buffer: wgpu::Buffer,
    capacity: usize,
    count: u32,
}

impl GlyphBuffer {
    fn new(device: &wgpu::Device, label: &'static str, capacity: usize) -> Self {
        Self {
            label,
            buffer: instance_buffer(
                device,
                label,
                capacity,
                std::mem::size_of::<GlyphInstance>(),
            ),
            capacity,
            count: 0,
        }
    }

    fn set(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, glyphs: &[GlyphInstance]) {
        if glyphs.len() > self.capacity {
            self.capacity = glyphs.len().next_power_of_two();
            self.buffer = instance_buffer(
                device,
                self.label,
                self.capacity,
                std::mem::size_of::<GlyphInstance>(),
            );
        }
        if !glyphs.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(glyphs));
        }
        self.count = glyphs.len() as u32;
    }
}

struct Groups {
    backdrop: wgpu::BindGroup,
    composite: wgpu::BindGroup,
    shape: wgpu::BindGroup,
    glyph: wgpu::BindGroup,
}

impl Renderer {
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let srgb_output = format.remove_srgb_suffix() != format;
        let uniform = |label: &str, size: u64| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let globals = uniform("lyrics globals", std::mem::size_of::<Globals>() as u64);
        let lines = uniform(
            "lyrics lines",
            (std::mem::size_of::<LineState>() * MAX_LINES) as u64,
        );
        let lyric_glyphs = GlyphBuffer::new(&device, "lyrics glyphs", 4096);
        let label_glyphs = GlyphBuffer::new(&device, "lyrics label glyphs", 512);
        let shape_capacity = 64;
        let shapes = instance_buffer(
            &device,
            "lyrics shapes",
            shape_capacity,
            std::mem::size_of::<ShapeInstance>(),
        );

        let clamp_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("lyrics clamp sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let mirror_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("lyrics mirror sampler"),
            address_mode_u: wgpu::AddressMode::MirrorRepeat,
            address_mode_v: wgpu::AddressMode::MirrorRepeat,
            address_mode_w: wgpu::AddressMode::MirrorRepeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let atlas_size = 1024;
        let (atlas_texture, atlas) = create_texture(
            &device,
            "lyrics atlas",
            atlas_size,
            atlas_size,
            1,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );

        let blank = crate::cover::placeholder();
        let art_now = upload_art(&device, &queue, &blank);
        let art_before = upload_art(&device, &queue, &blank);

        let (backdrop_size, backdrop) = backdrop_target(&device, width, height);

        let entry_uniform =
            |binding: u32, visibility: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
                binding,
                visibility,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            };
        let entry_sampler = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let entry_texture = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let layout = |label: &str, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let backdrop_layout = layout(
            "lyrics backdrop layout",
            &[
                entry_uniform(0, both),
                entry_sampler(1),
                entry_texture(2),
                entry_texture(3),
            ],
        );
        let composite_layout = layout(
            "lyrics composite layout",
            &[entry_uniform(0, both), entry_sampler(1), entry_texture(2)],
        );
        let shape_layout = layout(
            "lyrics shape layout",
            &[
                entry_uniform(0, both),
                entry_sampler(1),
                entry_texture(2),
                entry_texture(3),
            ],
        );
        let glyph_layout = layout(
            "lyrics glyph layout",
            &[
                entry_uniform(0, both),
                entry_sampler(1),
                entry_texture(2),
                entry_uniform(3, wgpu::ShaderStages::VERTEX),
            ],
        );

        let common = include_str!("shaders/common.wgsl");
        let module = |label: &str, source: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(Cow::Owned(format!("{common}\n{source}"))),
            })
        };
        let backdrop_module = module("lyrics backdrop", include_str!("shaders/backdrop.wgsl"));
        let composite_module = module("lyrics composite", include_str!("shaders/composite.wgsl"));
        let shape_module = module("lyrics shapes", include_str!("shaders/shape.wgsl"));
        let glyph_module = module("lyrics glyphs", include_str!("shaders/glyph.wgsl"));

        let pipeline = |label: &str,
                        layout: &wgpu::BindGroupLayout,
                        module: &wgpu::ShaderModule,
                        vertex: &str,
                        fragment: &str,
                        buffers: &[Option<wgpu::VertexBufferLayout>],
                        target: wgpu::TextureFormat,
                        blend: Option<wgpu::BlendState>| {
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        let full_screen = |label, layout, module, fragment, target| {
            pipeline(
                label,
                layout,
                module,
                "vs_full",
                fragment,
                &[],
                target,
                None,
            )
        };
        let backdrop_pipeline = full_screen(
            "lyrics backdrop",
            &backdrop_layout,
            &backdrop_module,
            "fs_backdrop",
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let composite_pipeline = full_screen(
            "lyrics composite",
            &composite_layout,
            &composite_module,
            "fs_composite",
            format,
        );

        let shape_attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4
        ];
        let shape_pipeline = pipeline(
            "lyrics shapes",
            &shape_layout,
            &shape_module,
            "vs_shape",
            "fs_shape",
            &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<ShapeInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &shape_attributes,
            })],
            format,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        let glyph_attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Uint32x4
        ];
        let glyph_pipeline = pipeline(
            "lyrics glyphs",
            &glyph_layout,
            &glyph_module,
            "vs_glyph",
            "fs_glyph",
            &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<GlyphInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &glyph_attributes,
            })],
            format,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );

        Self {
            device,
            queue,
            srgb_output,
            globals,
            lines,
            lyric_glyphs,
            label_glyphs,
            shapes,
            shape_capacity,
            clamp_sampler,
            mirror_sampler,
            atlas,
            atlas_texture,
            atlas_generation: 0,
            atlas_size,
            art_now,
            art_before,
            backdrop,
            backdrop_size,
            backdrop_valid: false,
            backdrop_pipeline,
            composite_pipeline,
            shape_pipeline,
            glyph_pipeline,
            backdrop_layout,
            composite_layout,
            shape_layout,
            glyph_layout,
            groups: None,
        }
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let (size, view) = backdrop_target(&self.device, width, height);
        if size != self.backdrop_size {
            self.backdrop_size = size;
            self.backdrop = view;
            self.backdrop_valid = false;
            self.groups = None;
        }
    }

    /// New cover art; the previous one stays bound for the crossfade.
    pub fn set_art(&mut self, cover: &Cover) {
        let next = upload_art(&self.device, &self.queue, cover);
        self.art_before = std::mem::replace(&mut self.art_now, next);
        self.backdrop_valid = false;
        self.groups = None;
    }

    /// Copies new glyph tiles; recreates the texture when the atlas was reset or grew.
    pub fn sync_atlas(&mut self, atlas: &mut Atlas) {
        if atlas.generation != self.atlas_generation || atlas.size() != self.atlas_size {
            let size = atlas.size();
            let (texture, view) = create_texture(
                &self.device,
                "lyrics atlas",
                size,
                size,
                1,
                wgpu::TextureFormat::Rgba8Unorm,
                wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            );
            self.atlas_texture = texture;
            self.atlas = view;
            self.atlas_size = size;
            self.atlas_generation = atlas.generation;
            self.groups = None;
        }
        for upload in atlas.uploads.drain(..) {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.atlas_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: upload.x,
                        y: upload.y,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &upload.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(upload.width * 4),
                    rows_per_image: Some(upload.height),
                },
                wgpu::Extent3d {
                    width: upload.width,
                    height: upload.height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    pub fn set_lyric_glyphs(&mut self, glyphs: &[GlyphInstance]) {
        self.lyric_glyphs.set(&self.device, &self.queue, glyphs);
    }

    pub fn set_label_glyphs(&mut self, glyphs: &[GlyphInstance]) {
        self.label_glyphs.set(&self.device, &self.queue, glyphs);
    }

    pub fn render(
        &mut self,
        target: &wgpu::TextureView,
        frame: &Frame,
        timer: Option<&crate::GpuTimer>,
    ) {
        let mut globals = frame.globals;
        globals.text[2] = if self.srgb_output { 1.0 } else { 0.0 };
        self.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        let lines = &frame.lines[..frame.lines.len().min(MAX_LINES)];
        if !lines.is_empty() {
            self.queue
                .write_buffer(&self.lines, 0, bytemuck::cast_slice(lines));
        }
        if frame.shapes.len() > self.shape_capacity {
            self.shape_capacity = frame.shapes.len().next_power_of_two();
            self.shapes = instance_buffer(
                &self.device,
                "lyrics shapes",
                self.shape_capacity,
                std::mem::size_of::<ShapeInstance>(),
            );
        }
        if !frame.shapes.is_empty() {
            self.queue
                .write_buffer(&self.shapes, 0, bytemuck::cast_slice(frame.shapes));
        }
        if self.groups.is_none() {
            self.groups = Some(self.create_groups());
        }
        let groups = self.groups.as_ref().unwrap();

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("lyrics frame"),
            });
        if frame.redraw_backdrop || !self.backdrop_valid {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("lyrics backdrop"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.backdrop,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: timer.and_then(|t| t.pass()),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.backdrop_pipeline);
            pass.set_bind_group(0, &groups.backdrop, &[]);
            pass.draw(0..3, 0..1);
            self.backdrop_valid = true;
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("lyrics window"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: timer.and_then(|t| t.pass()),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.composite_pipeline);
            pass.set_bind_group(0, &groups.composite, &[]);
            pass.draw(0..3, 0..1);
            // Back to front: shapes, lyrics, overlay shapes, labels.
            let shapes = frame.shapes.len() as u32;
            let overlay = (frame.overlay_from as u32).min(shapes);
            let draw_shapes = |pass: &mut wgpu::RenderPass, range: std::ops::Range<u32>| {
                if !range.is_empty() {
                    pass.set_pipeline(&self.shape_pipeline);
                    pass.set_bind_group(0, &groups.shape, &[]);
                    pass.set_vertex_buffer(0, self.shapes.slice(..));
                    pass.draw(0..4, range);
                }
            };
            let draw_glyphs = |pass: &mut wgpu::RenderPass, glyphs: &GlyphBuffer| {
                if glyphs.count > 0 {
                    pass.set_pipeline(&self.glyph_pipeline);
                    pass.set_bind_group(0, &groups.glyph, &[]);
                    pass.set_vertex_buffer(0, glyphs.buffer.slice(..));
                    pass.draw(0..4, 0..glyphs.count);
                }
            };
            draw_shapes(&mut pass, 0..overlay);
            draw_glyphs(&mut pass, &self.lyric_glyphs);
            draw_shapes(&mut pass, overlay..shapes);
            draw_glyphs(&mut pass, &self.label_glyphs);
        }
        self.queue.submit(Some(encoder.finish()));
    }

    fn create_groups(&self) -> Groups {
        let group =
            |label: &str, layout: &wgpu::BindGroupLayout, entries: &[wgpu::BindGroupEntry]| {
                self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(label),
                    layout,
                    entries,
                })
            };
        let globals = wgpu::BindGroupEntry {
            binding: 0,
            resource: self.globals.as_entire_binding(),
        };
        Groups {
            backdrop: group(
                "lyrics backdrop group",
                &self.backdrop_layout,
                &[
                    globals.clone(),
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.mirror_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&self.art_now.backdrop),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&self.art_before.backdrop),
                    },
                ],
            ),
            composite: group(
                "lyrics composite group",
                &self.composite_layout,
                &[
                    globals.clone(),
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.clamp_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&self.backdrop),
                    },
                ],
            ),
            shape: group(
                "lyrics shape group",
                &self.shape_layout,
                &[
                    globals.clone(),
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.clamp_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&self.art_now.cover),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&self.art_before.cover),
                    },
                ],
            ),
            glyph: group(
                "lyrics glyph group",
                &self.glyph_layout,
                &[
                    globals,
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.clamp_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&self.atlas),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: self.lines.as_entire_binding(),
                    },
                ],
            ),
        }
    }
}

fn instance_buffer(
    device: &wgpu::Device,
    label: &str,
    capacity: usize,
    stride: usize,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (capacity.max(1) * stride) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_texture(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    mips: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn backdrop_target(
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> ((u32, u32), wgpu::TextureView) {
    let size = (
        (width / BACKDROP_DIVISOR).max(16),
        (height / BACKDROP_DIVISOR).max(16),
    );
    let (_, view) = create_texture(
        device,
        "lyrics backdrop",
        size.0,
        size.1,
        1,
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
    );
    (size, view)
}

fn upload_art(device: &wgpu::Device, queue: &wgpu::Queue, cover: &Cover) -> ArtTextures {
    let base = &cover.mips[0];
    let (texture, cover_view) = create_texture(
        device,
        "lyrics cover",
        base.width(),
        base.height(),
        cover.mips.len() as u32,
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
    );
    for (level, mip) in cover.mips.iter().enumerate() {
        write_rgba(
            queue,
            &texture,
            level as u32,
            mip.width(),
            mip.height(),
            mip.as_raw(),
        );
    }
    let backdrop = &cover.backdrop;
    let (backdrop_texture, backdrop_view) = create_texture(
        device,
        "lyrics cover backdrop",
        backdrop.width(),
        backdrop.height(),
        1,
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
    );
    write_rgba(
        queue,
        &backdrop_texture,
        0,
        backdrop.width(),
        backdrop.height(),
        backdrop.as_raw(),
    );
    ArtTextures {
        cover: cover_view,
        backdrop: backdrop_view,
    }
}

fn write_rgba(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    level: u32,
    width: u32,
    height: u32,
    data: &[u8],
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: level,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

#[cfg(test)]
mod tests {
    use wgpu::naga;

    #[test]
    fn shaders_compile() {
        let common = include_str!("shaders/common.wgsl");
        let shaders = [
            ("backdrop", include_str!("shaders/backdrop.wgsl")),
            ("composite", include_str!("shaders/composite.wgsl")),
            ("shape", include_str!("shaders/shape.wgsl")),
            ("glyph", include_str!("shaders/glyph.wgsl")),
        ];
        for (name, source) in shaders {
            let full = format!("{common}\n{source}");
            let module = naga::front::wgsl::parse_str(&full)
                .unwrap_or_else(|err| panic!("{name}: {}", err.emit_to_string(&full)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .unwrap_or_else(|err| panic!("{name}: {}", err.emit_to_string(&full)));
        }
    }

    #[test]
    fn instance_layouts_match_the_shaders() {
        assert_eq!(std::mem::size_of::<super::GlyphInstance>(), 80);
        assert_eq!(std::mem::size_of::<super::ShapeInstance>(), 64);
        assert_eq!(std::mem::size_of::<super::LineState>(), 32);
        assert_eq!(std::mem::size_of::<super::Globals>(), 128);
        // The line array must fit the smallest uniform binding wgpu guarantees.
        assert!(std::mem::size_of::<super::LineState>() * super::MAX_LINES <= 16384);
    }
}

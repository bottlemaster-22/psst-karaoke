//! Draws a Dynamic Lyrics frame: one pipeline, one instance buffer, every quad in order.

use bytemuck::{Pod, Zeroable};

use crate::{cover::Cover, text::Atlas};

/// What a quad draws. Matches the constants in `kinetic.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Rect = 0,
    Glyph = 1,
    Cover = 2,
    Star = 3,
    Ring = 4,
    Grain = 5,
    Vignette = 6,
    Gradient = 7,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Instance {
    pub center: [f32; 2],
    pub size: [f32; 2],
    /// Rotation in radians, horizontal skew, paint, pixels per atlas texel.
    pub xform: [f32; 4],
    /// Straight sRGB colour and alpha.
    pub color: [f32; 4],
    pub color2: [f32; 4],
    pub uv: [f32; 4],
    pub params: [f32; 4],
}

impl Instance {
    pub fn new(paint: Paint, center: [f32; 2], size: [f32; 2]) -> Self {
        Self {
            center,
            size,
            xform: [0.0, 0.0, paint as u32 as f32, 1.0],
            uv: [0.0, 0.0, 1.0, 1.0],
            ..Default::default()
        }
    }

    pub fn paint(&self) -> f32 {
        self.xform[2]
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Globals {
    screen: [f32; 4],
    misc: [f32; 4],
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    srgb_output: bool,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    globals: wgpu::Buffer,
    instances: wgpu::Buffer,
    capacity: usize,
    sampler: wgpu::Sampler,
    atlas_texture: wgpu::Texture,
    atlas: wgpu::TextureView,
    atlas_size: u32,
    atlas_generation: u32,
    cover: wgpu::TextureView,
    group: Option<wgpu::BindGroup>,
}

impl Renderer {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let srgb_output = format.remove_srgb_suffix() != format;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("dynamic lyrics"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/kinetic.wgsl").into()),
        });
        let texture_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("dynamic lyrics layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                texture_entry(1),
                texture_entry(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("dynamic lyrics"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4,
            4 => Float32x4, 5 => Float32x4, 6 => Float32x4
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("dynamic lyrics"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("dynamic lyrics globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let capacity = 1024;
        let instances = instance_buffer(&device, capacity);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("dynamic lyrics sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let (atlas_texture, atlas) = texture(&device, "dynamic lyrics atlas", 1024, 1024, 1);
        let cover = upload_cover(&device, &queue, &crate::cover::placeholder());
        Self {
            device,
            queue,
            srgb_output,
            pipeline,
            layout,
            globals,
            instances,
            capacity,
            sampler,
            atlas_texture,
            atlas,
            atlas_size: 1024,
            atlas_generation: u32::MAX,
            cover,
            group: None,
        }
    }

    pub fn max_texture_side(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    pub fn set_cover(&mut self, cover: &Cover) {
        self.cover = upload_cover(&self.device, &self.queue, cover);
        self.group = None;
    }

    /// Copies new glyph tiles; recreates the texture when the atlas was reset or grew.
    pub fn sync_atlas(&mut self, atlas: &mut Atlas) {
        if atlas.generation != self.atlas_generation || atlas.size() != self.atlas_size {
            let size = atlas.size();
            let (texture, view) = texture(&self.device, "dynamic lyrics atlas", size, size, 1);
            self.atlas_texture = texture;
            self.atlas = view;
            self.atlas_size = size;
            self.atlas_generation = atlas.generation;
            self.group = None;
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

    /// Clears `target` to `clear` (straight sRGB) and draws `instances` back to front.
    pub fn render(
        &mut self,
        target: &wgpu::TextureView,
        size: [f32; 2],
        time: f32,
        clear: [f32; 3],
        instances: &[Instance],
        timer: Option<&crate::GpuTimer>,
    ) {
        let globals = Globals {
            screen: [
                size[0],
                size[1],
                1.0 / size[0].max(1.0),
                1.0 / size[1].max(1.0),
            ],
            misc: [
                time,
                if self.srgb_output { 1.0 } else { 0.0 },
                self.atlas_size as f32,
                0.0,
            ],
        };
        self.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        if instances.len() > self.capacity {
            self.capacity = instances.len().next_power_of_two();
            self.instances = instance_buffer(&self.device, self.capacity);
        }
        if !instances.is_empty() {
            self.queue
                .write_buffer(&self.instances, 0, bytemuck::cast_slice(instances));
        }
        if self.group.is_none() {
            self.group = Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("dynamic lyrics"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.globals.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.atlas),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&self.cover),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            }));
        }
        let clear = if self.srgb_output {
            clear.map(|c| c.powf(2.2))
        } else {
            clear
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("dynamic lyrics frame"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("dynamic lyrics"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear[0] as f64,
                            g: clear[1] as f64,
                            b: clear[2] as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: timer.and_then(|t| t.pass()),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if !instances.is_empty() {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, self.group.as_ref(), &[]);
                pass.set_vertex_buffer(0, self.instances.slice(..));
                pass.draw(0..6, 0..instances.len() as u32);
            }
        }
        self.queue.submit(Some(encoder.finish()));
    }
}

fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("dynamic lyrics instances"),
        size: (capacity.max(1) * std::mem::size_of::<Instance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    mips: u32,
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
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn upload_cover(device: &wgpu::Device, queue: &wgpu::Queue, cover: &Cover) -> wgpu::TextureView {
    let base = &cover.mips[0];
    let (texture, view) = texture(
        device,
        "dynamic lyrics cover",
        base.width(),
        base.height(),
        cover.mips.len() as u32,
    );
    for (level, mip) in cover.mips.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            mip.as_raw(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(mip.width() * 4),
                rows_per_image: Some(mip.height()),
            },
            wgpu::Extent3d {
                width: mip.width(),
                height: mip.height(),
                depth_or_array_layers: 1,
            },
        );
    }
    view
}

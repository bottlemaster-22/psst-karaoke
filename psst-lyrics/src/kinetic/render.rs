//! Draws a Dynamic Lyrics frame: one instance buffer, every quad in order, in runs that each
//! blend their own way.

use bytemuck::{Pod, Zeroable};

use crate::{cover::Photo, text::Atlas};

/// What a quad draws. Matches the cases in `kinetic.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Rect = 0,
    Glyph = 1,
    Image = 2,
    Star = 3,
    Ring = 4,
    Grain = 5,
    Gradient = 6,
    Rays = 7,
    Blob = 8,
    Aura = 9,
    Stripes = 10,
    Grid = 11,
    Noise = 12,
    Tunnel = 13,
    // 14 was scanlines, now drawn with the grain.
    Iris = 15,
    Dots = 16,
    Stage = 17,
}

/// Grain and a vignette over the whole frame, worked into every quad as it is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grade {
    /// The colour the edges fall away into, straight sRGB, and how far they do.
    pub vignette: [f32; 3],
    pub strength: f32,
    /// How far out from the middle the vignette starts.
    pub start: f32,
    /// Grain strength, and its cell in pixels.
    pub grain: f32,
    pub cell: f32,
}

/// How a run of quads lands on what is already drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Blend {
    #[default]
    Normal = 0,
    /// Lightens: light on light adds up, black does nothing.
    Screen = 1,
    /// Darkens: white does nothing, like ink on paper.
    Multiply = 2,
    /// Turns what is under it to its negative.
    Invert = 3,
    /// Covers what is under it without reading it: for a quad with nothing to show through.
    Opaque = 4,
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
    pub fx: [f32; 4],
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
    vignette: [f32; 4],
    grain: [f32; 4],
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    srgb_output: bool,
    pipelines: [wgpu::RenderPipeline; 5],
    layout: wgpu::BindGroupLayout,
    globals: wgpu::Buffer,
    instances: wgpu::Buffer,
    capacity: usize,
    sampler: wgpu::Sampler,
    atlas_texture: wgpu::Texture,
    atlas: wgpu::TextureView,
    atlas_size: u32,
    atlas_generation: u32,
    pictures: wgpu::TextureView,
    group: Option<wgpu::BindGroup>,
}

impl Renderer {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let srgb_output = format.remove_srgb_suffix() != format;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("dynamic lyrics"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/kinetic.wgsl").into()),
        });
        let texture_entry = |binding: u32, view_dimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension,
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
                texture_entry(1, wgpu::TextureViewDimension::D2),
                texture_entry(2, wgpu::TextureViewDimension::D2Array),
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
            4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4
        ];
        // The shader writes premultiplied colour; alpha always piles up the usual way.
        let alpha = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let color = |src_factor, dst_factor| wgpu::BlendComponent {
            src_factor,
            dst_factor,
            operation: wgpu::BlendOperation::Add,
        };
        use wgpu::BlendFactor as F;
        let blends = [
            Some(color(F::One, F::OneMinusSrcAlpha)),
            Some(color(F::One, F::OneMinusSrc)),
            Some(color(F::Dst, F::OneMinusSrcAlpha)),
            Some(color(F::OneMinusDst, F::OneMinusSrc)),
            None,
        ];
        let pipelines = blends.map(|color| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                        blend: color.map(|color| wgpu::BlendState { color, alpha }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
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
        let (atlas_texture, atlas) = texture(&device, "dynamic lyrics atlas", 1024, 1, 1, false);
        let pictures = upload_photos(
            &device,
            &queue,
            &[crate::cover::photo(&crate::cover::placeholder().mips[0])],
        );
        Self {
            device,
            queue,
            srgb_output,
            pipelines,
            layout,
            globals,
            instances,
            capacity,
            sampler,
            atlas_texture,
            atlas,
            atlas_size: 1024,
            atlas_generation: u32::MAX,
            pictures,
            group: None,
        }
    }

    pub fn max_texture_side(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    /// The pictures a film draws from: the cover first, then the film's own, in order.
    pub fn set_photos(&mut self, photos: &[Photo]) {
        if photos.is_empty() {
            return;
        }
        let limit = self.device.limits().max_texture_array_layers as usize;
        self.pictures = upload_photos(
            &self.device,
            &self.queue,
            &photos[..photos.len().min(limit)],
        );
        self.group = None;
    }

    /// Copies new glyph tiles; recreates the texture when the atlas was reset or grew.
    pub fn sync_atlas(&mut self, atlas: &mut Atlas) {
        if atlas.generation != self.atlas_generation || atlas.size() != self.atlas_size {
            let size = atlas.size();
            let (texture, view) = texture(&self.device, "dynamic lyrics atlas", size, 1, 1, false);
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

    /// Clears `target` to `clear` (straight sRGB) and draws `instances` back to front. Each run
    /// `(blend, first)` blends the instances from `first` up to where the next run starts.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        target: &wgpu::TextureView,
        size: [f32; 2],
        time: f32,
        clear: [f32; 3],
        instances: &[Instance],
        runs: &[(Blend, u32)],
        grade: Grade,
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
            vignette: [grade.vignette[0], grade.vignette[1], grade.vignette[2], grade.strength],
            grain: [grade.grain, grade.cell, grade.start, 0.0],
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
                        resource: wgpu::BindingResource::TextureView(&self.pictures),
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
            let n = instances.len() as u32;
            if n > 0 {
                pass.set_bind_group(0, self.group.as_ref(), &[]);
                pass.set_vertex_buffer(0, self.instances.slice(..));
                let whole = [(Blend::Normal, 0)];
                let runs = if runs.is_empty() { &whole[..] } else { runs };
                let mut current = None;
                for (k, &(blend, first)) in runs.iter().enumerate() {
                    let end = runs.get(k + 1).map_or(n, |r| r.1).min(n);
                    if first >= end {
                        continue;
                    }
                    if current != Some(blend) {
                        pass.set_pipeline(&self.pipelines[blend as usize]);
                        current = Some(blend);
                    }
                    pass.draw(0..6, first..end);
                }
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
    side: u32,
    layers: u32,
    mips: u32,
    array: bool,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: layers,
        },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(if array {
            wgpu::TextureViewDimension::D2Array
        } else {
            wgpu::TextureViewDimension::D2
        }),
        ..Default::default()
    });
    (texture, view)
}

/// One layer per photo, each with its whole mip chain.
fn upload_photos(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    photos: &[Photo],
) -> wgpu::TextureView {
    let side = photos[0].mips[0].width();
    let mips = photos.iter().map(|p| p.mips.len()).min().unwrap_or(1) as u32;
    let (texture, view) = texture(
        device,
        "dynamic lyrics pictures",
        side,
        photos.len() as u32,
        mips,
        true,
    );
    for (layer, photo) in photos.iter().enumerate() {
        for (level, mip) in photo.mips.iter().take(mips as usize).enumerate() {
            if mip.width() != (side >> level).max(1) {
                continue;
            }
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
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
    }
    view
}

#[cfg(test)]
mod tests {
    use wgpu::naga;

    #[test]
    fn shader_compiles_and_matches_the_instance() {
        let source = include_str!("../shaders/kinetic.wgsl");
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|err| panic!("{}", err.emit_to_string(source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|err| panic!("{}", err.emit_to_string(source)));
        // Two vec2 and six vec4 per quad, as the vertex layout and the shader's `Inst` say.
        assert_eq!(std::mem::size_of::<super::Instance>(), (2 * 2 + 6 * 4) * 4);
        assert_eq!(super::Paint::Dots as u32, 16);
    }
}

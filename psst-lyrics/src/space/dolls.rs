//! Figures that bend: models with a skeleton, a picture and faces of their own. They have
//! pipelines and buffers of their own, made off to the side when a film first has one in it: a
//! film without them costs nothing more.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use image::RgbaImage;

use super::engine::{DEPTH, HDR};
use crate::shaders;

/// The most figures of one frame.
pub const MOST: usize = 4;
/// The most bones of one of them.
pub const BONES: usize = 192;

/// What `doll.wgsl` knows of a figure.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Doll {
    /// The rows of each bone's matrix.
    pub bones: [[[f32; 4]; 3]; BONES],
    /// Which shapes its face takes and how much of each: two a row.
    pub shapes: [[f32; 4]; 4],
    /// How far gone it is, how much of the light's colour it takes on, how bright its edge is,
    /// how wide the line round it is.
    pub look: [f32; 4],
    /// The colour it comes and goes in, and how much it glows with the beat.
    pub aura: [f32; 4],
    /// How dark its shade is, how much its hair shines; the last two are the engine's.
    pub paint: [f32; 4],
}

/// A figure as it is at a moment.
#[derive(Clone, Copy, Debug)]
pub struct Figure {
    /// Which of the models it is.
    pub model: usize,
    pub doll: Doll,
    pub size: f32,
    /// A ball that none of it leaves.
    pub middle: Vec3,
    pub radius: f32,
}

/// One cut of a model: so many corners of triangles, and how far it strays from the whole.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    pub first: u32,
    pub count: u32,
    pub strays: f32,
}

/// The bytes of a corner, as `assets/singers/make.py` writes them.
pub const CORNER: u64 = 36;

/// A model on its way to the graphics card.
pub struct Model {
    pub corners: &'static [u8],
    /// Whole numbers of two bytes, one cut after another.
    pub triangles: &'static [u8],
    pub cuts: Vec<Cut>,
    /// How far each corner that moves goes for each shape: a row a shape, four halves each.
    pub moves: &'static [u8],
    pub shapes: u32,
    pub movers: u32,
    pub picture: RgbaImage,
}

/// How many of the corners that move are in one row of their picture.
const FOLD: u32 = 1024;

/// A model the graphics card has.
pub(super) struct Loaded {
    pub corners: wgpu::Buffer,
    pub triangles: wgpu::Buffer,
    pub cuts: Vec<Cut>,
    pub group: wgpu::BindGroup,
    rows: u32,
}

/// Room for one figure, on the boundary the graphics card asks for.
pub(super) const SLOT: u64 = (std::mem::size_of::<Doll>() as u64).next_multiple_of(256);

const SOURCE: &str = concat!(include_str!("../shaders/space.wgsl"), include_str!("../shaders/doll.wgsl"));

/// What of drawing them is the same for all.
#[derive(Clone)]
pub(super) struct Pens {
    pub buffer: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    /// The figure and the line round it, with four samples a pixel and with one.
    pub fine: [wgpu::RenderPipeline; 2],
    pub coarse: [wgpu::RenderPipeline; 2],
    pub dark: wgpu::RenderPipeline,
}

impl Pens {
    pub fn new(device: &wgpu::Device, globals: &wgpu::BindGroupLayout, world: &wgpu::BindGroupLayout) -> Self {
        let module = shaders::module(device, "lyrics figures", SOURCE);
        let image = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("figures"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: std::num::NonZeroU64::new(std::mem::size_of::<Doll>() as u64),
                    },
                    count: None,
                },
                image(1, wgpu::ShaderStages::FRAGMENT),
                image(2, wgpu::ShaderStages::VERTEX),
            ],
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("figures"),
            size: SLOT * MOST as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lay = |world: Option<&wgpu::BindGroupLayout>| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("figures"),
                bind_group_layouts: &[Some(globals), world, None, Some(&layout)],
                immediate_size: 0,
            })
        };
        let (seen, unseen) = (lay(Some(world)), lay(None));
        let corner = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Unorm16x2, 3 => Uint8x4, 4 => Unorm8x4, 5 => Snorm8x4, 6 => Uint16x2];
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: CORNER,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &corner,
        })];
        let make = |vs: &str, fs: Option<&str>, samples: u32, cull: Option<wgpu::Face>| {
            let targets = [Some(wgpu::ColorTargetState { format: HDR, blend: None, write_mask: wgpu::ColorWrites::ALL })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vs),
                layout: Some(if fs.is_some() { &seen } else { &unseen }),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: wgpu::PrimitiveState { cull_mode: cull, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(if fs.is_some() { wgpu::CompareFunction::Greater } else { wgpu::CompareFunction::Less }),
                    stencil: Default::default(),
                    bias: if fs.is_some() { Default::default() } else { wgpu::DepthBiasState { constant: 2, slope_scale: 2.2, clamp: 0.0 } },
                }),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: fs.map(|fs| wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        type Job<'a> = Box<dyn FnOnce() -> wgpu::RenderPipeline + Send + 'a>;
        // Skirts and hair are single sheets, to be seen from both sides.
        let jobs: Vec<Job> = vec![
            Box::new(|| make("vs_doll", Some("fs_doll"), 4, None)),
            Box::new(|| make("vs_line", Some("fs_line"), 4, Some(wgpu::Face::Front))),
            Box::new(|| make("vs_doll", Some("fs_doll"), 1, None)),
            Box::new(|| make("vs_line", Some("fs_line"), 1, Some(wgpu::Face::Front))),
            Box::new(|| make("vs_doll_dark", None, 1, None)),
        ];
        let mut made = shaders::together(jobs).into_iter();
        let mut take = || made.next().expect("one pipeline a job");
        let fine = [take(), take()];
        let coarse = [take(), take()];
        let dark = take();
        Self { buffer, layout, fine, coarse, dark }
    }

    /// Sends a model to the graphics card.
    pub fn load(&self, device: &wgpu::Device, queue: &wgpu::Queue, model: Model) -> Loaded {
        let buffer = |label, bytes: &[u8], usage| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (bytes.len() as u64).next_multiple_of(4),
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let whole = bytes.len() / 4 * 4;
            queue.write_buffer(&buffer, 0, &bytes[..whole]);
            if whole < bytes.len() {
                let mut rest = [0; 4];
                rest[..bytes.len() - whole].copy_from_slice(&bytes[whole..]);
                queue.write_buffer(&buffer, whole as u64, &rest);
            }
            buffer
        };
        let corners = buffer("figure, corners", model.corners, wgpu::BufferUsages::VERTEX);
        let triangles = buffer("figure, triangles", model.triangles, wgpu::BufferUsages::INDEX);

        let rows = model.movers.div_ceil(FOLD).max(1);
        let (high, long) = (rows * model.shapes.max(1), model.movers as usize * 8);
        let mut folded = vec![0u8; (FOLD * high * 8) as usize];
        for (from, to) in model.moves.chunks_exact(long.max(8)).zip(folded.chunks_exact_mut((FOLD * rows * 8) as usize)) {
            to[..from.len()].copy_from_slice(from);
        }
        let texture = |label, size: (u32, u32), format, levels: u32| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let send = |texture: &wgpu::Texture, level: u32, size: (u32, u32), bytes: &[u8], each: u32| {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { mip_level: level, ..texture.as_image_copy() },
                bytes,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * each), rows_per_image: Some(size.1) },
                wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            );
        };
        let moves = texture("figure, faces", (FOLD, high), wgpu::TextureFormat::Rgba16Float, 1);
        send(&moves, 0, (FOLD, high), &folded, 8);

        let mut size = model.picture.dimensions();
        let levels = size.0.min(size.1).ilog2().saturating_sub(3).max(1);
        let picture = texture("figure, picture", size, wgpu::TextureFormat::Rgba8UnormSrgb, levels);
        let mut own = model.picture.into_raw();
        for level in 0..levels {
            send(&picture, level, size, &own, 4);
            if level + 1 < levels {
                own = halved(&own, size);
                size = (size.0 / 2, size.1 / 2);
            }
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("figure"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.buffer,
                        offset: 0,
                        size: std::num::NonZeroU64::new(std::mem::size_of::<Doll>() as u64),
                    }),
                },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&picture.create_view(&Default::default())) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&moves.create_view(&Default::default())) },
            ],
        });
        Loaded { corners, triangles, cuts: model.cuts, group, rows }
    }
}

impl Loaded {
    /// The figure as the shader is to have it.
    pub fn dressed(&self, doll: &Doll) -> Doll {
        let mut out = *doll;
        out.paint[2] = self.rows as f32;
        out
    }

    /// The coarsest cut that strays no more than `fine` metres.
    pub fn cut(&self, fine: f32) -> Option<&Cut> {
        self.cuts.iter().rev().find(|c| c.strays <= fine).or(self.cuts.first())
    }
}

/// A picture half as wide and high.
fn halved(of: &[u8], (w, h): (u32, u32)) -> Vec<u8> {
    let (w, across, down) = (w as usize, w as usize / 2, h as usize / 2);
    let mut out = vec![0; across * down * 4];
    for (y, row) in out.chunks_exact_mut(across * 4).enumerate() {
        let (a, b) = (&of[y * 2 * w * 4..][..w * 4], &of[(y * 2 + 1) * w * 4..][..w * 4]);
        for (x, to) in row.chunks_exact_mut(4).enumerate() {
            for (c, to) in to.iter_mut().enumerate() {
                let i = x * 8 + c;
                *to = ((a[i] as u32 + a[i + 4] as u32 + b[i] as u32 + b[i + 4] as u32 + 2) / 4) as u8;
            }
        }
    }
    out
}

/// All there is to draw figures with, and those of the models that are there.
pub(super) struct Dolls {
    pub pens: Pens,
    pub models: Vec<Option<Loaded>>,
}

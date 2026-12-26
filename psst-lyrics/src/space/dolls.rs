//! Figures that bend, drawn as a cartoon is. They have pipelines of their own, made off to the
//! side when a film first has one in it: a film without them costs nothing more.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use super::{
    engine::{MeshId, DEPTH, HDR},
    mesh::Vertex,
};
use crate::shaders;

/// The most figures of one frame.
pub const MOST: usize = 4;

/// What `doll.wgsl` knows of a figure; it says there what each number is.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Doll {
    pub bones: [[[f32; 4]; 3]; 64],
    pub inks: [[[f32; 4]; 4]; 16],
    pub face: [[f32; 4]; 12],
}

/// A figure as it is at a moment.
#[derive(Clone, Copy, Debug)]
pub struct Figure {
    pub mesh: MeshId,
    pub doll: Doll,
    /// A ball that none of it leaves.
    pub middle: Vec3,
    pub radius: f32,
}

/// Room for one of them, on the boundary the graphics card asks for.
pub(super) const SLOT: u64 = (std::mem::size_of::<Doll>() as u64).next_multiple_of(256);

const SOURCE: &str = concat!(include_str!("../shaders/space.wgsl"), include_str!("../shaders/doll.wgsl"));

pub(super) struct Dolls {
    pub buffer: wgpu::Buffer,
    pub group: wgpu::BindGroup,
    /// The line round a figure and the figure, with four samples a pixel and with one. That
    /// one is drawn from both sides: the floor's picture has it upside down.
    pub fine: [wgpu::RenderPipeline; 2],
    pub coarse: [wgpu::RenderPipeline; 2],
    pub dark: wgpu::RenderPipeline,
}

impl Dolls {
    pub fn new(device: &wgpu::Device, globals: &wgpu::BindGroupLayout, world: &wgpu::BindGroupLayout) -> Self {
        let source = std::env::var("PSST_DOLL_WGSL").ok().and_then(|p| std::fs::read_to_string(p).ok()).map(|own| format!("{}{own}", include_str!("../shaders/space.wgsl")));
        let module = shaders::module(device, "lyrics figures", source.unwrap_or_else(|| SOURCE.to_string()));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("figures"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: std::num::NonZeroU64::new(std::mem::size_of::<Doll>() as u64),
                },
                count: None,
            }],
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("figures"),
            size: SLOT * MOST as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("figures"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: std::num::NonZeroU64::new(std::mem::size_of::<Doll>() as u64),
                }),
            }],
        });
        let lay = |world: Option<&wgpu::BindGroupLayout>| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("figures"),
                bind_group_layouts: &[Some(globals), world, None, Some(&layout)],
                immediate_size: 0,
            })
        };
        let (seen, unseen) = (lay(Some(world)), lay(None));
        let corner = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Float32x2];
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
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
        let jobs: Vec<Job> = vec![
            Box::new(|| make("vs_line", Some("fs_line"), 4, Some(wgpu::Face::Front))),
            Box::new(|| make("vs_doll", Some("fs_doll"), 4, Some(wgpu::Face::Back))),
            Box::new(|| make("vs_line", Some("fs_line"), 1, Some(wgpu::Face::Front))),
            Box::new(|| make("vs_doll", Some("fs_doll"), 1, None)),
            Box::new(|| make("vs_doll_dark", None, 1, None)),
        ];
        let mut made = shaders::together(jobs).into_iter();
        let mut take = || made.next().expect("one pipeline a job");
        let fine = [take(), take()];
        let coarse = [take(), take()];
        let dark = take();
        Self { buffer, group, fine, coarse, dark }
    }
}

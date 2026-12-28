//! Draws the 3D stage. One frame: the key light's shadows, the floor's mirror picture at half
//! size, the picture itself with four samples a pixel, light spilling over, the lens, and a
//! last pass that puts it on film and on the screen. A pass whose effect a scene does without
//! is not run.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};

use super::{
    dolls::{self, Cut, Dolls, Figure, Loaded, Model, Pens},
    mesh::{Mesh, Vertex},
};
use crate::{cover::Photo, shaders, upload::Uploads};

pub(super) const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub(super) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Steps down for the glow: each half the size of the one before.
const GLOWS: usize = 5;
/// What comes nearer the lens than this is not drawn.
const NEAR: f32 = 0.08;
/// The most bodies of a set that are drawn or passed over together.
const TOGETHER: usize = 8;
/// The corners of a shape so rich that each of its bodies is drawn or passed over by itself: all
/// that are drawn together are cut as finely as the nearest needs.
const RICH: u32 = 3 * 6000;
/// How far a coarser cut of a shape may stray from it, in pixels.
const STRAY: f32 = 0.5;
/// What a busy frame writes: some two thousand bodies, in bytes.
const WRITES: u64 = 256 * 1024;

/// One body, placed: the rows of its matrix, its two colours, what it is made of, what is
/// happening to it, and how it moves by itself. The shader says what each number means.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Body {
    pub rows: [[f32; 4]; 3],
    pub color: [f32; 4],
    pub side: [f32; 4],
    pub mat: [f32; 4],
    pub fx: [f32; 4],
    pub act: [f32; 4],
}

impl Body {
    pub fn new(place: Mat4) -> Self {
        let t = place.transpose();
        Self {
            rows: [t.x_axis.to_array(), t.y_axis.to_array(), t.z_axis.to_array()],
            color: [1.0; 4],
            side: [0.5, 0.5, 0.5, 0.0],
            ..Default::default()
        }
    }

    /// Where its middle is.
    pub fn at(&self) -> Vec3 {
        Vec3::new(self.rows[0][3], self.rows[1][3], self.rows[2][3])
    }
}

/// What a body is made of. Matches the cases in `space.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuff {
    Matte = 0,
    Gloss = 1,
    Metal = 2,
    Glow = 3,
    Print = 4,
    Stone = 5,
    Building = 6,
    Screen = 7,
    Stripes = 8,
    Checks = 9,
    /// Paper pasted to a wall: creased and stained.
    Paper = 10,
    /// The same with a photograph printed on it in dots.
    Dots = 11,
    Brick = 12,
    /// A record: grooves that catch the light in two fans.
    Vinyl = 13,
    /// Felt and paint that have seen better days.
    Worn = 14,
    /// No thing at all but print on the picture: its own colour whatever the light, and sharp
    /// however fast the camera goes.
    Overlay = 15,
    /// A stand full of people far off, on a quad: `fx[2]` side by side in `fx[3]` rows, swung as
    /// [`Act::Lean`] says though the act itself is none; `side` is held by `mat[1]` of them.
    Stands = 16,
    /// A wall or a bar of little lamps, drawn to its own size: `mat[2]` is one of [`Shows`].
    Lamps = 17,
    /// A long box of which only the edges and the struts between them are there.
    Truss = 18,
    /// One colour printed over another, thinning out into dots toward its foot.
    Halftone = 19,
}

/// What is to be seen on a wall of lamps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    /// Next to nothing, for words to stand before.
    Glass = 0,
    /// How loud a part of the sound is, `fx[3]` which.
    Level = 1,
    /// A drop of light running down it every other beat, `fx[3]` how much of that later.
    Drop = 2,
    /// Picture `fx[2]` in dots.
    Picture = 3,
    Arrows = 4,
    /// Rings from the middle of something round.
    Rings = 5,
    /// Rows of dots with a wave running through them.
    Dots = 6,
}

/// Things made of light or air rather than matter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Air {
    Glow = 0,
    Beam = 1,
    Ring = 2,
    Streak = 3,
    Smoke = 4,
    Sheet = 5,
    Glint = 6,
    Picture = 7,
    Glass = 8,
}

/// How a body moves with the song without the CPU's help.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Hop = 1,
    Swell = 2,
    Bar = 3,
    Turn = 4,
    Swing = 5,
    Float = 6,
    Pump = 7,
    Roll = 8,
    Sweep = 9,
    /// Out toward its face with each beat, its phase in beats after it.
    Wave = 10,
    /// One of the robots of the house: its head on the camera, its joints on the beat.
    Crew = 11,
    /// The hand of a clock: where it stands at the song's start, and how fast it goes.
    Hand = 12,
    /// A note: lit as the beat runs past it, by so much, and again after so many beats.
    Play = 13,
    /// Held at its foot and leaned from side to side: how much later than others, how far, and
    /// how much of the way there and back in a beat.
    Lean = 14,
    /// Hangs over the stage and comes down for a part of the song: which of the four that do
    /// (`Globals::hung`), and how far up it is before.
    Lower = 15,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MeshId(pub u32);

/// How a body is drawn besides being there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct How {
    /// Light and air: over what is there, in the order given.
    pub clear: bool,
    /// It throws a shadow.
    pub casts: bool,
    /// The floor mirrors it.
    pub mirrored: bool,
}

impl How {
    pub const SOLID: How = How { clear: false, casts: true, mirrored: true };
    /// Solid, but too far or too flat to be worth a shadow.
    pub const SET: How = How { clear: false, casts: false, mirrored: true };
    pub const CLEAR: How = How { clear: true, casts: false, mirrored: false };
    /// On the picture rather than there: for [`Stuff::Overlay`].
    pub const OVERLAY: How = How { clear: false, casts: false, mirrored: false };
    /// Light bright enough to see in the floor.
    pub const LIGHT: How = How { clear: true, casts: false, mirrored: true };
}

#[derive(Clone, Copy, Debug)]
pub struct Draw {
    mesh: MeshId,
    first: u32,
    count: u32,
    how: How,
}

/// Bodies to draw, gathered and then put in the order the GPU wants them.
#[derive(Default)]
pub struct List {
    items: Vec<(u64, MeshId, How, Body)>,
    order: Vec<(u64, u32)>,
    bodies: Vec<Body>,
    draws: Vec<Draw>,
}

impl List {
    pub fn clear(&mut self) {
        self.items.clear();
        self.bodies.clear();
        self.draws.clear();
    }

    pub fn push(&mut self, mesh: MeshId, how: How, body: Body) {
        let key = if how.clear {
            // Kept in the order they came.
            1 << 63 | self.items.len() as u64
        } else {
            (how.casts as u64) << 33 | (how.mirrored as u64) << 32 | mesh.0 as u64
        };
        self.items.push((key, mesh, how, body));
    }

    /// [`Self::push`], giving the body back to finish.
    pub fn add(&mut self, mesh: MeshId, how: How, body: Body) -> &mut Body {
        self.push(mesh, how, body);
        let at = self.items.len() - 1;
        &mut self.items[at].3
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The bodies as given, to look at or change before they are drawn.
    pub fn bodies_mut(&mut self) -> impl Iterator<Item = (MeshId, How, &mut Body)> {
        self.items.iter_mut().map(|(_, m, h, b)| (*m, *h, b))
    }

    /// The same to look at only, in the order they were pushed.
    pub fn items(&self) -> impl Iterator<Item = (MeshId, How, &Body)> {
        self.items.iter().map(|(_, m, h, b)| (*m, *h, b))
    }

    pub fn retain(&mut self, mut keep: impl FnMut(MeshId, How, &Body) -> bool) {
        self.items.retain(|(_, m, h, b)| keep(*m, *h, b));
    }

    /// Puts everything in drawing order: solid bodies by mesh, then light and air as given.
    pub fn seal(&mut self) {
        self.order.clear();
        self.order.extend(self.items.iter().enumerate().map(|(i, it)| (it.0, i as u32)));
        self.order.sort_unstable();
        self.bodies.clear();
        self.draws.clear();
        for &(_, i) in &self.order {
            let (_, mesh, how, body) = self.items[i as usize];
            let at = self.bodies.len() as u32;
            self.bodies.push(body);
            match self.draws.last_mut() {
                Some(d) if d.mesh == mesh && d.how == how => d.count += 1,
                _ => self.draws.push(Draw { mesh, first: at, count: 1, how }),
            }
        }
    }
}

/// Bodies that stay: uploaded once and drawn from there, as far as they are in sight.
pub struct Baked {
    buffer: wgpu::Buffer,
    bunches: Vec<Bunch>,
    /// Where each body stands, as [`Span::stand`] has it.
    stands: Vec<Vec4>,
}

/// A few bodies of one mesh that stand near each other.
struct Bunch {
    draw: Draw,
    /// A ball that none of them ever leaves.
    middle: Vec3,
    radius: f32,
}

/// Puts bodies that stand near each other next to each other in the list.
fn gather(bodies: &mut [Body]) {
    if bodies.len() <= TOGETHER {
        return;
    }
    let (lo, hi) = bodies.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), body| (a.min(body.at()), b.max(body.at())));
    let along = (hi - lo).max_position();
    // Only whole bunches, but for the last.
    let half = (bodies.len() / 2).next_multiple_of(TOGETHER);
    bodies.select_nth_unstable_by(half, |a, b| a.at()[along].total_cmp(&b.at()[along]));
    let (a, b) = bodies.split_at_mut(half);
    gather(a);
    gather(b);
}

/// What one pass looks at: what it cannot see is left out of it, and what it sees small is
/// drawn from a coarser cut.
struct View {
    /// The planes it ends at, looking inward.
    sides: [Vec4; 5],
    /// Where it looks from; none when it looks along parallel lines.
    eye: Option<Vec3>,
    /// The pixels one unit takes up, at distance 1 when it looks from a point.
    pixels: f32,
}

impl View {
    fn new(vp: &[[f32; 4]; 4], eye: Option<Vec3>, pixels: f32) -> Self {
        let m = Mat4::from_cols_array_2d(vp);
        let (x, y, z, w) = (m.row(0), m.row(1), m.row(2), m.row(3));
        Self {
            sides: [w + x, w - x, w + y, w - y, w - z].map(|s| s / s.truncate().length().max(1e-9)),
            eye,
            pixels,
        }
    }

    /// Whether any of a ball can be in it.
    fn sees(&self, middle: Vec3, radius: f32) -> bool {
        self.sides.iter().all(|s| s.truncate().dot(middle) + s.w >= -radius)
    }

    /// How many pixels one unit of a mesh takes up that stands at `at.xyz`, enlarged by `at.w`.
    fn fineness(&self, at: Vec4) -> f32 {
        at.w * self.eye.map_or(self.pixels, |eye| self.pixels / at.truncate().distance(eye).max(NEAR))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Globals {
    pub vp: [[f32; 4]; 4],
    pub light_vp: [[f32; 4]; 4],
    pub eye: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub fwd: [f32; 4],
    pub light: [f32; 4],
    pub key: [f32; 4],
    pub high: [f32; 4],
    pub low: [f32; 4],
    pub rim: [f32; 4],
    pub sky_high: [f32; 4],
    pub sky_low: [f32; 4],
    pub sun: [f32; 4],
    pub sun_col: [f32; 4],
    pub fog: [f32; 4],
    pub ground: [f32; 4],
    pub ground_a: [f32; 4],
    pub ground_b: [f32; 4],
    pub pool: [f32; 4],
    pub gobo: [f32; 4],
    /// Worked out from the light and the slant when a frame is drawn.
    pub gobo_x: [f32; 4],
    pub gobo_y: [f32; 4],
    pub beat: [f32; 4],
    pub song: [f32; 4],
    pub screen: [f32; 4],
    pub dust: [f32; 4],
    pub dust_col: [f32; 4],
    pub waves: [[f32; 4]; 4],
    /// How far up each group of lights is, and how far down what hangs over the stage.
    pub cues: [[f32; 4]; 3],
    pub hung: [f32; 4],
    /// Where on the floor whoever sings stands, how much of them is there and how large they
    /// are, and the colour of their light.
    pub feet: [[f32; 4]; 2],
    pub feet_col: [[f32; 4]; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Post {
    pub prev: [[f32; 4]; 4],
    pub eye: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub fwd: [f32; 4],
    pub size: [f32; 4],
    pub bloom: [f32; 4],
    pub lens: [f32; 4],
    pub grade: [f32; 4],
    pub shade: [f32; 4],
    pub flash: [f32; 4],
    pub broken: [f32; 4],
    pub wipe: [f32; 4],
    pub wipe_a: [f32; 4],
    pub wipe_b: [f32; 4],
    pub misc: [f32; 4],
    /// What the picture is printed on: how far its blacks stay open, a screen of dots, the
    /// lines of a tape, and how warm it is (below 0 cool).
    pub stock: [f32; 4],
}

/// The camera: where it is, which way it looks, how it is tilted and how wide it sees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: Vec3,
    /// Radians: turned left about y, tilted up, and rolled anticlockwise.
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    /// Half the picture's height at distance 1.
    pub spread: f32,
}

impl Camera {
    /// Right, up and forward.
    pub fn axes(&self) -> [Vec3; 3] {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let fwd = Vec3::new(-sy * cp, sp, -cy * cp);
        let right = Vec3::new(cy, 0.0, -sy);
        let up = right.cross(fwd);
        let (sr, cr) = self.roll.sin_cos();
        [right * cr + up * sr, up * cr - right * sr, fwd]
    }

    /// From the world to the picture, far things toward 0 in depth.
    pub fn matrix(&self, aspect: f32) -> Mat4 {
        let [r, u, f] = self.axes();
        let view = Mat4::from_cols_array(&[
            r.x, u.x, -f.x, 0.0, //
            r.y, u.y, -f.y, 0.0, //
            r.z, u.z, -f.z, 0.0, //
            -r.dot(self.eye), -u.dot(self.eye), f.dot(self.eye), 1.0,
        ]);
        let k = 1.0 / self.spread.max(1e-3);
        let lens = Mat4::from_cols_array(&[
            k / aspect.max(1e-3), 0.0, 0.0, 0.0, //
            0.0, k, 0.0, 0.0, //
            0.0, 0.0, 0.0, -1.0, //
            0.0, 0.0, NEAR, 0.0,
        ]);
        lens * view
    }

    /// Where `p` lands in the picture, −1..1 each way with y up, and how far away it is.
    pub fn project(&self, p: Vec3, aspect: f32) -> (f32, f32, f32) {
        let [r, u, f] = self.axes();
        let d = p - self.eye;
        let z = d.dot(f);
        let k = 1.0 / (z.max(1e-3) * self.spread);
        (d.dot(r) * k / aspect, d.dot(u) * k, z)
    }
}

/// How finely the stage is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detail {
    /// The most pixels the picture is drawn with; a bigger screen scales it up.
    pub pixels: f32,
    pub samples: u32,
    /// What stands on a floor is seen in it.
    pub mirror: bool,
    pub shadows: bool,
    /// The most frames a second.
    pub fps: f64,
    /// About what a frame costs, against the finest.
    pub cost: f32,
}

/// From the finest down to what any graphics chip can do.
pub const DETAILS: [Detail; 6] = [
    Detail { pixels: 2560.0 * 1440.0 * 0.62, samples: 4, mirror: true, shadows: true, fps: 240.0, cost: 1.0 },
    Detail { pixels: 1920.0 * 1080.0 * 0.75, samples: 4, mirror: true, shadows: true, fps: 60.0, cost: 0.72 },
    Detail { pixels: 1920.0 * 1080.0 * 0.52, samples: 4, mirror: true, shadows: true, fps: 60.0, cost: 0.54 },
    Detail { pixels: 1920.0 * 1080.0 * 0.40, samples: 4, mirror: true, shadows: true, fps: 45.0, cost: 0.36 },
    Detail { pixels: 1920.0 * 1080.0 * 0.32, samples: 4, mirror: false, shadows: true, fps: 40.0, cost: 0.22 },
    Detail { pixels: 960.0 * 540.0, samples: 1, mirror: false, shadows: false, fps: 30.0, cost: 0.08 },
];

/// Where a mesh lies in the buffers, and the ball round it.
struct Span {
    first: u32,
    count: u32,
    base: i32,
    middle: Vec3,
    radius: f32,
    /// How many coarser cuts of the same shape come after it, and how far this one strays
    /// from the shape, in its own units.
    coarser: u32,
    strays: f32,
}

/// What a step of 1 along each axis of a mesh comes to in the world.
fn columns(body: &Body) -> [Vec3; 3] {
    let [a, b, c] = body.rows;
    [0, 1, 2].map(|i| Vec3::new(a[i], b[i], c[i]))
}

impl Span {
    /// Where the middle of `body` is, drawn from this mesh, and how much it enlarges what a
    /// cut strays by. A long thin body shows that across, hardly along.
    fn stand(&self, body: &Body) -> Vec4 {
        let [a, b, c] = columns(body).map(Vec3::length);
        let (long, wide) = (a.max(b).max(c), a.max(b).min(a.min(b).max(c)));
        let scale = std::f32::consts::SQRT_2 * long * wide / (long * long + wide * wide).sqrt().max(1e-9);
        self.middle_of(body).extend(scale)
    }

    fn middle_of(&self, body: &Body) -> Vec3 {
        let [a, b, c] = columns(body);
        body.at() + a * self.middle.x + b * self.middle.y + c * self.middle.z
    }

    /// A ball that `body`, drawn from this mesh, never leaves however it moves with the song.
    fn ball(&self, body: &Body) -> (Vec3, f32) {
        let scale = columns(body).map(Vec3::length).into_iter().fold(0.0, f32::max);
        if body.fx[0] > 1.0 {
            // It melts: there is no telling where to.
            return (body.at(), f32::INFINITY);
        }
        if body.act[0] <= 0.5 {
            return (self.middle_of(body), self.radius * scale);
        }
        if body.act[0] > 10.5 {
            // Its feet stay where they are, or its middle does.
            let own = if body.act[0] < 11.5 { self.radius * scale * 1.12 } else { (self.middle.length() + self.radius) * scale };
            return (if body.act[0] < 11.5 { self.middle_of(body) } else { body.at() }, own);
        }
        // Turning goes about its own middle, the rest up and down or out by what `act` says.
        let much = body.act[2].abs() * 1.5;
        let own = (self.middle.length() + self.radius) * scale * (1.0 + much);
        (body.at(), own + much * scale.max(1.0))
    }
}

struct Pipes {
    sky: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    floor: wgpu::RenderPipeline,
    clear: wgpu::RenderPipeline,
    dust: wgpu::RenderPipeline,
}

struct Targets {
    screen: (u32, u32),
    step: usize,
    size: (u32, u32),
    samples: u32,
    color: Option<wgpu::TextureView>,
    scene: wgpu::TextureView,
    depth: wgpu::TextureView,
    mirror: wgpu::TextureView,
    mirror_depth: wgpu::TextureView,
    mirror_soft: wgpu::TextureView,
    glows: Vec<wgpu::TextureView>,
    lens: wgpu::TextureView,
    /// What each post pass reads: the mirror's blur, the glow's steps down and up, the lens,
    /// and the last pass.
    soft_group: wgpu::BindGroup,
    down_groups: Vec<wgpu::BindGroup>,
    up_groups: Vec<wgpu::BindGroup>,
    scene_group: wgpu::BindGroup,
    final_group: wgpu::BindGroup,
    mirrors: wgpu::BindGroup,
}

/// The finished picture and the one before it, for one to give way softly to the other.
struct Stills {
    screen: (u32, u32),
    views: [wgpu::TextureView; 2],
    /// Reads the first as the new one, and the second.
    groups: [wgpu::BindGroup; 2],
    /// Which of them is the new one, and what it shows.
    on: usize,
    shown: Option<u32>,
    /// Whether there is anything in the other.
    before: bool,
}

/// Room for one copy of the globals, on the boundary the GPU asks for.
const SLOT: u64 = 768;
const SHADOW_SIDE: u32 = 2048;

pub struct Engine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    srgb_output: bool,
    globals: wgpu::Buffer,
    globals_group: wgpu::BindGroup,
    post: wgpu::Buffer,
    post_layout: wgpu::BindGroupLayout,
    globals_layout: wgpu::BindGroupLayout,
    world_layout: wgpu::BindGroupLayout,
    mirror_layout: wgpu::BindGroupLayout,
    world_group: Option<wgpu::BindGroup>,
    shadow_map: wgpu::TextureView,
    shadow_smp: wgpu::Sampler,
    sampler: wgpu::Sampler,
    pictures: wgpu::TextureView,
    random: wgpu::TextureView,
    random_smp: wgpu::Sampler,
    fine: Pipes,
    coarse: Pipes,
    shadow_pipe: wgpu::RenderPipeline,
    soft_pipe: wgpu::RenderPipeline,
    bright_pipe: wgpu::RenderPipeline,
    down_pipe: wgpu::RenderPipeline,
    up_pipe: wgpu::RenderPipeline,
    lens_pipe: wgpu::RenderPipeline,
    final_pipe: wgpu::RenderPipeline,
    over_pipe: wgpu::RenderPipeline,
    targets: Option<Targets>,
    stills: Option<Stills>,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    spans: Vec<Span>,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    sent: (usize, usize),
    bodies: wgpu::Buffer,
    capacity: usize,
    uploads: Uploads,
    /// Which of [`DETAILS`] it is drawn at.
    step: usize,
    /// What draws figures, once a film has had one, and where it comes from while it is made.
    dolls: Option<Dolls>,
    making: Option<std::sync::mpsc::Receiver<Made>>,
    /// The models that are being made.
    asked: Vec<usize>,
    /// Which models the film being shown wants, and where they are to be had.
    wanted: Vec<usize>,
    models: Option<fn(usize) -> Option<Model>>,
}

/// What comes of making what draws figures: the pipelines, and the models that were wanted.
struct Made {
    pens: Pens,
    models: Vec<(usize, Loaded)>,
}

/// How much one pass draws.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tally {
    pub draws: usize,
    pub bodies: usize,
    pub triangles: usize,
}

/// Everything that makes up one frame.
pub struct Frame<'a> {
    pub camera: Camera,
    /// The camera a shutter's time ago, for the smear.
    pub before: Camera,
    pub globals: Globals,
    pub post: Post,
    /// Flecks in the air.
    pub dust: u32,
    /// Whether there is a floor.
    pub floor: bool,
    pub set: Option<&'a Baked>,
    pub list: &'a List,
    /// Those that bend, over all of that.
    pub dolls: &'a [Figure],
    /// Of a film played as one picture after another: which this is, and how far it has taken
    /// over from the one before.
    pub over: Option<(u32, f32)>,
}

impl Engine {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let srgb_output = format.remove_srgb_suffix() != format;
        let space = shaders::module(&device, "lyrics stage", include_str!("../shaders/space.wgsl"));
        let film = shaders::module(&device, "lyrics film", include_str!("../shaders/post.wgsl"));
        let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let uniform = |binding, dynamic, size| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: both,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: dynamic,
                min_binding_size: std::num::NonZeroU64::new(size),
            },
            count: None,
        };
        let image = |binding, sample_type, view_dimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension,
                multisampled: false,
            },
            count: None,
        };
        let sampling = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(ty),
            count: None,
        };
        let smooth = wgpu::TextureSampleType::Float { filterable: true };
        use wgpu::TextureViewDimension as Dim;
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stage globals"),
            entries: &[uniform(0, true, std::mem::size_of::<Globals>() as u64)],
        });
        let world_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stage world"),
            entries: &[
                image(0, wgpu::TextureSampleType::Depth, Dim::D2),
                sampling(1, wgpu::SamplerBindingType::Comparison),
                image(2, smooth, Dim::D2Array),
                sampling(3, wgpu::SamplerBindingType::Filtering),
                image(4, smooth, Dim::D2),
                sampling(5, wgpu::SamplerBindingType::Filtering),
            ],
        });
        let mirror_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stage mirrors"),
            entries: &[image(0, smooth, Dim::D2), image(1, smooth, Dim::D2)],
        });
        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stage post"),
            entries: &[
                uniform(0, false, std::mem::size_of::<Post>() as u64),
                sampling(1, wgpu::SamplerBindingType::Filtering),
                image(2, smooth, Dim::D2),
                image(3, smooth, Dim::D2),
                image(4, smooth, Dim::D2),
            ],
        });
        let layout = |groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("stage"),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let dark_layout = layout(&[Some(&globals_layout)]);
        let body_layout = layout(&[Some(&globals_layout), Some(&world_layout)]);
        let floor_layout = layout(&[Some(&globals_layout), Some(&world_layout), Some(&mirror_layout)]);
        let film_layout = layout(&[Some(&post_layout)]);

        let corner = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Float32x2];
        let placed = wgpu::vertex_attr_array![
            3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4,
            7 => Float32x4, 8 => Float32x4, 9 => Float32x4, 10 => Float32x4
        ];
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &corner,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Body>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &placed,
            }),
        ];
        // What light and air write: colour already times its cover, and cover 0 adds.
        let over = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::REPLACE,
        };
        // In the mirror picture, alpha says how much of the sky is covered.
        let over_mirror = wgpu::BlendState {
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Max,
            },
            ..over
        };
        struct Make<'a> {
            vs: &'a str,
            fs: &'a str,
            layout: &'a wgpu::PipelineLayout,
            bodies: bool,
            samples: u32,
            blend: Option<wgpu::BlendState>,
            writes: wgpu::ColorWrites,
            depth: Option<(bool, wgpu::CompareFunction)>,
            cull: Option<wgpu::Face>,
        }
        let make = |m: Make| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(m.fs),
                layout: Some(m.layout),
                vertex: wgpu::VertexState {
                    module: &space,
                    entry_point: Some(m.vs),
                    compilation_options: Default::default(),
                    buffers: if m.bodies { &buffers } else { &[] },
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: m.cull,
                    ..Default::default()
                },
                depth_stencil: m.depth.map(|(write, compare)| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: m.samples,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &space,
                    entry_point: Some(m.fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: HDR,
                        blend: m.blend,
                        write_mask: m.writes,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::CompareFunction as Test;
        // The longest to compile first.
        let sorts = |samples: u32, mirror: bool| {
            [
                Make {
                    vs: "vs_body",
                    fs: "fs_solid",
                    layout: &body_layout,
                    bodies: true,
                    samples,
                    blend: None,
                    writes: wgpu::ColorWrites::ALL,
                    depth: Some((true, Test::Greater)),
                    cull: (!mirror).then_some(wgpu::Face::Back),
                },
                Make {
                    vs: "vs_floor",
                    fs: "fs_floor",
                    layout: &floor_layout,
                    bodies: false,
                    samples,
                    blend: None,
                    writes: wgpu::ColorWrites::ALL,
                    depth: Some((true, Test::Greater)),
                    cull: None,
                },
                Make {
                    vs: "vs_body",
                    fs: "fs_clear",
                    layout: &body_layout,
                    bodies: true,
                    samples,
                    blend: Some(if mirror { over_mirror } else { over }),
                    // The distance written by what lies behind stays.
                    writes: if mirror { wgpu::ColorWrites::ALL } else { wgpu::ColorWrites::COLOR },
                    depth: Some((false, Test::Greater)),
                    cull: None,
                },
                Make {
                    vs: "vs_full",
                    fs: "fs_sky",
                    layout: &body_layout,
                    bodies: false,
                    samples,
                    blend: None,
                    writes: wgpu::ColorWrites::ALL,
                    depth: Some((false, Test::GreaterEqual)),
                    cull: None,
                },
                Make {
                    vs: "vs_dust",
                    fs: "fs_dust",
                    layout: &body_layout,
                    bodies: false,
                    samples,
                    blend: Some(over),
                    writes: wgpu::ColorWrites::COLOR,
                    depth: Some((false, Test::Greater)),
                    cull: None,
                },
            ]
        };
        let shadows = || {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("stage shadows"),
                layout: Some(&dark_layout),
                vertex: wgpu::VertexState {
                    module: &space,
                    entry_point: Some("vs_shadow"),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(Test::Less),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState {
                        constant: 2,
                        slope_scale: 2.2,
                        clamp: 0.0,
                    },
                }),
                multisample: Default::default(),
                fragment: None,
                multiview_mask: None,
                cache: None,
            })
        };
        let add = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::REPLACE,
        };
        let pass = |fs: &str, format, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&film_layout),
                vertex: wgpu::VertexState {
                    module: &film,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &film,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        type Job<'a> = Box<dyn FnOnce() -> wgpu::RenderPipeline + Send + 'a>;
        let mut jobs: Vec<Job> = Vec::new();
        for m in sorts(4, false) {
            jobs.push(Box::new(|| make(m)));
        }
        jobs.push(Box::new(shadows));
        jobs.push(Box::new(|| pass("fs_final", format, None)));
        jobs.push(Box::new(|| pass("fs_lens", HDR, None)));
        jobs.push(Box::new(|| pass("fs_bright", HDR, None)));
        jobs.push(Box::new(|| pass("fs_down", HDR, None)));
        jobs.push(Box::new(|| pass("fs_up", HDR, Some(add))));
        jobs.push(Box::new(|| pass("fs_soft", HDR, None)));
        jobs.push(Box::new(|| pass("fs_over", format, None)));
        let mut made = shaders::together(jobs).into_iter();
        let mut take = || made.next().expect("one pipeline a job");
        let fine = Pipes {
            solid: take(),
            floor: take(),
            clear: take(),
            sky: take(),
            dust: take(),
        };
        let shadow_pipe = take();
        let [final_pipe, lens_pipe, bright_pipe, down_pipe, up_pipe, soft_pipe, over_pipe] = std::array::from_fn(|_| take());
        // The mirror's are of the same shaders, which the driver has ready by now.
        let mirrors = sorts(1, true).map(|m| Box::new(|| make(m)) as Job).into_iter().collect();
        let mut made = shaders::together(mirrors).into_iter();
        let mut take = || made.next().expect("one pipeline a job");
        let coarse = Pipes {
            solid: take(),
            floor: take(),
            clear: take(),
            sky: take(),
            dust: take(),
        };
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stage globals"),
            size: SLOT * 2,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage globals"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &globals,
                    offset: 0,
                    size: std::num::NonZeroU64::new(std::mem::size_of::<Globals>() as u64),
                }),
            }],
        });
        let post = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stage post"),
            size: std::mem::size_of::<Post>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("stage"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let shadow_smp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("stage shadows"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(Test::LessEqual),
            ..Default::default()
        });
        let random_smp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("stage noise"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let random = super::pictures::random(&device, &queue);
        let shadow_map = target(&device, "stage shadows", (SHADOW_SIDE, SHADOW_SIDE), DEPTH, 1, true);
        let pictures = super::pictures::upload(
            &device,
            &queue,
            &[crate::cover::photo(&crate::cover::placeholder().mips[0])],
        );
        let vertex_buffer = mesh_buffer(&device, 1 << 20, wgpu::BufferUsages::VERTEX);
        let index_buffer = mesh_buffer(&device, 1 << 19, wgpu::BufferUsages::INDEX);
        let capacity = 1024;
        let bodies = body_buffer(&device, capacity);
        Self {
            format,
            srgb_output,
            globals,
            globals_group,
            post,
            world_group: None,
            shadow_map,
            shadow_smp,
            sampler,
            pictures,
            random,
            random_smp,
            fine,
            coarse,
            shadow_pipe,
            soft_pipe,
            bright_pipe,
            down_pipe,
            up_pipe,
            lens_pipe,
            final_pipe,
            over_pipe,
            targets: None,
            stills: None,
            vertices: Vec::new(),
            indices: Vec::new(),
            spans: Vec::new(),
            vertex_buffer,
            index_buffer,
            sent: (0, 0),
            bodies,
            capacity,
            uploads: Uploads::new(&device, WRITES),
            step: 0,
            dolls: None,
            making: None,
            asked: Vec::new(),
            wanted: Vec::new(),
            models: None,
            globals_layout,
            post_layout,
            world_layout,
            mirror_layout,
            device,
            queue,
        }
    }

    /// Has what draws figures made, off to the side: a film with these models in it is coming.
    /// `load` gets one of them ready, which takes a while.
    pub fn call_dolls(&mut self, which: &[usize], load: fn(usize) -> Option<Model>) {
        self.wanted = which.to_vec();
        self.models = Some(load);
        self.make_dolls();
    }

    /// The models that are wanted and not there yet.
    fn missing(&self) -> Vec<usize> {
        self.wanted.iter().copied().filter(|&k| !self.has_doll(k)).collect()
    }

    fn make_dolls(&mut self) {
        let missing = self.missing();
        let Some(load) = self.models.filter(|_| !missing.is_empty() && self.making.is_none()) else { return };
        let (device, queue, globals, world) = (self.device.clone(), self.queue.clone(), self.globals_layout.clone(), self.world_layout.clone());
        let pens = self.dolls.as_ref().map(|d| d.pens.clone());
        let (done, making) = std::sync::mpsc::channel();
        self.making = Some(making);
        self.asked = missing.clone();
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let made = std::thread::scope(|scope| {
                let models: Vec<_> = missing.iter().map(|&k| (k, scope.spawn(move || load(k)))).collect();
                let pens = pens.unwrap_or_else(|| Pens::new(&device, &globals, &world));
                let models = models.into_iter().filter_map(|(k, m)| Some((k, pens.load(&device, &queue, m.join().ok()??)))).collect();
                Made { pens, models }
            });
            log::info!("Dynamic Lyrics: the singers {missing:?} ready in {:.0} ms", started.elapsed().as_secs_f32() * 1e3);
            // Whoever asked may have gone.
            let _ = done.send(made);
        });
    }

    /// Whether figures can be drawn yet. `wait` is for who would rather have the whole picture
    /// late than one without them.
    pub fn has_dolls(&mut self, wait: bool) -> bool {
        use std::sync::mpsc::TryRecvError::{Disconnected, Empty};
        loop {
            // Another film may have come meanwhile, or they were let go of.
            self.make_dolls();
            let Some(making) = &self.making else { break };
            let made = if wait { making.recv().map_err(|_| Disconnected) } else { making.try_recv() };
            if matches!(made, Err(Empty)) {
                break;
            }
            self.making = None;
            if let Ok(made) = made {
                let dolls = self.dolls.get_or_insert_with(|| Dolls { pens: made.pens, models: Vec::new() });
                for (k, model) in made.models {
                    if dolls.models.len() <= k {
                        dolls.models.resize_with(k + 1, || None);
                    }
                    dolls.models[k] = Some(model);
                }
            }
            // What did not come of it will not the next time either.
            let failed: Vec<usize> = std::mem::take(&mut self.asked).into_iter().filter(|&k| !self.has_doll(k)).collect();
            if !failed.is_empty() {
                log::warn!("Dynamic Lyrics: the singers {failed:?} cannot be shown");
                self.wanted.retain(|k| !failed.contains(k));
            }
        }
        self.dolls.is_some() && self.making.is_none()
    }

    /// Whether a model is there to be drawn.
    pub fn has_doll(&self, model: usize) -> bool {
        self.dolls.as_ref().is_some_and(|d| d.models.get(model).is_some_and(Option::is_some))
    }

    /// Lets go of what only a film being shown needs: its pictures and what it is drawn on.
    pub fn rest(&mut self) {
        if let Some(dolls) = &mut self.dolls {
            dolls.models.clear();
        }
        self.targets = None;
        self.stills = None;
        self.world_group = None;
        self.pictures = super::pictures::upload(
            &self.device,
            &self.queue,
            &[crate::cover::photo(&crate::cover::placeholder().mips[0])],
        );
        self.vertex_buffer = mesh_buffer(&self.device, 1 << 20, wgpu::BufferUsages::VERTEX);
        self.index_buffer = mesh_buffer(&self.device, 1 << 19, wgpu::BufferUsages::INDEX);
        self.sent = (0, 0);
        self.bodies = body_buffer(&self.device, 1024);
        self.capacity = 1024;
        self.uploads = Uploads::new(&self.device, WRITES);
    }

    /// Keeps a mesh for drawing.
    pub fn add(&mut self, mesh: &Mesh) -> MeshId {
        self.add_cuts(&[(mesh, 0.0)])
    }

    /// Keeps one shape cut ever more coarsely, each with how far it strays from the shape at
    /// most: a set draws what is small in the picture from a coarser one.
    pub fn add_cuts(&mut self, cuts: &[(&Mesh, f32)]) -> MeshId {
        let id = MeshId(self.spans.len() as u32);
        for (i, (mesh, strays)) in cuts.iter().enumerate() {
            let (lo, hi) = if mesh.vertices.is_empty() { Default::default() } else { mesh.bounds() };
            let middle = (lo + hi) * 0.5;
            let radius = mesh.vertices.iter().map(|v| Vec3::from(v.pos).distance(middle)).fold(0.0, f32::max);
            self.spans.push(Span {
                first: self.indices.len() as u32,
                count: mesh.indices.len() as u32,
                base: self.vertices.len() as i32,
                middle,
                radius,
                coarser: (cuts.len() - 1 - i) as u32,
                strays: *strays,
            });
            self.vertices.extend_from_slice(&mesh.vertices);
            self.indices.extend_from_slice(&mesh.indices);
        }
        id
    }

    /// Forgets every mesh from `id` on, so a new song's letters take the last one's place.
    pub fn forget_from(&mut self, id: MeshId) {
        let Some(span) = self.spans.get(id.0 as usize) else { return };
        self.vertices.truncate(span.base as usize);
        self.indices.truncate(span.first as usize);
        self.spans.truncate(id.0 as usize);
        self.sent.0 = self.sent.0.min(self.vertices.len());
        self.sent.1 = self.sent.1.min(self.indices.len());
    }

    /// The triangles of a mesh.
    pub fn triangles(&self, id: MeshId) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        self.corners(id).map(|t| t.map(|v| Vec3::from(v.pos)))
    }

    /// The triangles of the side of a mesh that is read, or all of them when it has none.
    pub fn face(&self, id: MeshId) -> Vec<[Vec3; 3]> {
        let front = |t: &[Vertex; 3]| t.iter().all(|v| v.normal[3] == 0);
        let any = self.corners(id).any(|t| front(&t));
        self.corners(id).filter(|t| !any || front(t)).map(|t| t.map(|v| Vec3::from(v.pos))).collect()
    }

    fn corners(&self, id: MeshId) -> impl Iterator<Item = [Vertex; 3]> + '_ {
        let (first, count, base) = self.spans.get(id.0 as usize).map_or((0, 0, 0), |s| (s.first as usize, s.count as usize, s.base as usize));
        self.indices[first..first + count]
            .chunks_exact(3)
            .map(move |t| [t[0], t[1], t[2]].map(|i| self.vertices[base + i as usize]))
    }

    /// How many meshes there are.
    pub fn next_mesh(&self) -> MeshId {
        MeshId(self.spans.len() as u32)
    }

    /// The pictures prints and screens show: the cover first, then the film's own, in order.
    pub fn set_photos(&mut self, photos: &[Photo]) {
        if photos.is_empty() {
            return;
        }
        let limit = self.device.limits().max_texture_array_layers as usize;
        self.pictures = super::pictures::upload(&self.device, &self.queue, &photos[..photos.len().min(limit)]);
        self.world_group = None;
    }

    /// Puts bodies that stay where they are on the GPU for good.
    pub fn bake(&mut self, list: &mut List) -> Baked {
        list.seal();
        let mut bunches = Vec::new();
        let mut stands = vec![Vec4::ZERO; list.bodies.len()];
        for d in &list.draws {
            let Some(span) = self.spans.get(d.mesh.0 as usize) else { continue };
            let own = d.first as usize..(d.first + d.count) as usize;
            let bodies = &mut list.bodies[own.clone()];
            if !d.how.clear {
                gather(bodies);
            }
            for (stand, body) in stands[own].iter_mut().zip(bodies.iter()) {
                *stand = span.stand(body);
            }
            let together = if span.count > RICH && span.coarser > 0 { 1 } else { TOGETHER };
            for (i, few) in bodies.chunks(together).enumerate() {
                let balls: Vec<_> = few.iter().map(|b| span.ball(b)).collect();
                let (lo, hi) = balls.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), l| (a.min(l.0), b.max(l.0)));
                let middle = (lo + hi) * 0.5;
                bunches.push(Bunch {
                    draw: Draw {
                        first: d.first + (i * together) as u32,
                        count: few.len() as u32,
                        ..*d
                    },
                    middle,
                    radius: balls.iter().map(|l| l.0.distance(middle) + l.1).fold(0.0, f32::max),
                });
            }
        }
        let buffer = body_buffer(&self.device, list.bodies.len().max(1));
        if !list.bodies.is_empty() {
            self.queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&list.bodies));
        }
        Baked { buffer, bunches, stands }
    }

    /// The draws that show the bodies `pick` takes in `view`: whether they are the set's, the
    /// mesh, and which bodies. Those that stay come before those of the moment.
    fn draws(&self, frame: &Frame, view: &View, pick: impl Fn(How) -> bool, mut each: impl FnMut(bool, &Span, std::ops::Range<u32>)) {
        // Neighbours that look the same are drawn as one.
        let mut open: Option<(usize, std::ops::Range<u32>)> = None;
        for (set, b) in frame.set.iter().flat_map(|s| s.bunches.iter().map(move |b| (s, b))) {
            if !pick(b.draw.how) || !view.sees(b.middle, b.radius) {
                continue;
            }
            let own = b.draw.first..b.draw.first + b.draw.count;
            let at = self.cut(b.draw.mesh, view, set.stands[own.start as usize..own.end as usize].iter().copied());
            match &mut open {
                Some((mesh, range)) if *mesh == at && range.end == own.start => range.end = own.end,
                _ => {
                    if let Some((mesh, range)) = open.replace((at, own)) {
                        each(true, &self.spans[mesh], range);
                    }
                }
            }
        }
        if let Some((mesh, range)) = open {
            each(true, &self.spans[mesh], range);
        }
        for d in frame.list.draws.iter().filter(|d| pick(d.how)) {
            let Some(span) = self.spans.get(d.mesh.0 as usize) else { continue };
            let bodies = d.first..d.first + d.count;
            let own = &frame.list.bodies[bodies.start as usize..bodies.end as usize];
            let at = self.cut(d.mesh, view, own.iter().map(|b| span.stand(b)));
            each(false, &self.spans[at], bodies);
        }
    }

    /// The figures there are to see in `view`, each with its number and the cut that does for it.
    fn figures(&self, frame: &Frame, view: &View, mut each: impl FnMut(usize, &Loaded, &Cut)) {
        let Some(dolls) = &self.dolls else { return };
        for (i, f) in frame.dolls.iter().take(dolls::MOST).enumerate() {
            let Some(model) = dolls.models.get(f.model).and_then(Option::as_ref).filter(|_| view.sees(f.middle, f.radius)) else { continue };
            // As near as the nearest of it may be. They move: a cut does from a little closer
            // than it would for a thing at rest.
            let near = view.eye.map_or(f.middle, |eye| f.middle.move_towards(eye, f.radius * 0.35));
            let fine = STRAY / view.fineness(near.extend(f.size)).max(1e-6);
            if let Some(cut) = model.cut(fine * 2.4) {
                each(i, model, cut);
            }
        }
    }

    /// The coarsest cut of a mesh that does for bodies standing at `stands`.
    fn cut(&self, mesh: MeshId, view: &View, stands: impl Iterator<Item = Vec4>) -> usize {
        let mut at = mesh.0 as usize;
        if self.spans[at].coarser > 0 {
            let fine = STRAY / stands.map(|s| view.fineness(s)).fold(1e-6, f32::max);
            while self.spans[at].coarser > 0 && self.spans[at + 1].strays <= fine {
                at += 1;
            }
        }
        at
    }

    /// What the light, the mirror and the camera of a frame look at.
    fn views(&self, g: &Globals, mirror: &Globals, camera: &Camera, size: (u32, u32)) -> [View; 3] {
        let pixels = size.1 as f32 * 0.5 / camera.spread.max(1e-3);
        let lamp = Mat4::from_cols_array_2d(&g.light_vp).row(0).truncate().length();
        let flipped = Vec3::new(mirror.eye[0], mirror.eye[1], mirror.eye[2]);
        [
            // Its edges are soft, whatever throws it.
            View::new(&g.light_vp, None, lamp * SHADOW_SIDE as f32 * 0.25),
            View::new(&mirror.vp, Some(flipped), pixels * 0.5),
            View::new(&g.vp, Some(camera.eye), pixels),
        ]
    }

    /// The globals of a frame as its camera sees it and as the floor does.
    fn globals_of(&self, frame: &Frame, aspect: f32, size: (u32, u32)) -> (Globals, Globals) {
        let mut g = frame.globals;
        let cam = &frame.camera;
        let [r, u, f] = cam.axes();
        let four = |v: Vec3, w: f32| [v.x, v.y, v.z, w];
        g.vp = cam.matrix(aspect).to_cols_array_2d();
        g.eye = four(cam.eye, g.eye[3]);
        g.right = four(r * cam.spread * aspect, 0.0);
        g.up = four(u * cam.spread, 0.0);
        g.fwd = four(f, 0.0);
        g.screen = [size.0 as f32, size.1 as f32, 1.0 / size.0 as f32, 1.0 / size.1 as f32];
        if !self.detail().shadows {
            g.light[3] = 0.0;
        }
        let light = Vec3::new(g.light[0], g.light[1], g.light[2]);
        let side = light.cross(Vec3::Y).normalize_or(Vec3::X);
        let over = side.cross(light);
        let (s, c) = g.gobo[3].sin_cos();
        let scale = g.gobo[1].max(1e-3);
        g.gobo_x = four((side * c - over * s) / scale, 0.0);
        g.gobo_y = four((side * s + over * c) / scale, 0.0);
        // The world upside down through the floor, seen by the same camera.
        let y = g.ground[0];
        let flip = Mat4::from_translation(Vec3::Y * 2.0 * y) * Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
        let mut m = g;
        m.vp = (cam.matrix(aspect) * flip).to_cols_array_2d();
        m.eye[1] = 2.0 * y - cam.eye.y;
        m.fwd[1] = -f.y;
        m.fwd[3] = 1.0;
        (g, m)
    }

    /// Which passes a frame runs besides its picture: shadows and the mirror.
    fn passes(&self, frame: &Frame, g: &Globals) -> (bool, bool) {
        // Without the mirror a floor still has the sky in it.
        (g.light[3] > 0.001, frame.floor && g.ground[1] > 0.001 && self.detail().mirror)
    }

    /// How much a frame draws into the shadows, the mirror and the picture on a screen of
    /// this size.
    pub fn tally(&self, frame: &Frame, screen: (u32, u32)) -> [Tally; 3] {
        let size = picture_size(self.detail(), screen);
        let (g, m) = self.globals_of(frame, screen.0 as f32 / screen.1.max(1) as f32, size);
        let (shadows, mirrored) = self.passes(frame, &g);
        let views = self.views(&g, &m, &frame.camera, size);
        let mut out = [Tally::default(); 3];
        let picks: [(bool, Pick); 3] = [
            (shadows, |how| how.casts && !how.clear),
            (mirrored, |how| how.mirrored),
            (true, |_| true),
        ];
        for (pass, ((tally, view), (runs, pick))) in out.iter_mut().zip(&views).zip(picks).enumerate() {
            if runs {
                self.draws(frame, view, pick, |_, span, bodies| {
                    tally.draws += 1;
                    tally.bodies += bodies.len();
                    tally.triangles += span.count as usize / 3 * bodies.len();
                });
                // The picture has each figure twice, once for the line round it.
                let times = if pass == 2 { 2 } else { 1 };
                self.figures(frame, view, |_, _, cut| {
                    tally.draws += times;
                    tally.bodies += 1;
                    tally.triangles += cut.count as usize / 3 * times;
                });
            }
        }
        out
    }

    fn send_meshes(&mut self) {
        let (v, i) = (self.vertices.len(), self.indices.len());
        if self.sent == (v, i) {
            return;
        }
        let vs = std::mem::size_of::<Vertex>();
        if (v * vs) as u64 > self.vertex_buffer.size() {
            let size = ((v * vs) as u64).next_power_of_two();
            self.vertex_buffer = mesh_buffer(&self.device, size, wgpu::BufferUsages::VERTEX);
            self.sent.0 = 0;
        }
        if (i * 4) as u64 > self.index_buffer.size() {
            let size = ((i * 4) as u64).next_power_of_two();
            self.index_buffer = mesh_buffer(&self.device, size, wgpu::BufferUsages::INDEX);
            self.sent.1 = 0;
        }
        if self.sent.0 < v {
            self.queue.write_buffer(
                &self.vertex_buffer,
                (self.sent.0 * vs) as u64,
                bytemuck::cast_slice(&self.vertices[self.sent.0..]),
            );
        }
        if self.sent.1 < i {
            self.queue
                .write_buffer(&self.index_buffer, (self.sent.1 * 4) as u64, bytemuck::cast_slice(&self.indices[self.sent.1..]));
        }
        self.sent = (v, i);
    }

    /// Draws at step `step` of [`DETAILS`] from the next frame on.
    pub fn set_step(&mut self, step: usize) {
        self.step = step.min(DETAILS.len() - 1);
    }

    pub fn step(&self) -> usize {
        self.step
    }

    pub fn detail(&self) -> &'static Detail {
        &DETAILS[self.step]
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    fn make_targets(&mut self, screen: (u32, u32)) {
        let detail = self.detail();
        let samples = detail.samples;
        let fresh = |t: &Targets| t.screen == screen && t.step == self.step;
        if self.targets.as_ref().is_some_and(fresh) {
            return;
        }
        let size = picture_size(detail, screen);
        let device = &self.device;
        let half = |n: u32| ((size.0 >> n).max(1), (size.1 >> n).max(1));
        let color = (samples > 1).then(|| target(device, "stage picture, sampled", size, HDR, samples, false));
        let scene = target(device, "stage picture", size, HDR, 1, true);
        let depth = target(device, "stage depth", size, DEPTH, samples, false);
        let mirror = target(device, "stage mirror", half(1), HDR, 1, true);
        let mirror_depth = target(device, "stage mirror depth", half(1), DEPTH, 1, false);
        let mirror_soft = target(device, "stage mirror, soft", half(2), HDR, 1, true);
        let glows: Vec<_> = (1..=GLOWS as u32)
            .map(|n| target(device, "stage glow", half(n), HDR, 1, true))
            .collect();
        let lens = target(device, "stage lens", half(1), HDR, 1, true);
        let nothing = target(device, "nothing", (1, 1), HDR, 1, true);
        let group = |src: &wgpu::TextureView, glow: &wgpu::TextureView, lens: &wgpu::TextureView| self.post_group(src, glow, lens);
        let soft_group = group(&mirror, &nothing, &nothing);
        let scene_group = group(&scene, &nothing, &nothing);
        let down_groups = glows[..GLOWS - 1].iter().map(|g| group(g, &nothing, &nothing)).collect();
        let up_groups = glows[1..].iter().map(|g| group(g, &nothing, &nothing)).collect();
        let final_group = group(&scene, &glows[0], &lens);
        let mirrors = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage mirrors"),
            layout: &self.mirror_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&mirror),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&mirror_soft),
                },
            ],
        });
        self.targets = Some(Targets {
            screen,
            step: self.step,
            size,
            samples,
            color,
            scene,
            depth,
            mirror,
            mirror_depth,
            mirror_soft,
            glows,
            lens,
            soft_group,
            down_groups,
            up_groups,
            scene_group,
            final_group,
            mirrors,
        });
    }

    /// Fills `target` with one colour, linear.
    pub fn blank(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, c: [f32; 3]) {
        let c = if self.srgb_output {
            c
        } else {
            c.map(|v| if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 })
        };
        let color = wgpu::Color {
            r: c[0] as f64,
            g: c[1] as f64,
            b: c[2] as f64,
            a: 1.0,
        };
        drop(begin(encoder, "stage, empty", Some((target, None, Some(color))), None, None));
    }

    /// Records with `encoder` what draws `frame` into `target`, a view `screen` pixels in size.
    pub fn render(&mut self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, screen: (u32, u32), frame: &Frame, timer: Option<&crate::GpuTimer>) {
        self.make_targets(screen);
        self.send_meshes();
        let bodies = &frame.list.bodies;
        if bodies.len() > self.capacity {
            self.capacity = bodies.len().next_power_of_two();
            self.bodies = body_buffer(&self.device, self.capacity);
        }
        self.uploads.put(encoder, &self.bodies, 0, bytemuck::cast_slice(bodies));
        let ready = !frame.dolls.is_empty() && self.has_dolls(false);
        if let Some(dolls) = self.dolls.as_ref().filter(|_| ready) {
            for (i, f) in frame.dolls.iter().take(dolls::MOST).enumerate() {
                let Some(model) = dolls.models.get(f.model).and_then(Option::as_ref) else { continue };
                self.uploads.put(encoder, &dolls.pens.buffer, i as u64 * dolls::SLOT, bytemuck::bytes_of(&model.dressed(&f.doll)));
            }
        }
        let over = match frame.over {
            Some((picture, k)) => self.turn_over(screen, picture, k),
            None => {
                self.stills = None;
                1.0
            }
        };
        let Some(t) = &self.targets else { return };
        let detail = self.detail();
        let aspect = screen.0 as f32 / screen.1.max(1) as f32;
        let (g, m) = self.globals_of(frame, aspect, t.size);
        let (shadows, mirrored) = self.passes(frame, &g);
        let [lamp, floor, eye] = self.views(&g, &m, &frame.camera, t.size);
        self.uploads.put(encoder, &self.globals, 0, bytemuck::bytes_of(&g));
        if mirrored {
            self.uploads.put(encoder, &self.globals, SLOT, bytemuck::bytes_of(&m));
        }
        let mut post = frame.post;
        post.prev = frame.before.matrix(aspect).to_cols_array_2d();
        post.eye = g.eye;
        post.right = g.right;
        post.up = g.up;
        post.fwd = g.fwd;
        post.size = [t.size.0 as f32, t.size.1 as f32, screen.0 as f32, screen.1 as f32];
        post.misc[1] = f32::from(self.srgb_output);
        post.misc[2] = over;
        if detail.samples == 1 {
            post.lens[1] = 0.0;
        }
        let glows = post.bloom[1] > 0.0;
        let lens = post.lens[1] > 0.0;
        self.uploads.put(encoder, &self.post, 0, bytemuck::bytes_of(&post));
        self.uploads.seal(encoder);
        if self.world_group.is_none() {
            self.world_group = Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("stage world"),
                layout: &self.world_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.shadow_map),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.shadow_smp),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&self.pictures),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&self.random),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::Sampler(&self.random_smp),
                    },
                ],
            }));
        }
        let world = self.world_group.as_ref();
        let draw = |pass: &mut wgpu::RenderPass<'_>, view: &View, pick: Pick| {
            let mut bound = None;
            self.draws(frame, view, pick, |set, span, bodies| {
                if bound != Some(set) {
                    let own = frame.set.filter(|_| set).map_or(&self.bodies, |s| &s.buffer);
                    pass.set_vertex_buffer(1, own.slice(..));
                    bound = Some(set);
                }
                pass.draw_indexed(span.first..span.first + span.count, span.base, bodies);
            });
        };
        // Figures come after what is solid: each pipeline draws all of them. Their corners are
        // their own, so what comes after them has to have its own set again.
        let cast = self.dolls.as_ref().filter(|_| ready).map(|d| &d.pens);
        let act = |pass: &mut wgpu::RenderPass<'_>, view: &View, pipes: &[wgpu::RenderPipeline]| {
            for pipe in pipes {
                pass.set_pipeline(pipe);
                self.figures(frame, view, |i, model, cut| {
                    pass.set_bind_group(3, &model.group, &[(i as u64 * dolls::SLOT) as u32]);
                    pass.set_vertex_buffer(0, model.corners.slice(..));
                    pass.set_index_buffer(model.triangles.slice(..), wgpu::IndexFormat::Uint16);
                    pass.draw_indexed(cut.first..cut.first + cut.count, 0, 0..1);
                });
            }
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
        };
        if shadows {
            let mut pass = begin(encoder, "shadows", None, Some((&self.shadow_map, 1.0, true)), timer);
            pass.set_pipeline(&self.shadow_pipe);
            pass.set_bind_group(0, &self.globals_group, &[0]);
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            draw(&mut pass, &lamp, |how| how.casts && !how.clear);
            if let Some(dolls) = cast {
                act(&mut pass, &lamp, std::slice::from_ref(&dolls.dark));
            }
        }
        if mirrored {
            {
                let clear = Some(wgpu::Color::TRANSPARENT);
                let mut pass = begin(encoder, "mirror", Some((&t.mirror, None, clear)), Some((&t.mirror_depth, 0.0, false)), timer);
                pass.set_bind_group(0, &self.globals_group, &[SLOT as u32]);
                pass.set_bind_group(1, world, &[]);
                pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
                pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.coarse.solid);
                draw(&mut pass, &floor, |how| how.mirrored && !how.clear);
                if let Some(dolls) = cast {
                    act(&mut pass, &floor, &dolls.coarse[..1]);
                }
                pass.set_pipeline(&self.coarse.clear);
                draw(&mut pass, &floor, |how| how.mirrored && how.clear);
            }
            let mut pass = begin(encoder, "mirror", Some((&t.mirror_soft, None, None)), None, timer);
            pass.set_pipeline(&self.soft_pipe);
            pass.set_bind_group(0, &t.soft_group, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let pipes = if t.samples > 1 { &self.fine } else { &self.coarse };
            let (view, resolve) = match &t.color {
                Some(color) => (color, Some(&t.scene)),
                None => (&t.scene, None),
            };
            let clear = Some(wgpu::Color::BLACK);
            let mut pass = begin(encoder, "picture", Some((view, resolve, clear)), Some((&t.depth, 0.0, false)), timer);
            pass.set_bind_group(0, &self.globals_group, &[0]);
            pass.set_bind_group(1, world, &[]);
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_pipeline(&pipes.solid);
            draw(&mut pass, &eye, |how| !how.clear);
            if let Some(dolls) = cast {
                act(&mut pass, &eye, if t.samples > 1 { &dolls.fine } else { &dolls.coarse });
            }
            if frame.floor {
                pass.set_pipeline(&pipes.floor);
                pass.set_bind_group(2, &t.mirrors, &[]);
                pass.draw(0..6, 0..1);
            }
            // The sky goes last of what is solid, so only what shows of it is painted.
            pass.set_pipeline(&pipes.sky);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&pipes.clear);
            draw(&mut pass, &eye, |how| how.clear);
            if frame.dust > 0 {
                pass.set_pipeline(&pipes.dust);
                pass.draw(0..6, 0..frame.dust);
            }
        }
        if lens {
            let mut pass = begin(encoder, "lens", Some((&t.lens, None, None)), None, timer);
            pass.set_pipeline(&self.lens_pipe);
            pass.set_bind_group(0, &t.scene_group, &[]);
            pass.draw(0..3, 0..1);
        }
        if glows {
            for n in 0..GLOWS {
                let mut pass = begin(encoder, "glow", Some((&t.glows[n], None, None)), None, timer);
                let (pipe, group) = if n == 0 {
                    (&self.bright_pipe, &t.scene_group)
                } else {
                    (&self.down_pipe, &t.down_groups[n - 1])
                };
                pass.set_pipeline(pipe);
                pass.set_bind_group(0, group, &[]);
                pass.draw(0..3, 0..1);
            }
            for n in (0..GLOWS - 1).rev() {
                let mut pass = begin_over(encoder, "glow", &t.glows[n], timer);
                pass.set_pipeline(&self.up_pipe);
                pass.set_bind_group(0, &t.up_groups[n], &[]);
                pass.draw(0..3, 0..1);
            }
        }
        let onto = match (&self.stills, frame.over) {
            (Some(s), Some(_)) => &s.views[s.on],
            _ => target,
        };
        {
            let mut pass = begin(encoder, "film", Some((onto, None, None)), None, timer);
            pass.set_pipeline(&self.final_pipe);
            pass.set_bind_group(0, &t.final_group, &[]);
            pass.draw(0..3, 0..1);
        }
        if let (Some(s), Some(_)) = (&self.stills, frame.over) {
            let mut pass = begin(encoder, "over", Some((target, None, None)), None, timer);
            pass.set_pipeline(&self.over_pipe);
            pass.set_bind_group(0, &s.groups[s.on], &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Gets the picture before out of the way when `picture` is another one. Returns how far
    /// it has taken over, all the way where there is none before it.
    fn turn_over(&mut self, screen: (u32, u32), picture: u32, k: f32) -> f32 {
        if self.stills.as_ref().is_none_or(|s| s.screen != screen) {
            let views = ["stage still", "stage still before"].map(|label| target(&self.device, label, screen, self.format, 1, true));
            let nothing = target(&self.device, "nothing", (1, 1), HDR, 1, true);
            let groups = [0, 1].map(|on| self.post_group(&views[on], &views[1 - on], &nothing));
            self.stills = Some(Stills { screen, views, groups, on: 0, shown: None, before: false });
        }
        let Some(s) = &mut self.stills else { return 1.0 };
        if s.shown != Some(picture) {
            s.before = s.shown.is_some();
            s.on = 1 - s.on;
            s.shown = Some(picture);
        }
        if s.before {
            k
        } else {
            1.0
        }
    }

    /// What a pass over the whole picture reads.
    fn post_group(&self, src: &wgpu::TextureView, glow: &wgpu::TextureView, lens: &wgpu::TextureView) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage post"),
            layout: &self.post_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.post.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(src),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(glow),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(lens),
                },
            ],
        })
    }
}

/// Which bodies a pass draws.
type Pick = fn(How) -> bool;

/// How large the picture is drawn for a screen of this size.
fn picture_size(detail: &Detail, screen: (u32, u32)) -> (u32, u32) {
    let area = (screen.0 * screen.1).max(1) as f32;
    let k = (detail.pixels / area).sqrt().min(1.0);
    let side = |n: u32| ((n as f32 * k).round() as u32).max(2);
    (side(screen.0), side(screen.1))
}

type Onto<'a> = (&'a wgpu::TextureView, Option<&'a wgpu::TextureView>, Option<wgpu::Color>);

/// A pass onto a picture (with where it resolves to and what it is cleared to), with a depth
/// buffer (cleared to a number, and kept or not).
fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    label: &'static str,
    onto: Option<Onto>,
    depth: Option<(&wgpu::TextureView, f32, bool)>,
    timer: Option<&crate::GpuTimer>,
) -> wgpu::RenderPass<'e> {
    let color = onto.map(|(view, resolve_target, clear)| wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target,
        ops: wgpu::Operations {
            load: wgpu::LoadOp::Clear(clear.unwrap_or(wgpu::Color::BLACK)),
            // Samples that have been resolved are not needed again.
            store: if resolve_target.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
        },
    });
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: if color.is_some() { std::slice::from_ref(&color) } else { &[] },
        depth_stencil_attachment: depth.map(|(view, clear, keep)| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(clear),
                store: if keep { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard },
            }),
            stencil_ops: None,
        }),
        timestamp_writes: timer.and_then(|t| t.pass(label)),
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// A pass onto a picture as it is.
fn begin_over<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    label: &'static str,
    view: &wgpu::TextureView,
    timer: Option<&crate::GpuTimer>,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: timer.and_then(|t| t.pass(label)),
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

fn target(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
    samples: u32,
    read: bool,
) -> wgpu::TextureView {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    if read {
        usage |= wgpu::TextureUsages::TEXTURE_BINDING;
    }
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn mesh_buffer(device: &wgpu::Device, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("stage meshes"),
        size,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn body_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("stage bodies"),
        size: (count.max(1) * std::mem::size_of::<Body>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::naga;

    fn checked(source: &str) -> (naga::Module, naga::valid::ModuleInfo) {
        let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|err| panic!("{}", err.emit_to_string(source)));
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|err| panic!("{}", err.emit_to_string(source)));
        (module, info)
    }

    /// The shaders compile, and their structs are laid out as the ones here.
    #[test]
    fn shaders_compile_and_match() {
        for (source, name, size) in [
            (include_str!("../shaders/space.wgsl"), "Globals", std::mem::size_of::<Globals>()),
            (include_str!("../shaders/post.wgsl"), "Post", std::mem::size_of::<Post>()),
        ] {
            let (module, _) = checked(source);
            let (_, ty) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some(name)).unwrap();
            let naga::TypeInner::Struct { span, .. } = ty.inner else { panic!("{name} is no struct") };
            assert_eq!(span as usize, size, "{name}");
        }
        assert!(std::mem::size_of::<Globals>() as u64 <= SLOT);
        assert_eq!(std::mem::size_of::<Body>(), 8 * 16);
        assert_eq!(std::mem::size_of::<Vertex>(), 24);
    }

    /// Whether anything in here can leave the function or the pixel early.
    fn leaves(block: &naga::Block) -> bool {
        use naga::Statement as S;
        block.iter().any(|s| match s {
            S::Kill | S::Return { .. } => true,
            S::Block(b) => leaves(b),
            S::If { accept, reject, .. } => leaves(accept) || leaves(reject),
            S::Switch { cases, .. } => cases.iter().any(|c| leaves(&c.body)),
            S::Loop { body, continuing, .. } => leaves(body) || leaves(continuing),
            _ => false,
        })
    }

    /// The compiler on Windows works a branch out for every pixel when a gradient is taken in
    /// it, so that a plain wall pays for the bricks of another. They are all taken first.
    #[test]
    fn gradients_are_taken_before_any_branch() {
        fn walk(f: &naga::Function, block: &naga::Block, mut free: bool, what: &str) {
            use naga::{Expression as E, SampleLevel as L, Statement as S};
            for s in block.iter() {
                match s {
                    S::Emit(range) => {
                        for e in range.clone() {
                            let gradient = matches!(f.expressions[e], E::Derivative { .. } | E::ImageSample { level: L::Auto | L::Bias(_), .. });
                            assert!(free || !gradient, "{what}: a gradient inside a branch or after one that leaves");
                        }
                    }
                    S::Block(b) => walk(f, b, free, what),
                    S::If { accept, reject, .. } => [accept, reject].into_iter().for_each(|b| walk(f, b, false, what)),
                    S::Switch { cases, .. } => cases.iter().for_each(|c| walk(f, &c.body, false, what)),
                    S::Loop { body, continuing, .. } => [body, continuing].into_iter().for_each(|b| walk(f, b, false, what)),
                    _ => {}
                }
                free &= !matches!(s, S::If { .. } | S::Switch { .. } | S::Loop { .. }) || !leaves(&naga::Block::from_vec(vec![s.clone()]));
            }
        }
        for source in [include_str!("../shaders/space.wgsl"), include_str!("../shaders/post.wgsl")] {
            let (module, _) = checked(source);
            for e in &module.entry_points {
                walk(&e.function, &e.function.body, true, &e.name);
            }
            // Whoever calls the others may do so from a branch.
            for (_, f) in module.functions.iter() {
                walk(f, &f.body, false, f.name.as_deref().unwrap_or("?"));
            }
        }
    }

    fn span_of(mesh: &Mesh) -> Span {
        let (lo, hi) = mesh.bounds();
        let middle = (lo + hi) * 0.5;
        Span {
            first: 0,
            count: 0,
            base: 0,
            middle,
            radius: mesh.vertices.iter().map(|v| Vec3::from(v.pos).distance(middle)).fold(0.0, f32::max),
            coarser: 0,
            strays: 0.0,
        }
    }

    /// Bodies are passed over by the ball they are said to stay in, so they have to: with every
    /// motion `place` in `space.wgsl` knows, at its widest.
    #[test]
    fn bodies_stay_in_their_ball_however_they_move() {
        let mut mesh = super::super::mesh::cube();
        // Not about its own middle, as a cone or a lamp is.
        for v in &mut mesh.vertices {
            v.pos[1] -= 0.5;
        }
        let span = span_of(&mesh);
        let turn = glam::Quat::from_euler(glam::EulerRot::YXZ, 0.7, 0.4, -0.3);
        for size in [Vec3::ONE, Vec3::new(0.2, 9.0, 0.3), Vec3::splat(0.05), Vec3::new(6.0, 0.5, 4.0)] {
            let place = Mat4::from_scale_rotation_translation(size, turn, Vec3::new(3.0, -1.0, 8.0));
            for kind in 0..=10 {
                for much in [0.0, 0.2, 1.0, 1.6] {
                    let mut body = Body::new(place);
                    body.act = [kind as f32, 0.0, much, 1.0];
                    let (middle, radius) = span.ball(&body);
                    for step in 0..24 {
                        // How far through its motion, and the most the beat makes of it.
                        let k = step as f32 / 23.0 * 2.0 - 1.0;
                        for v in &mesh.vertices {
                            let mut p = Vec3::from(v.pos);
                            let mut shift = 0.0;
                            match kind {
                                1 => shift = much * k.abs(),
                                2 => p *= 1.0 + much * k.abs(),
                                3 => p.y = (p.y + 0.5) * (1.0 - much + much * 2.0 * k.abs()) - 0.5,
                                4 => p = glam::Quat::from_rotation_y(k * 3.2) * p,
                                5 | 8 => p = glam::Quat::from_rotation_z(k * 3.2) * p,
                                6 => shift = much * k,
                                7 | 10 => p.z += much * k.abs(),
                                9 => p = glam::Quat::from_rotation_x(k * much * 0.6) * glam::Quat::from_rotation_z(k * much) * p,
                                _ => {}
                            }
                            let at = place.transform_point3(p) + Vec3::Y * shift;
                            assert!(at.distance(middle) <= radius * 1.0001, "kind {kind}, much {much}, size {size}: {} out of {radius}", at.distance(middle));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn what_a_view_sees_is_what_its_camera_shows() {
        let cam = Camera { eye: Vec3::new(1.0, 2.0, 8.0), yaw: 0.4, pitch: -0.2, roll: 0.1, spread: 0.5 };
        let view = View::new(&cam.matrix(1.6).to_cols_array_2d(), Some(cam.eye), 1000.0);
        let mut seen = 0;
        for i in 0..4000 {
            let r = |n: u32| ((i as u32).wrapping_mul(2_654_435_761).wrapping_add(n.wrapping_mul(0x9e37_79b9)) >> 7) as f32 / (1u32 << 25) as f32;
            let p = Vec3::new(r(1) - 0.5, r(2) - 0.5, r(3) - 0.5) * 60.0;
            let c = cam.matrix(1.6) * p.extend(1.0);
            let shown = c.w > NEAR && c.x.abs() <= c.w && c.y.abs() <= c.w;
            seen += usize::from(shown);
            assert!(!shown || view.sees(p, 0.0), "{p} is in the picture and passed over");
            // A point well out of it is not worth drawing.
            let out = c.w < -1.0 || c.x.abs() > c.w.abs() * 1.2 + 1.0 || c.y.abs() > c.w.abs() * 1.2 + 1.0;
            assert!(!out || !view.sees(p, 0.0), "{p} is far out of the picture and drawn");
        }
        assert!(seen > 100, "only {seen} points were in the picture");
    }

    /// Nothing is lost when a set is sorted into bunches, and each keeps to its own place.
    #[test]
    fn a_set_is_gathered_into_close_bunches() {
        let mut bodies: Vec<Body> = (0..1003u32)
            .map(|i| {
                let r = |n: u32| (i.wrapping_mul(2_654_435_761).wrapping_add(n.wrapping_mul(0x9e37_79b9)) >> 7) as f32 / (1u32 << 25) as f32;
                let mut b = Body::new(Mat4::from_translation(Vec3::new(r(1), 0.02 * r(2), r(3)) * 100.0));
                b.fx[3] = i as f32;
                b
            })
            .collect();
        gather(&mut bodies);
        let mut names: Vec<u32> = bodies.iter().map(|b| b.fx[3] as u32).collect();
        names.sort_unstable();
        assert!(names.iter().copied().eq(0..1003));
        let reach: Vec<f32> = bodies
            .chunks(TOGETHER)
            .map(|few| few.iter().map(|b| b.at().distance(few[0].at())).fold(0.0, f32::max))
            .collect();
        let mean = reach.iter().sum::<f32>() / reach.len() as f32;
        assert!(mean < 16.0, "a bunch reaches {mean:.1} of 100 on average");
    }

    #[test]
    fn the_camera_puts_what_it_looks_at_in_the_middle() {
        let cam = Camera { eye: Vec3::new(1.0, 2.0, 8.0), yaw: 0.4, pitch: -0.2, roll: 0.1, spread: 0.5 };
        let [r, u, f] = cam.axes();
        assert!((r.cross(u) + f).length() < 1e-5, "axes are not right-handed");
        let p = cam.eye + f * 5.0;
        let (x, y, z) = cam.project(p, 1.6);
        assert!(x.abs() < 1e-5 && y.abs() < 1e-5 && (z - 5.0).abs() < 1e-4);
        let c = cam.matrix(1.6) * p.extend(1.0);
        assert!((c.x / c.w).abs() < 1e-5 && (c.w - 5.0).abs() < 1e-4 && (c.z / c.w - NEAR / 5.0).abs() < 1e-5);
        // To the right of it lands on the right, above it above.
        let (x, y, _) = cam.project(p + r + u, 1.6);
        assert!(x > 0.0 && y > 0.0);
        let c = cam.matrix(1.6) * (p + r + u).extend(1.0);
        assert!((c.x / c.w - x).abs() < 1e-5 && (c.y / c.w - y).abs() < 1e-5);
    }

    #[test]
    fn bodies_draw_by_mesh_with_light_last_and_in_order() {
        let mut list = List::default();
        let body = |x: f32| Body::new(Mat4::from_translation(Vec3::X * x));
        list.push(MeshId(2), How::CLEAR, body(9.0));
        list.push(MeshId(1), How::SOLID, body(1.0));
        list.push(MeshId(0), How::SOLID, body(2.0));
        list.push(MeshId(1), How::SOLID, body(3.0));
        list.push(MeshId(0), How::CLEAR, body(8.0));
        list.seal();
        let at: Vec<f32> = list.bodies.iter().map(|b| b.at().x).collect();
        assert_eq!(at, [2.0, 1.0, 3.0, 9.0, 8.0]);
        assert_eq!(list.draws.len(), 4);
        assert_eq!(list.draws[1].count, 2);
    }
}

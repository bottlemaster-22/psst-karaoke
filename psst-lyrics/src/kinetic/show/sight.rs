//! Whether what is sung can be read. For a frame the show has laid out: how much of each word
//! is in the picture, with nothing in front of it, and how large it is. For tests and for
//! whoever tunes the staging; nothing of this runs while a song plays.

use std::collections::HashMap;

use glam::{Mat4, Vec3, Vec4};

use super::{
    encoded,
    kit::Kit,
    motion::smooth,
    staging::{small_word, Staging},
    station::{Piece, Station},
    world::{mix, mul, Tones},
    Show,
};
use crate::{
    kinetic::{film::Film, palette},
    space::{Body, Camera, Engine, List, MeshId, Stuff},
    text::TextEngine,
};

/// Something solid, near enough for judging a line by: a box, or an upright drum.
struct Lump {
    back: Mat4,
    lo: Vec3,
    hi: Vec3,
    round: bool,
    middle: Vec3,
    radius: f32,
    on: f32,
    off: f32,
    /// Which piece it is, or none.
    piece: usize,
}

impl Lump {
    fn new(m: Mat4, lo: Vec3, hi: Vec3) -> Self {
        let half = (hi - lo) * 0.5;
        Self {
            back: m.inverse(),
            lo,
            hi,
            round: false,
            middle: m.transform_point3((lo + hi) * 0.5),
            radius: (m.x_axis.truncate() * half.x).length() + (m.y_axis.truncate() * half.y).length() + (m.z_axis.truncate() * half.z).length(),
            on: f32::MIN,
            off: f32::MAX,
            piece: usize::MAX,
        }
    }

    /// The solids of one of the kit's meshes, when it hides anything.
    fn of(kit: &Kit, mesh: MeshId, m: Mat4) -> Option<Self> {
        if [kit.pipe, kit.arch, kit.gothic, kit.hoop, kit.donut, kit.frame, kit.ray, kit.frond].contains(&mesh) || kit.gates.has(mesh) || m.determinant().abs() < 1e-9 {
            return None;
        }
        if let Some((lo, hi)) = kit.crew.and_then(|c| c.bounds(mesh)) {
            return Some(Self::new(m, lo, hi));
        }
        let half = Vec3::new(0.5, 0.5, if mesh == kit.quad { 0.01 } else { 0.5 });
        let mut lump = Self::new(m, -half, half);
        lump.round = [kit.drum, kit.ball, kit.puff, kit.cone].contains(&mesh);
        Some(lump)
    }

    /// Whether it stands between `eye` and `at`.
    fn hides(&self, eye: Vec3, at: Vec3) -> bool {
        let d = at - eye;
        let k = ((self.middle - eye).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
        (eye + d * k).distance_squared(self.middle) <= self.radius * self.radius && self.meets(eye, d, [0.0, 0.985])
    }

    /// Whether the way on from `eye` along `d` goes through it, between two shares of `d`.
    fn meets(&self, eye: Vec3, d: Vec3, [mut near, mut far]: [f32; 2]) -> bool {
        let (a, w) = (self.back.transform_point3(eye), self.back.transform_vector3(d));
        for i in 0..3 {
            if w[i].abs() < 1e-9 {
                if a[i] < self.lo[i] || a[i] > self.hi[i] {
                    return false;
                }
                continue;
            }
            let (p, q) = ((self.lo[i] - a[i]) / w[i], (self.hi[i] - a[i]) / w[i]);
            near = near.max(p.min(q));
            far = far.min(p.max(q));
        }
        if near > far {
            return false;
        }
        if !self.round {
            return true;
        }
        // Through the drum itself, not only the box round it.
        let (ax, az, wx, wz) = (a.x, a.z, w.x, w.z);
        let len = wx * wx + wz * wz;
        let k = if len > 1e-9 { (-(ax * wx + az * wz) / len).clamp(near, far) } else { near };
        (ax + wx * k).hypot(az + wz * k) < 0.5
    }
}

/// The place of a point of a word, `x` and `y` of the way from its middle to its edges.
pub(super) fn point(p: &Piece, x: f32, y: f32, z: f32) -> Vec3 {
    let (w, h) = (p.word.width() * p.size * 0.5, p.word.height() * p.size * 0.5);
    let (x, y) = (x * w, y * h);
    let local = if p.bend != 0.0 {
        let r = 1.0 / p.bend;
        let a = x / r;
        Vec3::new((r + z) * a.sin(), y, (r + z) * a.cos() - r)
    } else {
        Vec3::new(x, y, z)
    };
    p.place.transform_point3(local)
}

/// The points of a word its reader needs.
const POINTS: [[f32; 2]; 9] = [[-0.86, -0.5], [-0.86, 0.5], [-0.45, 0.0], [0.0, -0.5], [0.0, 0.5], [0.45, 0.0], [0.86, -0.5], [0.86, 0.5], [0.2, 0.0]];

/// All that is solid of a line, in the line's own frame.
pub(super) struct Solids(Vec<Lump>);

impl Solids {
    pub fn of(st: &Station, kit: &Kit) -> Self {
        Self(lumps(st, kit))
    }

    /// Whether something stands between `eye` and `at` at song time `t`.
    pub fn between(&self, t: f32, eye: Vec3, at: Vec3) -> bool {
        self.0.iter().any(|l| t >= l.on && t < l.off && l.hides(eye, at))
    }
}

fn lumps(st: &Station, kit: &Kit) -> Vec<Lump> {
    let mut out = Vec::new();
    for p in &st.props {
        if p.how.clear {
            continue;
        }
        if let Some(mut l) = Lump::of(kit, p.mesh, p.place) {
            (l.on, l.off) = (p.on, p.off);
            out.push(l);
        }
    }
    for (i, p) in st.pieces.iter().enumerate().filter(|(_, p)| p.ghost == 0.0) {
        let (w, h) = (p.word.width() * p.size * 0.5, p.word.height() * p.size * 0.5);
        let mut add = |m: Mat4, half: f32| {
            let mut l = Lump::new(m, Vec3::new(-half, -h * 0.94, -p.deep), Vec3::new(half, h * 0.94, 0.0));
            (l.on, l.off, l.piece) = (p.sung - 0.03, p.off, i);
            out.push(l);
        };
        if p.bend == 0.0 {
            add(p.place, w * 0.98);
            continue;
        }
        let n = 5;
        for k in 0..n {
            let x = ((k as f32 + 0.5) / n as f32 * 2.0 - 1.0) * w;
            let r = 1.0 / p.bend;
            let turn = glam::Quat::from_rotation_y(x / r);
            let at = Vec3::new(r * (x / r).sin(), 0.0, r * (x / r).cos() - r);
            add(p.place * Mat4::from_rotation_translation(turn, at), w / n as f32);
        }
    }
    out
}

/// How well a line can be read from where its camera is as each word is sung: near 1 when
/// every one is in the picture, uncovered, facing the reader and large enough.
pub(super) fn judge(st: &Station, kit: &Kit, aspect: f32, until: f32) -> f32 {
    let lumps = lumps(st, kit);
    let (mut sum, mut least, mut n) = (0.0f32, 1.0f32, 0);
    for (i, p) in st.pieces.iter().enumerate() {
        if p.of == usize::MAX || p.life.is_some() {
            continue;
        }
        let (mut own, mut moments) = (0.0, 0);
        for d in [0.1, 0.28, 0.46] {
            let t = p.sung + d;
            if moments > 0 && (t > until - 0.05 || t >= st.until(p) - 0.02) {
                break;
            }
            moments += 1;
            let camera = st.pose(t, aspect).camera();
            let Some(m) = st.carry(t, aspect).of(p.level) else { continue };
            let still = st.levels.is_empty();
            let mut seen = 0;
            for [x, y] in POINTS {
                let at = m.transform_point3(point(p, x, y, 0.0));
                let (px, py, z) = camera.project(at, aspect);
                if z <= 0.1 || px.abs() > 0.985 || py.abs() > 0.985 {
                    continue;
                }
                // The letters of a dive stand clear of each other.
                if !still || !lumps.iter().any(|l| l.piece != i && t >= l.on && t < l.off && l.hides(camera.eye, at)) {
                    seen += 1;
                }
            }
            let to = (camera.eye - m.transform_point3(p.middle())).normalize_or_zero();
            let square = if p.bend != 0.0 { 1.0 } else { (m * p.place).transform_vector3(Vec3::Z).normalize_or_zero().dot(to) };
            let [a, b] = [-1.0, 1.0].map(|y| camera.project(m.transform_point3(point(p, 0.0, y, 0.0)), aspect));
            let high = ((b.0 - a.0) * aspect).hypot(b.1 - a.1) * 0.5;
            let large = smooth((high - 0.022) / 0.026);
            own += seen as f32 / POINTS.len() as f32 * large * smooth((square - 0.12) / 0.3);
        }
        let own = own / moments.max(1) as f32;
        sum += own;
        least = least.min(own);
        n += 1;
    }
    if n == 0 {
        return 1.0;
    }
    0.65 * sum / n as f32 + 0.35 * least
}

/// The way from the camera to a word as it is sung.
pub(super) struct Way {
    eye: Vec3,
    /// To its middle, and how much room it takes there.
    to: Vec3,
    r: f32,
    station: usize,
    piece: usize,
    spin: Mat4,
}

impl Way {
    pub fn all(stations: &[Station], aspect: f32) -> Vec<Self> {
        let mut out = Vec::new();
        for (station, st) in stations.iter().enumerate() {
            // The cards at either end are read as well, though nobody sings them.
            let card = matches!(st.staging, Staging::Title | Staging::Outro);
            for (piece, p) in st.pieces.iter().enumerate() {
                if p.of == usize::MAX && p.life.is_none() && p.plate.is_none() && !card {
                    continue;
                }
                let last = (p.sung + 0.5).min(st.end - 0.02).max(p.sung + 0.05);
                for t in [p.sung + 0.05, last] {
                    let spin = st.carry(t, aspect).of(p.level).unwrap_or(Mat4::IDENTITY);
                    out.push(Self { eye: st.pose(t, aspect).camera().eye, to: spin.transform_point3(p.middle()), r: p.radius(), station, piece, spin });
                }
            }
        }
        out
    }

    /// Whether a ball is seen behind the word, near enough.
    fn ends_at(&self, middle: Vec3, r: f32) -> bool {
        let d = self.to - self.eye;
        let k = (middle - self.eye).dot(d) / d.length_squared().max(1e-6);
        k > 1.0 && (self.eye + d * k).distance(middle) < r + self.r * k
    }

    /// The colours of the words that a ball is seen behind.
    pub fn over(ways: &[Self], stations: &[Station], middle: Vec3, r: f32) -> Vec<[f32; 3]> {
        ways.iter().filter(|w| w.ends_at(middle, r)).map(|w| stations[w.station].pieces[w.piece].finish.face).collect()
    }
}

/// Whoever sings, as the camera sees them at one moment: what of them is to be free.
pub struct Guest {
    eye: Vec3,
    at: [Vec3; 9],
    /// A ball round all of that.
    middle: Vec3,
    r: f32,
}

impl Guest {
    pub fn new(eye: Vec3, at: [Vec3; 9]) -> Self {
        let middle = at.iter().sum::<Vec3>() / at.len() as f32;
        Self { eye, at, middle, r: at.iter().map(|p| p.distance(middle)).fold(0.0, f32::max) }
    }

    /// Whether something stands before any of it.
    fn behind(&self, lump: &Lump) -> bool {
        // Most of what a place is made of is nowhere near the way there.
        let d = self.middle - self.eye;
        let k = ((lump.middle - self.eye).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
        (self.eye + d * k).distance_squared(lump.middle) <= (lump.radius + self.r).powi(2) && self.at.iter().any(|at| lump.hides(self.eye, *at))
    }
}

/// How far apart two colours look, by their brightness more than by their hue.
pub(super) fn gap(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (a, b) = (palette::oklab(encoded(a)), palette::oklab(encoded(b)));
    (a[0] - b[0]).hypot(0.7 * (a[1] - b[1]).hypot(a[2] - b[2]))
}

/// How far off a word's colour whatever is behind it has to be.
const APART: f32 = 0.24;

/// The colour for something that is seen behind words of the colours `words`: its own where
/// they stand out from it, else another of the loud ones, else nearly the ground's.
pub(super) fn behind(c: [f32; 3], words: &[[f32; 3]], t: &Tones) -> [f32; 3] {
    let least = |c: [f32; 3]| words.iter().map(|w| gap(*w, c)).fold(f32::MAX, f32::min);
    if least(c) >= APART {
        return c;
    }
    let loud = [t.deco, t.pop, t.pop2].into_iter().filter(|o| gap(*o, t.ground) > 0.09);
    let best = loud.map(|o| (least(o), o)).filter(|o| o.0 >= APART * 1.2).max_by(|a, b| a.0.total_cmp(&b.0));
    best.map(|o| o.1).unwrap_or_else(|| [0.7, 0.82, 0.92].map(|k| mix(t.deco, t.ground, k)).into_iter().find(|o| least(*o) >= APART).unwrap_or(t.ground))
}

/// Gives what stands behind the words of a place of plain colours a colour that they stand
/// out from. What is in one of `wholes` has its colours already.
pub(super) fn stand_out(list: &mut List, stations: &[Station], ways: &[Way], wholes: &[(Vec3, f32)]) -> usize {
    let plain = [Stuff::Matte, Stuff::Gloss, Stuff::Metal, Stuff::Stone, Stuff::Paper].map(|s| s as u32);
    let two = [Stuff::Stripes, Stuff::Checks].map(|s| s as u32);
    let mut changed = 0;
    let mut words: Vec<[f32; 3]> = Vec::new();
    for (_, how, body) in list.bodies_mut() {
        let stuff = body.mat[0] as u32;
        if how.clear || !plain.contains(&stuff) && !two.contains(&stuff) || wholes.iter().any(|(m, r)| m.distance(body.at()) < *r) {
            continue;
        }
        let lump = Lump::new(matrix(body), Vec3::splat(-0.5), Vec3::splat(0.5));
        words.clear();
        let mut near = None;
        for w in ways.iter().filter(|w| w.ends_at(lump.middle, lump.radius)) {
            let p = &stations[w.station].pieces[w.piece];
            // Right beside its letters counts as well.
            let round = POINTS.iter().flat_map(|[x, y]| [[*x, *y], [x * 1.25, y * 2.2]]);
            if p.plate.is_none() && round.into_iter().any(|[x, y]| lump.meets(w.eye, w.spin.transform_point3(point(p, x, y, 0.0)) - w.eye, [1.0, 1e3])) {
                words.push(p.finish.face);
                near.get_or_insert(w.station);
            }
        }
        let Some(near) = near else { continue };
        let tones = &stations[near].tones;
        let fresh = |c: &mut [f32; 4]| {
            let was = [c[0], c[1], c[2]];
            let now = behind(was, &words, tones);
            c[..3].copy_from_slice(&now);
            now != was
        };
        if fresh(&mut body.color) {
            changed += 1;
            if !two.contains(&stuff) {
                for i in 0..3 {
                    body.side[i] = body.color[i] * 0.72;
                }
            }
        }
        if two.contains(&stuff) {
            changed += usize::from(fresh(&mut body.side));
        }
    }
    changed
}

/// Whether the rim of something with a hole through it, in its own frame, is seen behind a
/// word: not when the whole word is seen through the hole, `hole` wide either way.
fn rimmed(back: &Mat4, w: &Way, p: &Piece, hole: f32) -> bool {
    let a = back.transform_point3(w.eye);
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for [x, y] in [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]] {
        let d = back.transform_vector3(w.spin.transform_point3(point(p, x, y, 0.0)) - w.eye);
        let t = -a.z / d.z;
        // In front of the word, or behind the camera.
        if t.is_nan() || t <= 1.0 {
            return false;
        }
        lo = lo.min(a + d * t);
        hi = hi.max(a + d * t);
    }
    let over = lo.x < 0.5 && lo.y < 0.5 && hi.x > -0.5 && hi.y > -0.5;
    over && [lo.x, lo.y, hi.x, hi.y].iter().any(|v| v.abs() > hole)
}

/// Turns down lamps and lit screens that are seen right behind words, until the words stand
/// out from them.
pub(super) fn dim(list: &mut List, stations: &[Station], ways: &[Way], kit: &Kit) -> usize {
    let mut turned = 0;
    for (mesh, how, body) in list.bodies_mut() {
        let screen = body.mat[0] as u32 == Stuff::Screen as u32;
        // Words are seen through a gate.
        if how.clear || !screen && body.mat[3] < 0.4 || kit.gates.has(mesh) {
            continue;
        }
        let own = [body.color[0], body.color[1], body.color[2]];
        // Whatever is shown on a screen, some of it is bright.
        let shown = |k: f32| if screen { mul(mix([0.8; 3], own, 0.5 * body.color[3]), k * (0.7 + body.mat[3])) } else { mul(own, k * body.mat[3]) }.map(|c| c.min(1.0));
        let lump = Lump::new(matrix(body), Vec3::splat(-0.5), Vec3::splat(0.5));
        let hole = match mesh {
            m if m == kit.frame => Some(0.45),
            m if [kit.hoop, kit.donut].contains(&m) || kit.rings.contains(&m) => Some(0.3),
            _ => None,
        };
        let mut least = 1.0f32;
        for w in ways.iter().filter(|w| w.ends_at(lump.middle, lump.radius)) {
            let p = &stations[w.station].pieces[w.piece];
            let behind = p.plate.is_none()
                && match hole {
                    Some(hole) => rimmed(&lump.back, w, p, hole),
                    None => POINTS.iter().any(|[x, y]| lump.meets(w.eye, w.spin.transform_point3(point(p, *x, *y, 0.0)) - w.eye, [1.0, 1e3])),
                };
            if behind {
                // Little by little. The thin rims that a whole place is made of keep more of
                // their colour than a wall of light does.
                let (apart, down): (f32, &[f32]) = if hole.is_some() { (0.26, &[1.0, 0.8, 0.65, 0.55]) } else { (0.34, &[1.0, 0.8, 0.62, 0.48, 0.36, 0.27, 0.2]) };
                least = least.min(down.iter().copied().find(|k| gap(p.finish.face, shown(*k)) >= apart).unwrap_or(down[down.len() - 1]));
            }
        }
        if least < 1.0 {
            turned += 1;
            if screen {
                body.mat[1] = least - 1.0;
            } else {
                body.mat[3] *= least;
            }
        }
    }
    turned
}

/// The edges of a word, which nothing may lie over either, and what may hang down before it.
const EDGES: [[f32; 2]; 11] = [
    [-1.0, 0.0],
    [1.0, 0.0],
    [-0.98, -0.8],
    [-0.98, 0.8],
    [0.98, -0.8],
    [0.98, 0.8],
    [-0.66, 0.96],
    [-0.33, 0.96],
    [0.0, 0.96],
    [0.33, 0.96],
    [0.66, 0.96],
];

/// Takes away what stands between the camera and a word as it is sung, or whoever sings it, and
/// what hangs on it. Of `wholes`, each a ball with one thing in it, all goes when a part of it does.
pub(super) fn clear_view(list: &mut List, stations: &[Station], ways: &[Way], guests: &[Guest], kit: &Kit, wholes: &[(Vec3, f32)]) -> usize {
    let mut gone: Vec<Lump> = Vec::new();
    let mut broken = vec![false; wholes.len()];
    let inside = |at: Vec3| wholes.iter().position(|(m, r)| m.distance(at) < *r);
    list.retain(|mesh, how, body| {
        if how.clear {
            return true;
        }
        let m = matrix(body);
        let Some(lump) = Lump::of(kit, mesh, m) else { return true };
        // The walls and the ground stay.
        if lump.radius > 14.0 {
            return true;
        }
        let blocks = ways.iter().any(|w| {
            let d = w.to - w.eye;
            let k = ((lump.middle - w.eye).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
            if (w.eye + d * k).distance(lump.middle) > lump.radius + w.r * k + 0.1 {
                return false;
            }
            let p = &stations[w.station].pieces[w.piece];
            POINTS.iter().chain(&EDGES).any(|[x, y]| lump.hides(w.eye, w.spin.transform_point3(point(p, *x, *y, 0.0))))
        }) || guests.iter().any(|g| g.behind(&lump));
        if blocks {
            match inside(body.at()) {
                Some(k) => broken[k] = true,
                None => gone.push(lump),
            }
        }
        !blocks
    });
    if broken.contains(&true) {
        list.retain(|_, _, body| !inside(body.at()).is_some_and(|k| broken[k]));
    }
    if !gone.is_empty() {
        // A screen without its box, a cone without its speaker.
        list.retain(|_, _, body| {
            let at = body.at();
            !gone.iter().any(|l| {
                let p = l.back.transform_point3(at);
                p.x.abs() < 0.62 && p.y.abs() < 0.62 && p.z.abs() < 0.75
            })
        });
    }
    gone.len()
}

/// What stands in front of a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum By {
    /// Another word of the same line, or of one before it.
    Line,
    Before,
    /// Something that belongs to a line: a block, a photograph.
    Prop,
    /// The place itself.
    Set,
    /// Whoever sings it.
    Singer,
}

/// How well one word can be read at one moment.
#[derive(Clone, Copy, Debug)]
pub struct Sight {
    pub shot: usize,
    pub word: usize,
    /// The parts of it that can be seen, that are outside the picture, and that are covered.
    pub seen: f32,
    pub out: f32,
    pub hidden: f32,
    pub by: Option<(By, MeshId)>,
    /// Its height in heights of the picture.
    pub high: f32,
    /// How squarely it faces the camera, 0 edge-on, below that from behind.
    pub square: f32,
}

/// Which bodies of a frame belong to which word.
#[derive(Clone, Debug)]
pub(super) struct Mark {
    pub station: usize,
    /// The piece, or none for a prop.
    pub piece: Option<usize>,
    pub bodies: std::ops::Range<usize>,
}

/// A body as rays meet it.
struct Solid {
    mesh: MeshId,
    middle: Vec3,
    radius: f32,
    /// From the world into the mesh.
    back: Mat4,
    lo: Vec3,
    hi: Vec3,
    owner: usize,
}

fn matrix(b: &Body) -> Mat4 {
    Mat4::from_cols(Vec4::from(b.rows[0]), Vec4::from(b.rows[1]), Vec4::from(b.rows[2]), Vec4::W).transpose()
}

/// The share of the way from `a` to `b` at which the triangle is met.
fn meets(a: Vec3, d: Vec3, [p, q, r]: [Vec3; 3]) -> Option<f32> {
    let (e, f) = (q - p, r - p);
    let h = d.cross(f);
    let det = e.dot(h);
    if det.abs() < 1e-9 {
        return None;
    }
    let s = (a - p) / det;
    let u = s.dot(h);
    let k = s.cross(e);
    let v = d.dot(k);
    let t = f.dot(k);
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then_some(t)
}

/// A letter that is asked about: its place among the solids, its mesh and where it stands.
type Asked = (usize, MeshId, Mat4);

struct Room<'a> {
    engine: &'a Engine,
    solids: Vec<Solid>,
    bounds: HashMap<MeshId, (Vec3, Vec3)>,
}

impl<'a> Room<'a> {
    fn new(engine: &'a Engine) -> Self {
        Self {
            engine,
            solids: Vec::new(),
            bounds: HashMap::new(),
        }
    }

    fn add(&mut self, mesh: MeshId, body: &Body, owner: usize) {
        // What has crumbled hides nothing.
        if body.fx[0] > 0.5 && body.fx[0] <= 1.0 {
            return;
        }
        let engine = self.engine;
        let (lo, hi) = *self.bounds.entry(mesh).or_insert_with(|| {
            engine
                .triangles(mesh)
                .flatten()
                .fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)))
        });
        if lo.x > hi.x {
            return;
        }
        let m = matrix(body);
        if m.determinant().abs() < 1e-9 {
            return;
        }
        let half = (hi - lo) * 0.5;
        let radius = (m.x_axis.truncate() * half.x).length() + (m.y_axis.truncate() * half.y).length() + (m.z_axis.truncate() * half.z).length();
        self.solids.push(Solid {
            mesh,
            middle: m.transform_point3((lo + hi) * 0.5),
            radius,
            back: m.inverse(),
            lo: lo - 1e-3,
            hi: hi + 1e-3,
            owner,
        });
    }

    /// What is met first on the way from `eye` to `at`, leaving out body `own`.
    fn between(&self, eye: Vec3, at: Vec3, own: usize) -> Option<usize> {
        let d = at - eye;
        let len = d.length_squared().max(1e-6);
        self.solids.iter().enumerate().position(|(i, s)| {
            if i == own {
                return false;
            }
            let k = ((s.middle - eye).dot(d) / len).clamp(0.0, 1.0);
            if (eye + d * k).distance_squared(s.middle) > s.radius * s.radius {
                return false;
            }
            let (a, w) = (s.back.transform_point3(eye), s.back.transform_vector3(d));
            // The box first.
            let (mut near, mut far) = (0.0f32, 0.995f32);
            for i in 0..3 {
                if w[i].abs() < 1e-9 {
                    if a[i] < s.lo[i] || a[i] > s.hi[i] {
                        return false;
                    }
                    continue;
                }
                let (p, q) = ((s.lo[i] - a[i]) / w[i], (s.hi[i] - a[i]) / w[i]);
                near = near.max(p.min(q));
                far = far.min(p.max(q));
            }
            near <= far && self.engine.triangles(s.mesh).any(|tri| meets(a, w, tri).is_some_and(|t| t > 1e-3 && t < 0.995))
        })
    }
}

/// Points spread over the face of a letter, in its mesh.
fn face(engine: &Engine, mesh: MeshId) -> Vec<Vec3> {
    let mut parts: Vec<(f32, Vec3)> = Vec::new();
    let mut total = 0.0;
    for [a, b, c] in engine.face(mesh) {
        total += (b - a).cross(c - a).length();
        parts.push((total, (a + b + c) / 3.0));
    }
    let n = 7;
    (0..n)
        .filter_map(|i| {
            let want = total * (i as f32 + 0.5) / n as f32;
            parts.iter().find(|p| p.0 >= want).map(|p| p.1)
        })
        .collect()
}

/// Whether the way from `eye` to `at` goes through a rod with round ends.
fn through(eye: Vec3, at: Vec3, (a, b, r): &(Vec3, Vec3, f32)) -> bool {
    let (d, e, w) = (at - eye, *b - *a, eye - *a);
    let (dd, ee, de) = (d.length_squared().max(1e-9), e.length_squared().max(1e-9), d.dot(e));
    let bottom = dd * ee - de * de;
    let mut s = if bottom > 1e-9 { ((de * e.dot(w) - ee * d.dot(w)) / bottom).clamp(0.0, 1.0) } else { 0.0 };
    let t = ((de * s + e.dot(w)) / ee).clamp(0.0, 1.0);
    s = ((e * t - w).dot(d) / dd).clamp(0.0, 1.0);
    s < 0.99 && (w + d * s).distance_squared(e * t) < r * r
}

impl Show {
    /// How whoever sings can be seen in the frame laid out last: how much of the face, and of the
    /// whole of them; none when nobody is there.
    fn guests(&self, engine: &Engine, t: f32) -> Option<(f32, f32, Option<By>)> {
        let still = self.still.as_ref()?;
        let built = self.act(still.act)?;
        let mut room = Room::new(engine);
        for (mesh, body) in built.solids.iter().filter(|_| !still.apart) {
            room.add(*mesh, body, 0);
        }
        let items: Vec<_> = self.list.items().collect();
        for m in &self.marks {
            for (mesh, _, body) in items[m.bodies.clone()].iter().filter(|i| !i.1.clear) {
                room.add(*mesh, body, if m.piece.is_some() { 1 } else { 2 });
            }
        }
        let places = built.stations.iter().filter(|s| s.start <= t + 1.0).flat_map(|s| &s.places).filter(|p| p.gone(t).is_some_and(|g| g < 0.5));
        let mut best: Option<(f32, f32, Option<By>)> = None;
        for p in places {
            let [right, ..] = still.camera.axes();
            let now = p.stands(t);
            let foot = now.over(p.mid);
            let (mut seen, mut by) = ([0.0f32; 2], None);
            let points = [(1.46, 0.0), (1.38, 0.06), (1.38, -0.06), (1.54, 0.0), (1.2, 0.1), (1.2, -0.1), (1.0, 0.0), (0.7, 0.08), (0.7, -0.08), (0.4, 0.0), (0.1, 0.0)];
            for (i, (high, side)) in points.into_iter().enumerate() {
                let at = foot + (Vec3::Y * high + right * side) * now.size;
                let (x, y, z) = still.camera.project(at, self.aspect);
                if z < 0.2 || x.abs() > 0.99 || y.abs() > 0.99 {
                    continue;
                }
                match room.between(still.camera.eye, at, usize::MAX) {
                    Some(k) => by = Some([By::Set, By::Line, By::Prop][room.solids[k].owner]),
                    None => {
                        seen[1] += 1.0 / points.len() as f32;
                        if i < 4 {
                            seen[0] += 0.25;
                        }
                    }
                }
            }
            if best.is_none_or(|b| seen[0] < b.0) {
                best = Some((seen[0], seen[1], by));
            }
        }
        best
    }

    /// Keeps what [`Self::sights`] needs of every frame from here on.
    pub fn watch(&mut self) {
        self.watched = true;
        self.unbuild();
    }

    /// How well every word of the line that is on can be read in the frame laid out last, of
    /// those sung by `t`.
    pub fn sights(&self, engine: &Engine, film: &Film, t: f32) -> Vec<Sight> {
        let Some(still) = &self.still else { return Vec::new() };
        let Some(built) = self.act(still.act) else { return Vec::new() };
        let camera: &Camera = &still.camera;
        let aspect = self.aspect;
        let mut room = Room::new(engine);
        let mut owners: Vec<(By, usize)> = vec![(By::Set, usize::MAX)];
        for (mesh, body) in built.solids.iter().filter(|_| !still.apart) {
            room.add(*mesh, body, 0);
        }
        let on = built.stations.iter().rposition(|s| s.start <= t + 1e-3).unwrap_or(0);
        let items: Vec<_> = self.list.items().collect();
        // Where each letter that is asked about stands among the solids.
        let mut words: Vec<(usize, Vec<Asked>)> = Vec::new();
        for m in &self.marks {
            let by = match m.piece {
                None => By::Prop,
                Some(_) if m.station == on => By::Line,
                Some(_) => By::Before,
            };
            owners.push((by, m.station));
            let owner = owners.len() - 1;
            let mut own = Vec::new();
            for (mesh, how, body) in &items[m.bodies.clone()] {
                if how.clear {
                    continue;
                }
                let before = room.solids.len();
                room.add(*mesh, body, owner);
                if room.solids.len() > before {
                    own.push((before, *mesh, matrix(body)));
                }
            }
            if let (Some(k), true) = (m.piece, m.station == on) {
                let p = &built.stations[on].pieces[k];
                if p.of != usize::MAX && p.life.is_none() {
                    // Copies behind it and sparks are not the word.
                    own.truncate(p.word.letters.len() * (1 + p.trail.0 as usize));
                    if p.trail.0 > 0 {
                        own = own.into_iter().step_by(1 + p.trail.0 as usize).collect();
                    }
                    words.push((k, own));
                }
            }
        }
        let shot = built.stations[on].shot;
        let singers: Vec<_> = self.figures.iter().flat_map(super::singers::lumps).collect();
        let mut out = Vec::new();
        for (k, letters) in words {
            let st = &built.stations[on];
            let p = &st.pieces[k];
            let Some(m) = st.carry(t, aspect).of(p.level) else { continue };
            let p = &Piece { place: m * p.place, ..p.clone() };
            // Not yet sung, or cut away already.
            if t >= st.until(&st.pieces[k]) || film.shots[shot].words.get(p.of).is_none_or(|w| w.at > t) {
                continue;
            }
            let (mut n, mut seen, mut off, mut hidden) = (0, 0, 0, 0);
            let mut why: HashMap<(By, MeshId), usize> = HashMap::new();
            for (own, mesh, m) in &letters {
                for q in face(engine, *mesh) {
                    let at = m.transform_point3(q);
                    n += 1;
                    let (x, y, z) = camera.project(at, aspect);
                    if z <= 0.05 || x.abs() > 1.0 || y.abs() > 1.0 {
                        off += 1;
                        continue;
                    }
                    if singers.iter().any(|l| through(camera.eye, at, l)) {
                        hidden += 1;
                        *why.entry((By::Singer, self.kit.ball)).or_default() += 1;
                        continue;
                    }
                    match room.between(camera.eye, at, *own) {
                        Some(i) => {
                            hidden += 1;
                            let s = &room.solids[i];
                            *why.entry((owners[s.owner].0, s.mesh)).or_default() += 1;
                        }
                        None => seen += 1,
                    }
                }
            }
            let part = |k: i32| if n == 0 { 0.0 } else { k as f32 / n as f32 };
            let [a, _, _, d] = p.corners();
            let (a, d) = (camera.project(a, aspect), camera.project(d, aspect));
            let to = (camera.eye - p.middle()).normalize_or_zero();
            out.push(Sight {
                shot,
                word: p.of,
                seen: part(seen),
                out: part(off),
                hidden: part(hidden),
                by: why.into_iter().max_by_key(|w| w.1).map(|w| w.0),
                high: ((d.0 - a.0) * aspect).hypot(d.1 - a.1) * 0.5,
                square: p.place.transform_vector3(Vec3::Z).normalize_or_zero().dot(to),
            });
        }
        out
    }

    /// Looks at every word of the film as it is sung and says which cannot be read, one line
    /// each, after a line with how many there are.
    pub fn audit(&mut self, film: &Film, text: &mut TextEngine, engine: &mut Engine, size: [f32; 2], options: &super::Options) -> Vec<String> {
        self.watch();
        let mut bad: Vec<(Staging, String)> = Vec::new();
        let (mut all, mut empty) = (0, 0);
        for (i, shot) in film.shots.iter().enumerate() {
            let end = film.shots.get(i + 1).map_or(film.duration, |s| s.start);
            // A few moments from when it is sung on.
            let mut looks: HashMap<usize, Vec<(f32, Sight)>> = HashMap::new();
            let mut times: Vec<f32> = shot.words.iter().flat_map(|w| (3..=11).map(|d| w.at + d as f32 * 0.05)).filter(|t| *t < end - 0.02).collect();
            times.sort_by(f32::total_cmp);
            times.dedup_by(|a, b| *a - *b < 0.03);
            let mut line: Vec<(f32, f32)> = Vec::new();
            for t in times {
                self.compose(film, text, engine, t, size, options);
                let sights = self.sights(engine, film, t);
                line.push((t, sights.iter().map(|s| if s.high > 0.03 { s.seen } else { 0.0 }).fold(0.0, f32::max)));
                for s in sights {
                    if s.shot == i && t > shot.words[s.word].at + 0.1 && t < shot.words[s.word].at + 0.62 {
                        looks.entry(s.word).or_default().push((t - shot.words[s.word].at, s));
                    }
                }
            }
            empty += line.iter().filter(|l| l.1 < 0.5).count();
            let what = self.describe(film, shot.start + 0.01);
            let act = self.act_at(shot.start + 0.01);
            let staging = self.act(act).and_then(|b| b.stations.iter().find(|s| s.shot == i)).map_or(Staging::Break, |s| s.staging);
            if staging.wordless() {
                continue;
            }
            for (k, w) in shot.lead().filter(|(_, w)| w.at + 0.2 < end) {
                all += 1;
                let at = w.at;
                let Some(own) = looks.get(&k) else {
                    bad.push((staging, format!("{at:7.2} {what}: word {k} is not there")));
                    continue;
                };
                let n = own.len() as f32;
                let mean = |f: fn(&Sight) -> f32| own.iter().map(|(_, s)| f(s)).sum::<f32>() / n;
                let (seen, out, hidden) = (mean(|s| s.seen), mean(|s| s.out), mean(|s| s.hidden));
                let high = own.iter().map(|(_, s)| s.high).fold(0.0, f32::max);
                let square = own.iter().map(|(_, s)| s.square).fold(-1.0, f32::max);
                let by = own.iter().filter(|(_, s)| s.by.is_some()).max_by(|a, b| a.1.hidden.total_cmp(&b.1.hidden)).and_then(|(_, s)| s.by);
                if seen < 0.7 || high < 0.034 || square < 0.25 {
                    let steps: Vec<String> = own.iter().map(|(d, s)| format!("{d:.2}:{:.0}", s.seen * 100.0)).collect();
                    bad.push((
                        staging,
                        format!(
                            "{at:7.2} {what}: word {k} of {} seen {seen:.2} ({}), {out:.2} outside, {hidden:.2} hidden{}, {:.2} not there, {high:.3} high, faces {square:.2}",
                            shot.words.len(),
                            steps.join(" "),
                            by.map_or(String::new(), |(b, m)| format!(" by {b:?} {}", self.kit.name(m))),
                            1.0 - seen - out - hidden,
                        ),
                    ));
                }
            }
        }
        let mut count: Vec<(Staging, usize)> = Vec::new();
        for (s, _) in &bad {
            match count.iter_mut().find(|c| c.0 == *s) {
                Some(c) => c.1 += 1,
                None => count.push((*s, 1)),
            }
        }
        count.sort_by_key(|c| std::cmp::Reverse(c.1));
        let mut out = vec![format!(
            "{} of {all} words cannot be read well ({:.1}%), {empty} moments with nothing to read; {count:?}",
            bad.len(),
            bad.len() as f32 * 100.0 / all.max(1) as f32
        )];
        out.extend(bad.into_iter().map(|b| b.1));
        out.extend(self.pictures(film, text, engine, size, options));
        out
    }

    /// How well whoever sings is seen, a fifth of a second at a time: a line for the whole film,
    /// and one for each line of it where they are gone or hidden for long.
    fn company(&mut self, film: &Film, text: &mut TextEngine, engine: &mut Engine, size: [f32; 2], options: &super::Options) -> Vec<String> {
        let mut out = Vec::new();
        let mut sum = [0.0f32; 3];
        for (i, shot) in film.shots.iter().enumerate().filter(|(_, s)| !s.words.is_empty()) {
            let end = film.shots.get(i + 1).map_or(film.duration, |s| s.start);
            let mut own = [0.0f32; 3];
            let mut why: Vec<String> = Vec::new();
            let mut t = shot.start + 0.1;
            while t < end - 0.02 {
                self.compose(film, text, engine, t, size, options);
                own[0] += 1.0;
                match self.guests(engine, t) {
                    None => why.push(format!("{:.1}:gone", t - shot.start)),
                    Some((face, whole, by)) => {
                        own[1] += face;
                        own[2] += whole;
                        if face < 0.6 {
                            why.push(format!("{:.1}:{:.0}%{}", t - shot.start, face * 100.0, by.map_or(String::new(), |b| format!(" {b:?}"))));
                        }
                    }
                }
                t += 0.2;
            }
            for (s, o) in sum.iter_mut().zip(own) {
                *s += o;
            }
            if own[1] < 0.75 * own[0] {
                out.push(format!("  {:7.2} {}: the singer's face is seen {:.0}% of the time ({})", shot.start, self.describe(film, shot.start + 0.01), own[1] * 100.0 / own[0].max(1.0), why.join(" ")));
            }
        }
        out.insert(0, format!("singers: the face is seen {:.0}% of the time words are on, {:.0}% of all of them", sum[1] * 100.0 / sum[0].max(1.0), sum[2] * 100.0 / sum[0].max(1.0)));
        out
    }

    /// What the pictures look like while a line is sung, a tenth of a second at a time: how
    /// long there are only small words to see, next to nothing, a word cut off by the edge, or
    /// one over another. A line for all of it, then one for each stretch.
    fn pictures(&mut self, film: &Film, text: &mut TextEngine, engine: &mut Engine, size: [f32; 2], options: &super::Options) -> Vec<String> {
        const STEP: f32 = 0.1;
        const WHAT: [&str; 4] = ["only small words", "next to nothing", "cut off", "one over another"];
        let aspect = size[0] / size[1];
        let mut all = 0;
        let mut found: Vec<(usize, f32, f32, Staging, String)> = Vec::new();
        let mut sums: Vec<(Staging, [usize; 5])> = Vec::new();
        // Stretches between a line and the next with nothing in the picture.
        let mut gaps: Vec<(f32, f32, Staging)> = Vec::new();
        for (i, shot) in film.shots.iter().enumerate() {
            let lead = || shot.lead().map(|w| w.1.at);
            let (Some(first), Some(last)) = (lead().reduce(f32::min), lead().reduce(f32::max)) else { continue };
            let end = film.shots.get(i + 1).map_or(film.duration, |s| s.start);
            let mut t = first + 0.15;
            while t < end - 0.02 {
                let sung = t < last + 0.7;
                self.compose(film, text, engine, t, size, options);
                let Some(still) = &self.still else { break };
                let Some(built) = self.act(still.act) else { break };
                let Some(st) = built.stations.iter().find(|s| s.shot == i) else { break };
                let what = st.staging;
                let carry = st.carry(t, aspect);
                let boxed = |p: &Piece| Piece { place: carry.of(p.level)? * p.place, ..p.clone() }.seen(&still.camera, aspect);
                let there: Vec<(&Piece, [f32; 4], bool)> = st
                    .words()
                    .filter(|p| t >= p.sung + 0.1 && t < st.until(p))
                    .filter_map(|p| Some((p, boxed(p)?, shot.words.get(p.of).is_some_and(small_word))))
                    .collect();
                let area = |b: &[f32; 4]| ((b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0)) * 0.25;
                let inside = |b: &[f32; 4]| [b[0].max(-1.0), b[1].max(-1.0), b[2].min(1.0), b[3].min(1.0)];
                // What is to come, as far as it shows.
                let glass: f32 = st
                    .pieces
                    .iter()
                    .filter(|p| p.of == usize::MAX && p.life.is_none() && p.plate.is_none() && t > p.on + 0.05 && t < p.off)
                    .filter_map(boxed)
                    .map(|b| area(&inside(&b)))
                    .sum();
                let mut is = [None, None, None, None];
                if there.iter().all(|w| w.2) && glass < 0.05 {
                    is[0] = Some(there.iter().map(|w| w.0.of.to_string()).collect::<Vec<_>>().join("+"));
                }
                // What the words are on, and a picture beside them.
                let with: f32 = st
                    .props
                    .iter()
                    .filter(|p| !p.how.clear && t > p.on + 0.05 && t < p.off)
                    .filter_map(|p| p.seen(&still.camera, aspect))
                    .map(|b| area(&inside(&b)))
                    .sum();
                let much: f32 = there.iter().map(|w| area(&inside(&w.1))).sum::<f32>() + glass * 0.5 + with * 0.5;
                if !sung {
                    if much < 0.03 {
                        match gaps.last_mut().filter(|g| t - g.1 < STEP * 1.5) {
                            Some(g) => g.1 = t,
                            None => gaps.push((t, t, what)),
                        }
                    }
                    t += STEP;
                    continue;
                }
                if much < 0.06 {
                    is[1] = Some(format!("{:.0}%", much * 100.0));
                }
                is[2] = there
                    .iter()
                    .filter(|w| !w.2 && t < w.0.sung + 0.9)
                    .map(|w| (w.0.of, area(&inside(&w.1)) / area(&w.1).max(1e-6)))
                    .filter(|w| w.1 < 0.9)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|w| format!("word {} {:.0}% in", w.0, w.1 * 100.0));
                // Its middle, without the edges that lean out of it.
                let core = |b: &[f32; 4]| {
                    let (x, y) = ((b[2] - b[0]) * 0.12, (b[3] - b[1]) * 0.2);
                    [b[0] + x, b[1] + y, b[2] - x, b[3] - y]
                };
                for (k, a) in there.iter().enumerate() {
                    for b in &there[k + 1..] {
                        if t < a.0.sung + 0.3 || t < b.0.sung + 0.3 || a.0.level != b.0.level {
                            continue;
                        }
                        let (p, q) = (core(&a.1), core(&b.1));
                        let both = area(&[p[0].max(q[0]), p[1].max(q[1]), p[2].min(q[2]), p[3].min(q[3])]);
                        if both > 0.25 * area(&p).min(area(&q)) {
                            is[3] = Some(format!("words {} and {}", a.0.of, b.0.of));
                        }
                    }
                }
                all += 1;
                let k = match sums.iter().position(|s| s.0 == what) {
                    Some(k) => k,
                    None => {
                        sums.push((what, [0; 5]));
                        sums.len() - 1
                    }
                };
                sums[k].1[0] += 1;
                for (n, w) in is.into_iter().enumerate() {
                    let Some(w) = w else { continue };
                    sums[k].1[n + 1] += 1;
                    match found.iter_mut().rev().find(|f| f.0 == n && f.3 == what && t - f.2 < STEP * 1.5) {
                        Some(f) => f.2 = t,
                        None => found.push((n, t, t, what, w)),
                    }
                }
                t += STEP;
            }
        }
        sums.sort_by_key(|s| std::cmp::Reverse(s.1[1] + s.1[2] + s.1[3] + s.1[4]));
        let total = |n: usize| sums.iter().map(|s| s.1[n]).sum::<usize>();
        let share = |n: usize, of: usize| n as f32 * 100.0 / of.max(1) as f32;
        let mut out = vec![format!(
            "pictures over {:.0} s sung: {}",
            all as f32 * STEP,
            WHAT.iter().enumerate().map(|(n, w)| format!("{w} {:.1}%", share(total(n + 1), all))).collect::<Vec<_>>().join(", ")
        )];
        for (s, n) in &sums {
            out.push(format!("  {s:?} {:.0} s: {}", n[0] as f32 * STEP, (1..5).map(|k| format!("{:.0}%", share(n[k], n[0]))).collect::<Vec<_>>().join(" ")));
        }
        if !film.voices.is_empty() {
            out.extend(self.company(film, text, engine, size, options));
        }
        gaps.retain(|g| g.1 - g.0 > 0.35);
        out.extend(gaps.into_iter().map(|(a, b, s)| format!("  {a:7.2} to {:7.2} {s:?}: gone before the next line, {:.1} s", b + STEP, b + STEP - a)));
        found.sort_by(|a, b| a.1.total_cmp(&b.1));
        out.extend(found.into_iter().map(|(n, a, b, s, w)| format!("  {a:7.2} to {:7.2} {s:?}: {}, {w}", b + STEP, WHAT[n])));
        out
    }
}

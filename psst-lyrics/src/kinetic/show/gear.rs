//! What a kind of music leaves standing about: its amplifiers, decks, machines and plants,
//! each built from the kit. An artist's own come first, then the family's, and a thing a line
//! names stands by that line.

use glam::{Mat4, Quat, Vec2, Vec3};

use super::{
    cast::World,
    crew::{Paint, Who},
    letters::Make,
    motion::lerp,
    sight::{behind, Way},
    station::{boxed, overlaid, Station},
    world::{luma, mix, mul, near, rx, ry, rz, Builder},
};
use crate::{
    kinetic::{director::Rng, film::Face, genre::Thing, lexicon},
    space::{Act as Moves, Air, Body, Camera, How, MeshId, Stuff},
};

/// A thing and where it stands.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub thing: Thing,
    foot: Vec3,
    yaw: f32,
    /// How large it is beside the way it is drawn below.
    k: f32,
    /// The ball it fits in.
    pub mid: Vec3,
    pub r: f32,
}

impl Spot {
    fn new(thing: Thing, foot: Vec3, yaw: f32, r: f32) -> Self {
        let (own, high) = bulk(thing);
        let k = r / own;
        Self { thing, foot, yaw, k, mid: foot + Vec3::Y * high * k, r }
    }
}

/// How large a thing is as it is drawn below: the ball it fits in, and how high its middle is.
fn bulk(thing: Thing) -> (f32, f32) {
    match thing {
        Thing::Amp => (1.6, 1.35),
        Thing::Arcade => (2.0, 1.75),
        Thing::Barrier => (1.65, 0.8),
        Thing::Boombox => (1.8, 1.1),
        Thing::Cactus => (1.7, 1.5),
        Thing::Candles => (1.2, 0.7),
        Thing::Car => (2.4, 0.7),
        Thing::Cassette => (1.6, 0.85),
        Thing::Cone => (1.1, 0.85),
        Thing::Crate => (1.2, 0.75),
        Thing::Deck => (1.6, 1.15),
        Thing::Drums => (2.1, 1.25),
        Thing::Flowers => (1.6, 1.4),
        Thing::Graves => (1.8, 0.9),
        Thing::Guitar => (1.9, 1.8),
        Thing::Heart => (1.35, 1.25),
        Thing::Horn => (1.9, 1.5),
        Thing::Keys => (1.9, 1.1),
        Thing::Mic => (1.7, 1.6),
        Thing::MirrorBall => (1.1, 1.0),
        Thing::Pads => (1.5, 1.05),
        Thing::Palm => (3.0, 3.0),
        Thing::Parasol => (2.0, 1.7),
        Thing::Phone => (1.2, 0.65),
        Thing::Photos => (1.9, 1.6),
        Thing::Pole => (3.1, 3.0),
        Thing::Robot => (1.75, 1.6),
        Thing::Speakers => (1.85, 1.6),
        Thing::Television => (1.55, 1.45),
        Thing::Tree => (2.5, 2.4),
        Thing::Vending => (1.95, 1.65),
    }
}

/// Whether a thing is a plain box from behind.
fn has_back(thing: Thing) -> bool {
    use Thing::*;
    matches!(thing, Amp | Arcade | Boombox | Cassette | Phone | Photos | Speakers | Television | Vending)
}

/// Whether a thing can stand in a place without looking lost.
fn fits(thing: Thing, world: World) -> bool {
    use World::*;
    let inside = matches!(world, Room | Den | Tunnel | Rave | Nave | Screens) || world.haunted();
    match thing {
        Thing::Car => matches!(world, City | Road | Studio | Water | Tunnel | Rave | Stage),
        Thing::Pole => matches!(world, Road | Water | Studio),
        Thing::Palm | Thing::Parasol => !inside && world != City,
        Thing::Graves | Thing::Cactus => !inside && world != Stage || world == Nave,
        Thing::Tree => !matches!(world, Tunnel | Rave | Den | Screens),
        Thing::Candles => !matches!(world, Road | Sky | City | Blocks | Rave),
        Thing::Barrier | Thing::Cone => matches!(world, City | Rave | Road | Studio | Stage | Tunnel | Water),
        Thing::Vending | Thing::Arcade => !matches!(world, Water | Nave | Sky | Blocks | Road),
        Thing::MirrorBall => !matches!(world, City | Road | Wall),
        Thing::Crate | Thing::Keys | Thing::Drums | Thing::Amp => !matches!(world, City),
        Thing::Robot => world.haunted(),
        _ => true,
    }
}

/// How many things an act in this world has room for, how large they are, and how far to either
/// side of its middle they may stand.
fn room_for(world: World) -> Option<(usize, [f32; 2], f32)> {
    Some(match world {
        World::Studio => (14, [2.0, 3.8], f32::MAX),
        World::Sky => (8, [1.8, 3.0], f32::MAX),
        World::Water => (8, [1.9, 3.3], f32::MAX),
        World::Blocks => (6, [1.8, 2.8], f32::MAX),
        World::Road => (8, [1.7, 2.7], 15.0),
        World::Stage => (5, [1.5, 2.2], 12.0),
        World::Room => (7, [1.4, 2.0], f32::MAX),
        World::Den => (8, [1.25, 1.8], f32::MAX),
        World::Tunnel => (5, [1.4, 2.0], 6.6),
        World::Rave => (5, [1.5, 2.2], 6.8),
        World::Nave => (6, [1.5, 2.3], 6.4),
        World::Screens => (5, [1.4, 1.9], f32::MAX),
        World::City => (6, [1.4, 2.4], 7.6),
        World::Parlour => (8, [1.75, 2.15], f32::MAX),
        World::Passage => (4, [1.7, 2.1], 4.4),
        World::Office => (4, [1.6, 2.0], f32::MAX),
        // The band is on already.
        World::Wall | World::Showtime | World::Arena | World::Roll | World::OnAir | World::Pads => return None,
    })
}

/// A camera a line is seen by, where its words are in the picture, and how far off the
/// farthest of them is.
struct View {
    camera: Camera,
    words: Vec<[f32; 4]>,
    /// Where whoever dances is in it.
    who: Vec<[f32; 4]>,
    deep: f32,
}

impl View {
    fn new(camera: Camera, st: &Station, aspect: f32) -> Self {
        let words = st.pieces.iter().filter_map(|p| p.seen(&camera, aspect)).collect();
        let deep = st.pieces.iter().map(|p| camera.project(p.middle(), aspect).2).fold(0.0, f32::max);
        let who = st.places.iter().filter_map(|p| p.seen(&camera, aspect)).collect();
        Self { camera, words, who, deep }
    }

    /// How much of somebody who dances is seen before a box.
    fn before(&self, b: [f32; 4]) -> f32 {
        self.who.iter().map(|o| overlaid(o, &b)).fold(0.0, f32::max)
    }

    /// How much of a box the words lie over.
    fn covered(&self, b: [f32; 4]) -> f32 {
        let area = ((b[2] - b[0]) * (b[3] - b[1])).max(1e-4);
        let over = |o: &[f32; 4]| (b[2].min(o[2]) - b[0].max(o[0])).max(0.0) * (b[3].min(o[3]) - b[1].max(o[1])).max(0.0);
        (self.words.iter().map(over).sum::<f32>() / area).min(1.0)
    }
}

/// How much of a dancer may be seen before a thing of the same line, and of another.
const BEHIND: [f32; 2] = [0.05, 0.1];

/// How many places are tried for one thing.
const TRIES: usize = 120;

/// Finds things for an act and room for them: in the picture while a line is sung, beside its
/// words or partly behind them, never before them, and in nobody's way. The room is taken from
/// then on.
pub fn plan(world: World, b: &mut Builder, seed: u64) -> Vec<Spot> {
    let Some((most, sizes, side)) = room_for(world) else { return Vec::new() };
    let mut rng = Rng::new(seed ^ 0x6EA2_5EED);
    let film = b.film;
    let family = film.genre.map_or(Thing::PLAIN, |g| g.things());
    let mut own: Vec<(Thing, f32)> = Vec::new();
    // In the house there is what the house has.
    let (gear, family) = if world.haunted() { (&[][..], &[Thing::Robot, Thing::Arcade, Thing::Vending, Thing::Television][..]) } else { (&film.gear[..], family) };
    for (k, thing) in gear.iter().chain(family).enumerate() {
        if fits(*thing, world) && !own.iter().any(|o| o.0 == *thing) {
            // The artist's own, then the most typical of the family.
            let w = if k < gear.len() { 2.5 } else { 1.0 / (1.0 + 0.35 * (k - gear.len()) as f32) };
            own.push((*thing, w));
        }
    }
    let floats = matches!(world, World::Sky | World::Blocks);
    let calm = film.genre.is_none() && !world.haunted();
    let views: Vec<Vec<View>> = b
        .stations
        .iter()
        .map(|s| {
            s.moments()
                .iter()
                .map(|&k| {
                    let camera = s.pose(lerp(s.first().max(s.start), s.end, k), b.aspect).camera();
                    View::new(camera, s, b.aspect)
                })
                .collect()
        })
        .collect();
    let back = b.depths().0;
    let (lo, hi) = b.extent();
    let mid = (lo.x + hi.x) * 0.5;
    // Where there are walls, as far as they stand.
    let side = side + ((hi.x - lo.x) * 0.5 - 6.0).max(0.0);
    let mut out: Vec<Spot> = Vec::new();
    for (j, st) in b.stations.iter().enumerate() {
        // What the line itself names.
        let said = film.shots[st.shot].words.iter().find_map(|w| Thing::meant(&lexicon::bare(film.tongue.key(&w.text))));
        let said = said.filter(|t| fits(*t, world));
        let want = match said {
            Some(_) => 2,
            None if calm => usize::from(rng.chance(0.4)),
            None => 1 + usize::from(most > 6 && rng.chance(0.45)),
        };
        for n in 0..want {
            if out.len() >= most && (said.is_none() || n > 0) {
                break;
            }
            let thing = match said {
                Some(t) if n == 0 => t,
                // Somebody is about wherever there is room.
                _ if world.haunted() && (n == 0 || rng.chance(0.4)) => Thing::Robot,
                _ => {
                    // Not what stood here only just now.
                    for (t, w) in &mut own {
                        *w *= if out.iter().rev().take(2).any(|s| s.thing == *t) { 0.12 } else { 1.0 };
                    }
                    if own.is_empty() {
                        break;
                    }
                    let picked = rng.weighted(&own);
                    for (k, thing) in gear.iter().chain(family).enumerate() {
                        if let Some(o) = own.iter_mut().find(|o| o.0 == *thing) {
                            o.1 = o.1.max(if k < gear.len() { 2.5 } else { 1.0 / (1.0 + 0.35 * (k - gear.len()) as f32) });
                        }
                    }
                    picked
                }
            };
            let tall = matches!(thing, Thing::Palm | Thing::Tree | Thing::Pole);
            let mut best: Option<(f32, Spot)> = None;
            // What shines takes the edge off letters before it: those stand clear.
            let most_behind = if matches!(thing, Thing::Heart | Thing::Arcade | Thing::Vending | Thing::MirrorBall | Thing::Television) && !world.flat() { 0.2 } else { 0.5 };
            let (own_r, own_high) = bulk(thing);
            let stretch = if tall { 1.6 } else { 1.0 };
            let hangs = floats || thing == Thing::MirrorBall;
            // Who is there is there to be seen.
            let close = if thing == Thing::Robot { 1.45 } else { 1.0 };
            for i in 0..TRIES {
                // From the picture back: how large it is, and how large it is to look there,
                // say how far off it stands and how high in the picture; what is left is a
                // place from side to side that the words leave free. Smaller as it goes
                // without finding room.
                let view = &views[j][i % views[j].len()];
                let r = rng.range(sizes[0], sizes[1]) * stretch;
                let high = rng.range(0.5, 1.2) * stretch * close * (1.0 - 0.45 * i as f32 / TRIES as f32);
                let deep = 1.64 * r / (high * view.camera.spread);
                let [right, up, fwd] = view.camera.axes();
                let v = if hangs {
                    rng.range(-0.6, 0.6)
                } else {
                    ((own_high / own_r * r - view.camera.eye.y) / deep - fwd.y) / (up.y.max(0.2) * view.camera.spread)
                };
                if !(-1.0..0.7).contains(&v) {
                    continue;
                }
                let wide = high * 0.5 / b.aspect;
                let Some(u) = (0..6).map(|_| rng.range(-0.98, 0.98)).find(|u| view.covered([u - wide, v - high * 0.5, u + wide, v + high * 0.5]) < 0.5) else { continue };
                let ray = fwd + right * u * view.camera.spread * b.aspect + up * v * view.camera.spread;
                let mut foot = view.camera.eye + ray * deep;
                foot.y = if hangs { foot.y - own_high / own_r * r } else { 0.0 };
                let stands = !matches!(world, World::Stage | World::Screens) || foot.z - r * 0.7 > back - 2.6;
                if (foot.x - mid).abs() > side - r * 0.7 || !stands || hangs && !floats && foot.y < 1.5 {
                    continue;
                }
                let mut spot = Spot::new(thing, foot, 0.0, r);
                let eye = views[j][1].camera.eye;
                spot.yaw = (eye.x - spot.mid.x).atan2(eye.z - spot.mid.z) + rng.range(-0.35, 0.35);
                if !b.free(spot.mid, r * 0.95) || out.iter().any(|o| o.mid.distance(spot.mid) < o.r + spot.r + 0.3) {
                    continue;
                }
                let mut seen = 0.0;
                let mut good = true;
                for (i, all) in views.iter().enumerate().skip(j.saturating_sub(2)).take(j + 3 - j.saturating_sub(2)) {
                    for v in all {
                        let to = (v.camera.eye - spot.mid).normalize_or(Vec3::Z);
                        let right = Vec3::Y.cross(to).normalize_or(Vec3::X) * r * 0.82;
                        let up = Vec3::Y * r * 0.82;
                        let corners = [spot.mid - right - up, spot.mid + right - up, spot.mid + right + up, spot.mid - right + up];
                        let Some(q) = boxed(corners, &v.camera, b.aspect) else {
                            // Beside the camera or behind it: only in its own line's way.
                            good &= i != j;
                            continue;
                        };
                        let behind = v.camera.project(spot.mid, b.aspect).2 - spot.r > v.deep;
                        let covered = v.covered(q);
                        good &= covered < if !behind { 0.01 } else if i == j { most_behind } else { 0.7 };
                        good &= v.before(q) < BEHIND[usize::from(i != j)];
                        if i == j {
                            let high = q[3] - q[1];
                            good &= (0.24..1.9).contains(&high);
                            let inside = (q[2].min(1.0) - q[0].max(-1.0)).max(0.0) * (q[3].min(1.0) - q[1].max(-1.0)).max(0.0);
                            seen += (inside / ((q[2] - q[0]) * high).max(1e-3) - covered) / all.len() as f32;
                        }
                    }
                    if !good {
                        break;
                    }
                }
                if !good || seen < 0.36 {
                    continue;
                }
                let score = seen + high * 0.35;
                if best.as_ref().is_none_or(|(s, _)| score > *s) {
                    best = Some((score, spot));
                }
                if score > 1.15 {
                    break;
                }
            }
            if let Some((_, spot)) = best {
                out.push(spot);
            }
        }
    }
    // A thing shows its front to whoever sees most of it, and nobody gets to see much of its back.
    out.retain_mut(|s| {
        let seen: Vec<(Vec2, f32)> = views
            .iter()
            .flatten()
            .filter_map(|v| {
                let to = (v.camera.eye - s.mid).normalize_or(Vec3::Z);
                let right = Vec3::Y.cross(to).normalize_or(Vec3::X) * s.r * 0.82;
                let up = Vec3::Y * s.r * 0.82;
                let q = boxed([s.mid - right - up, s.mid + right - up, s.mid + right + up, s.mid - right + up], &v.camera, b.aspect)?;
                let inside = (q[2].min(1.0) - q[0].max(-1.0)).max(0.0) * (q[3].min(1.0) - q[1].max(-1.0)).max(0.0) * 0.25;
                (inside > 0.004).then(|| (Vec2::new(to.x, to.z).normalize_or(Vec2::Y), inside))
            })
            .collect();
        let all: Vec2 = seen.iter().map(|&(to, much)| to * much).sum();
        if all.length() > 0.02 {
            let (now, best) = (Vec2::new(s.yaw.sin(), s.yaw.cos()), all.normalize());
            // It may still stand a little askew.
            let off = best.angle_to(now).clamp(-0.35, 0.35);
            let faces = Vec2::from_angle(off).rotate(best);
            s.yaw = faces.x.atan2(faces.y);
        }
        let front = Vec2::new(s.yaw.sin(), s.yaw.cos());
        !has_back(s.thing) || seen.iter().all(|&(to, much)| to.dot(front) > -0.05 || much < 0.02)
    });
    log::debug!("{world:?}: {} things about {} lines: {:?}", out.len(), b.stations.len(), out.iter().map(|s| s.thing).collect::<Vec<_>>());
    for s in &out {
        b.clear.push((s.mid, s.r * 0.9, s.mid, s.r * 0.9));
    }
    out
}

/// Builds what was planned.
pub(super) fn build(world: World, b: &mut Builder, spots: &[Spot], ways: &[Way], seed: u64) {
    let mut rng = Rng::new(seed ^ 0xC0A7);
    let mut who = rng.below(4);
    for s in spots {
        if let (Thing::Robot, Some(crew)) = (s.thing, b.kit.crew) {
            // Each of them once before one is seen again.
            who += 1;
            let paint = Paint::new(&b.tones);
            crew.stand(&mut b.list, Who::ALL[who % 4], s.foot, s.yaw, s.k, &paint, rng.f());
            continue;
        }
        let words = if world.flat() { Way::over(ways, b.stations, s.mid, s.r * 0.7) } else { Vec::new() };
        let coat = Coat::pick(world, b, &mut rng, &words);
        let mut hand = Hand {
            b,
            at: s.foot,
            turn: ry(s.yaw.to_degrees()),
            k: s.k,
            coat,
        };
        hand.make(s.thing);
    }
}

/// One thing at a place somebody else chose.
pub fn stand(b: &mut Builder, thing: Thing, foot: Vec3, yaw: f32, r: f32, coat: Coat) {
    let s = Spot::new(thing, foot, yaw, r);
    Hand { b, at: s.foot, turn: ry(yaw.to_degrees()), k: s.k, coat }.make(thing);
}

/// The colours a thing comes in.
#[derive(Clone, Copy, Debug)]
pub struct Coat {
    /// Its case, what is set into it, and its trimmings.
    pub shell: [f32; 3],
    pub dark: [f32; 3],
    pub trim: [f32; 3],
    /// Its lights, and how bright they burn.
    pub lit: [f32; 3],
    pub lit2: [f32; 3],
    pub glow: f32,
    /// It stands in a place of plain colours.
    pub flat: bool,
}

impl Coat {
    /// The colours for a thing that is seen behind words of the colours `words`.
    pub fn pick(world: World, b: &Builder, rng: &mut Rng, words: &[[f32; 3]]) -> Self {
        let t = b.tones;
        if world.flat() {
            let mut all: Vec<[f32; 3]> = [t.deco, t.pop, t.pop2, t.ink].into_iter().filter(|c| !near(*c, t.ground)).collect();
            if all.iter().any(|c| behind(*c, words, &t) == *c) {
                all.retain(|c| behind(*c, words, &t) == *c);
            }
            let at = |k: usize| all.get(k % all.len().max(1)).copied().unwrap_or(t.ink);
            let k = rng.below(all.len().clamp(1, 3));
            let shell = at(k);
            let bone = [0.86, 0.83, 0.76];
            let trim = [t.ink, bone, [0.02; 3]].into_iter().find(|c| !near(*c, shell)).unwrap_or(bone);
            let dark = if luma(shell) > 0.05 { mul(shell, 0.16) } else { mix(shell, t.air, 0.12) };
            // Not a hole in the thing the colour of the words before it.
            let dark = if behind(dark, words, &t) == dark { dark } else { mul(shell, 0.5) };
            return Self { shell, dark, trim, lit: at(k + 1), lit2: at(k + 2), glow: 1.0, flat: true };
        }
        let warm = matches!(world, World::Den);
        let own = [t.pop2, t.pop, t.deco][rng.below(3)];
        let shell = if warm {
            mix(mul(own, 0.32 / luma(own).max(0.25)), [0.12, 0.09, 0.07], 0.35)
        } else if rng.chance(0.3) {
            mul(own, 0.07 / luma(own).max(0.1))
        } else {
            mix([0.024, 0.024, 0.028], mul(t.air, 0.1), 0.4)
        };
        let swap = rng.chance(0.5);
        Self {
            shell,
            dark: [0.008, 0.008, 0.01],
            trim: mix(mix([0.4, 0.39, 0.37], t.ink, 0.3), own, 0.15).map(|c| c * if warm { 1.0 } else { 0.7 }),
            lit: if swap { t.pop2 } else { t.pop },
            lit2: if swap { t.pop } else { t.pop2 },
            glow: if warm { 1.5 } else { 2.1 },
            flat: false,
        }
    }
}

const GOLD: [f32; 3] = [1.0, 0.7, 0.26];
const WOOD: [f32; 3] = [0.24, 0.13, 0.065];
const NONE: Quat = Quat::IDENTITY;

/// Builds one thing: everything in it is said from its foot, facing the reader, `k` times as
/// large.
struct Hand<'a, 'b> {
    b: &'a mut Builder<'b>,
    at: Vec3,
    turn: Quat,
    k: f32,
    coat: Coat,
}

impl Hand<'_, '_> {
    fn to(&self, p: [f32; 3]) -> Vec3 {
        self.at + self.turn * (Vec3::from(p) * self.k)
    }

    /// Something solid: where, how it is turned, how large, its colour and its gloss.
    fn solid(&mut self, mesh: MeshId, p: [f32; 3], turn: Quat, size: [f32; 3], c: [f32; 3], gloss: f32) -> &mut Body {
        let (at, turn, size) = (self.to(p), self.turn * turn, Vec3::from(size) * self.k);
        self.b.solid(mesh, How::SOLID, at, turn, size, c, mul(c, 0.68), Stuff::Gloss, gloss)
    }

    /// The same, too small or flat to throw a shadow.
    fn small(&mut self, mesh: MeshId, p: [f32; 3], turn: Quat, size: [f32; 3], c: [f32; 3], gloss: f32) -> &mut Body {
        let (at, turn, size) = (self.to(p), self.turn * turn, Vec3::from(size) * self.k);
        self.b.solid(mesh, How::SET, at, turn, size, c, mul(c, 0.68), Stuff::Gloss, gloss)
    }

    /// Metal, tinted.
    fn metal(&mut self, mesh: MeshId, p: [f32; 3], turn: Quat, size: [f32; 3], c: [f32; 3]) -> &mut Body {
        let flat = self.coat.flat;
        let body = self.solid(mesh, p, turn, size, c, 1.0);
        body.mat = [Stuff::Metal as u32 as f32, 1.0, if flat { 0.8 } else { 0.35 }, 0.0];
        body
    }

    /// Something that shines, `glow` times what its lights do.
    #[allow(clippy::too_many_arguments)]
    fn lamp(&mut self, mesh: MeshId, p: [f32; 3], turn: Quat, size: [f32; 3], c: [f32; 3], glow: f32, pulse: f32) -> &mut Body {
        let (at, turn, size) = (self.to(p), self.turn * turn, Vec3::from(size) * self.k);
        let glow = if self.coat.flat { glow.min(1.0) } else { glow * self.coat.glow };
        self.b.lamp(mesh, at, turn, size, c, glow, if self.coat.flat { 0.0 } else { pulse })
    }

    /// The light round a lamp. In a place of plain colours there is none.
    fn halo(&mut self, p: [f32; 3], size: f32, c: [f32; 3], alpha: f32) {
        if self.coat.flat {
            return;
        }
        let (at, turn, size) = (self.to(p), self.turn, Vec3::splat(size * self.k));
        let quad = self.b.kit.quad;
        let low = at.y - size.y * 0.5 < 0.0 && self.at.y.abs() < 0.01;
        let glow = self.b.air(Air::Glow, quad, How::LIGHT, at, turn, size, c, alpha, 1.0);
        if low {
            glow.fx[2] = (at.y * 0.9).max(0.05);
        }
    }

    /// One of the song's pictures, `duo` of the way into two colours.
    fn picture(&mut self, mesh: MeshId, layer: usize, p: [f32; 3], turn: Quat, size: [f32; 3], duo: f32) -> &mut Body {
        let shown = self.b.shown(layer, size[0] / size[1]);
        let (paper, ink) = (self.coat.trim, self.coat.dark);
        let body = self.small(mesh, p, turn, size, paper, 0.1);
        body.color[3] = duo;
        body.side = [ink[0], ink[1], ink[2], 0.0];
        body.mat = [Stuff::Print as u32 as f32, 0.0, 0.8, 0.0];
        body.fx[2] = layer as f32;
        body.act = shown;
        body
    }

    /// A lit screen with a picture on it.
    fn screen(&mut self, layer: usize, p: [f32; 3], turn: Quat, size: [f32; 2]) {
        let quad = self.b.kit.quad;
        let (c, glow) = (self.coat.lit, if self.coat.flat { 0.35 } else { 0.6 });
        let body = self.picture(quad, layer, p, turn, [size[0], size[1], 1.0], 0.55);
        body.color = [c[0] * 1.2, c[1] * 1.2, c[2] * 1.2, 0.55];
        body.side[3] = 0.05;
        body.mat = [Stuff::Screen as u32 as f32, 0.0, 1.0, glow];
        body.fx[1] = 0.3;
    }

    /// Words on it, in capitals.
    #[allow(clippy::too_many_arguments)]
    fn words(&mut self, text: &str, face: Face, p: [f32; 3], turn: Quat, wide: f32, high: f32, c: [f32; 3], glow: f32) {
        let m = Mat4::from_rotation_translation(self.turn * turn, self.to(p));
        let glow = if self.coat.flat { glow.min(1.0) } else { glow };
        self.b.sign(&text.to_uppercase(), face, Make::Flat, m, wide * self.k, high * self.k, c, glow, 0.0);
    }

    /// A loudspeaker's cone, moving with the beat.
    fn cone(&mut self, x: f32, y: f32, z: f32, r: f32) {
        let kit = *self.b.kit;
        let (ring, dish, cap) = if self.coat.flat { (self.coat.trim, self.coat.dark, self.coat.lit) } else { ([0.05; 3], [0.09; 3], [0.02; 3]) };
        let act = [Moves::Pump as u32 as f32, 0.0, 0.2, 0.0];
        self.small(kit.donut, [x, y, z], NONE, [r, r, r * 0.6], ring, 0.6);
        self.small(kit.ball, [x, y, z - 0.03], NONE, [r * 0.9, r * 0.9, r * 0.24], dish, 0.35).act = act;
        self.small(kit.ball, [x, y, z + 0.06 * r], NONE, [r * 0.32, r * 0.32, r * 0.18], cap, 0.8).act = act;
    }

    /// The artist, as a name on something.
    fn name(&self) -> String {
        self.b.film.player().to_string()
    }

    /// A picture of the artist's if there is one, else the cover.
    fn face(&mut self) -> usize {
        let n = self.b.film.photos();
        if n > 0 { 1 + self.b.rng.below(n) } else { 0 }
    }

    /// A record sleeve: another record's, or the song's own.
    fn sleeve(&mut self, k: usize) -> usize {
        let all = self.b.film.sleeves();
        if all.is_empty() || k == 0 { 0 } else { all.start + (k - 1) % all.len() }
    }

    fn make(&mut self, thing: Thing) {
        match thing {
            Thing::Amp => self.amp(),
            Thing::Arcade => self.arcade(),
            Thing::Barrier => self.barrier(),
            Thing::Boombox => self.boombox(),
            Thing::Cactus => self.cactus(),
            Thing::Candles => self.candles(),
            Thing::Car => self.car(),
            Thing::Cassette => self.cassette(),
            Thing::Cone => self.traffic(),
            Thing::Crate => self.crate_of(),
            Thing::Deck => self.deck(),
            Thing::Drums => self.drums(),
            Thing::Flowers => self.flowers(),
            Thing::Graves => self.graves(),
            Thing::Guitar => self.guitar(),
            Thing::Heart => self.heart(),
            Thing::Horn => self.horn(),
            Thing::Keys => self.keys(),
            Thing::Robot => {
                if let Some(crew) = self.b.kit.crew {
                    let who = Who::ALL[(self.at.x * 7.3 + self.at.z * 3.1).abs() as usize % 4];
                    let (yaw, paint) = (self.turn.to_euler(glam::EulerRot::YXZ).0, Paint::new(&self.b.tones));
                    crew.stand(&mut self.b.list, who, self.at, yaw, self.k, &paint, 0.37);
                }
            }
            Thing::Mic => self.mic(),
            Thing::MirrorBall => self.mirror_ball(),
            Thing::Pads => self.pads(),
            Thing::Palm => self.palm(),
            Thing::Parasol => self.parasol(),
            Thing::Phone => self.phone(),
            Thing::Photos => self.photos(),
            Thing::Pole => self.pole(),
            Thing::Speakers => self.speakers(),
            Thing::Television => self.television(),
            Thing::Tree => self.tree(),
            Thing::Vending => self.vending(),
        }
    }

    fn speakers(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        for level in 0..2 {
            let y = 0.62 + 1.26 * level as f32;
            self.solid(kit.block, [0.0, y, 0.0], NONE, [1.75, 1.22, 1.1], c.shell, 0.25);
            self.cone(0.0, y, 0.56, 0.84);
        }
        self.solid(kit.block, [0.0, 2.86, 0.0], NONE, [1.75, 0.66, 0.9], c.shell, 0.25);
        self.small(kit.cube, [0.0, 2.92, 0.46], NONE, [0.62, 0.26, 0.03], c.dark, 0.2);
        self.lamp(kit.cube, [0.0, 2.68, 0.46], NONE, [0.62, 0.035, 0.03], c.lit, 1.0, 0.9);
        for x in [-0.6, 0.6] {
            self.cone(x, 2.86, 0.46, 0.34);
        }
    }

    fn deck(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        self.solid(kit.block, [0.0, 0.42, -0.1], NONE, [1.5, 0.84, 0.8], c.dark, 0.3);
        // Tipped toward the reader, so the record shows.
        let tip = rx(54.0);
        let on = |x: f32, y: f32, z: f32| (Vec3::new(0.0, 1.3, 0.05) + tip * Vec3::new(x, y, z)).to_array();
        self.solid(kit.block, on(0.0, 0.0, 0.0), tip, [2.3, 0.26, 1.8], c.shell, 0.5);
        self.metal(kit.drum, on(-0.26, 0.16, 0.0), tip, [1.58, 0.08, 1.58], c.trim);
        let up = tip * rx(-90.0);
        let spin = [Moves::Roll as u32 as f32, 0.0, 0.0, -3.49];
        let vinyl = self.small(kit.plate, on(-0.26, 0.22, 0.0), up, [1.5, 1.5, 0.05], [0.008; 3], 0.5);
        vinyl.mat = [Stuff::Vinyl as u32 as f32, 0.0, 0.0, 0.0];
        vinyl.side = [0.9, 0.9, 0.9, 0.0];
        vinyl.act = spin;
        let label = self.picture(kit.plate, 0, on(-0.26, 0.25, 0.0), up, [0.56, 0.56, 0.05], 0.0);
        label.act = spin;
        self.metal(kit.drum, on(0.84, 0.2, -0.6), tip, [0.26, 0.2, 0.26], c.trim);
        self.metal(kit.cube, on(0.6, 0.31, -0.14), tip * ry(-26.0), [0.05, 0.05, 1.05], c.trim);
        self.small(kit.cube, on(0.37, 0.28, 0.34), tip * ry(-26.0), [0.12, 0.08, 0.22], c.dark, 0.4);
        self.small(kit.cube, on(0.98, 0.14, 0.42), tip, [0.09, 0.05, 0.7], c.dark, 0.2);
        self.small(kit.cube, on(0.98, 0.18, 0.36), tip, [0.15, 0.06, 0.09], c.trim, 0.5);
        self.lamp(kit.drum, on(-0.98, 0.15, 0.72), tip, [0.17, 0.06, 0.17], c.lit, 1.0, 0.6);
    }

    fn boombox(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        self.solid(kit.block, [0.0, 0.8, 0.0], NONE, [3.0, 1.5, 0.7], c.shell, 0.5);
        for x in [-0.95, 0.95] {
            self.cone(x, 0.66, 0.36, 0.7);
            self.small(kit.drum, [x * 1.24, 1.32, 0.35], rx(90.0), [0.26, 0.05, 0.26], c.dark, 0.6);
        }
        // The tape in its window, the dial with its needle, and lights that follow the song.
        self.small(kit.block, [0.0, 0.58, 0.35], NONE, [0.86, 0.6, 0.05], c.trim, 0.5);
        self.small(kit.cube, [0.0, 0.6, 0.38], NONE, [0.62, 0.34, 0.03], c.dark, 0.9);
        for x in [-0.15, 0.15] {
            self.small(kit.rings[2], [x, 0.6, 0.4], NONE, [0.17, 0.17, 0.02], c.trim, 0.4).act = [Moves::Roll as u32 as f32, 0.0, 0.0, -2.4];
        }
        self.small(kit.cube, [0.0, 1.34, 0.355], NONE, [2.0, 0.24, 0.02], c.dark, 0.6);
        for k in 0..12 {
            let x = -0.85 + 0.155 * k as f32;
            let lit = if k > 8 { c.lit2 } else { c.lit };
            self.lamp(kit.cube, [x, 1.33, 0.37], NONE, [0.1, 0.17, 0.02], lit, 0.8, 0.0).act = [Moves::Bar as u32 as f32, k as f32, 0.7, 0.0];
        }
        for k in 0..5 {
            self.small(kit.block, [-0.36 + 0.18 * k as f32, 1.6, 0.12], NONE, [0.14, 0.12, 0.26], if k == 0 { c.lit } else { c.trim }, 0.4);
        }
        for x in [-1.3, 1.3] {
            self.solid(kit.cube, [x, 1.72, 0.0], NONE, [0.12, 0.44, 0.16], c.trim, 0.6);
        }
        self.solid(kit.block, [0.0, 1.94, 0.0], NONE, [2.74, 0.14, 0.2], c.trim, 0.6);
        self.metal(kit.drum, [1.1, 2.2, -0.22], rz(-30.0), [0.035, 1.5, 0.035], c.trim);
    }

    fn cassette(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        self.solid(kit.block, [0.0, 0.86, 0.0], NONE, [2.7, 1.72, 0.34], c.shell, 0.45);
        let label = if near(c.trim, c.shell) { c.lit } else { c.trim };
        self.small(kit.cube, [0.0, 1.06, 0.17], NONE, [2.36, 0.98, 0.02], label, 0.1);
        self.small(kit.cube, [0.0, 0.66, 0.185], NONE, [2.36, 0.11, 0.02], c.lit, 0.1);
        self.small(kit.cube, [0.0, 0.79, 0.185], NONE, [2.36, 0.07, 0.02], c.lit2, 0.1);
        let ink = if luma(label) > 0.2 { [0.015; 3] } else { [0.9; 3] };
        let title = self.b.title();
        let small = self.b.film.typo.key;
        self.words(&title, small, [0.0, 1.37, 0.2], NONE, 2.1, 0.17, ink, 0.6);
        self.small(kit.block, [0.0, 0.98, 0.19], NONE, [1.5, 0.42, 0.04], c.dark, 0.9);
        for x in [-0.5, 0.5] {
            self.small(kit.drum, [x, 0.98, 0.205], rx(90.0), [0.36, 0.04, 0.36], [0.05, 0.04, 0.035], 0.4);
            self.small(kit.rings[2], [x, 0.98, 0.235], NONE, [0.24, 0.24, 0.04], [0.8, 0.79, 0.76], 0.4).act = [Moves::Roll as u32 as f32, 0.3, 0.0, -2.4];
        }
        self.small(kit.block, [0.0, 0.22, 0.05], NONE, [1.7, 0.4, 0.4], mul(c.shell, 0.7), 0.4);
        for (x, y) in [(-1.24, 1.6), (1.24, 1.6), (-1.24, 0.14), (1.24, 0.14)] {
            self.small(kit.drum, [x, y, 0.17], rx(90.0), [0.1, 0.03, 0.1], c.trim, 0.8);
        }
    }

    fn television(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let (at, turn, k) = (self.to([0.0, 1.36, 0.0]), self.turn, self.k);
        self.b.television(at, turn, 2.4 * k, 1.9 * k);
        for (x, z) in [(-0.8, 0.35), (0.8, 0.35), (-0.8, -0.35), (0.8, -0.35)] {
            self.solid(kit.drum, [x * 1.06, 0.2, z], rz(x * 14.0), [0.09, 0.5, 0.09], c.trim, 0.4);
        }
        for s in [-1.0, 1.0] {
            self.metal(kit.drum, [s * 0.32, 2.72, 0.0], rz(-s * 30.0), [0.035, 1.05, 0.035], c.trim);
            self.small(kit.ball, [s * 0.59, 3.18, 0.0], NONE, [0.09; 3], c.lit, 0.5);
        }
    }

    fn amp(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        self.solid(kit.block, [0.0, 0.92, 0.0], NONE, [1.95, 1.8, 0.95], c.shell, 0.2);
        let cloth = if c.flat { c.dark } else { [0.035, 0.034, 0.033] };
        self.small(kit.cube, [0.0, 0.92, 0.47], NONE, [1.68, 1.54, 0.03], cloth, 0.0);
        for (x, y) in [(-0.4, 0.54), (0.4, 0.54), (-0.4, 1.3), (0.4, 1.3)] {
            self.small(kit.drum, [x, y, 0.485], rx(90.0), [0.68, 0.02, 0.68], mul(cloth, 1.7), 0.1).act = [Moves::Swell as u32 as f32, 0.0, 0.04, 0.0];
            self.small(kit.drum, [x, y, 0.495], rx(90.0), [0.24, 0.02, 0.24], cloth, 0.1);
        }
        self.small(kit.frame, [0.0, 0.92, 0.48], NONE, [1.82, 1.68, 0.05], c.trim, 0.4);
        self.solid(kit.block, [0.0, 2.2, 0.0], NONE, [1.95, 0.74, 0.8], c.shell, 0.2);
        let gold = if c.flat { c.lit } else { mul(GOLD, 0.45) };
        self.small(kit.cube, [0.0, 2.05, 0.4], NONE, [1.7, 0.26, 0.02], gold, 0.6);
        for k in 0..7 {
            self.small(kit.drum, [-0.7 + 0.19 * k as f32, 2.05, 0.43], rx(90.0), [0.12, 0.07, 0.12], c.dark, 0.6);
        }
        self.lamp(kit.ball, [0.76, 2.05, 0.43], NONE, [0.1; 3], [1.0, 0.09, 0.05], 1.6, 0.9);
        self.halo([0.76, 2.05, 0.47], 0.6, [1.0, 0.08, 0.04], 0.5);
        let name = self.name();
        self.words(&name, self.b.film.typo.key, [0.0, 2.38, 0.41], NONE, 1.5, 0.22, c.trim, 0.8);
        self.solid(kit.block, [0.0, 2.62, 0.0], NONE, [0.7, 0.08, 0.14], c.dark, 0.4);
    }

    fn guitar(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let lean = rx(-9.0) * rz(7.0);
        let on = |x: f32, y: f32, z: f32| (lean * Vec3::new(x, y, z)).to_array();
        self.solid(kit.guitar, on(0.0, 1.05, 0.0), lean, [1.38, 1.7, 0.2], c.shell, 0.9);
        self.small(kit.plate, on(0.07, 0.98, 0.09), lean * rz(18.0), [0.72, 1.05, 0.03], c.trim, 0.5);
        self.solid(kit.cube, on(0.0, 2.35, 0.1), lean, [0.18, 2.0, 0.1], WOOD, 0.4);
        for k in 0..9 {
            self.small(kit.cube, on(0.0, 1.62 + 1.6 * (1.0 - 0.86f32.powi(k)) / 0.86, 0.155), lean, [0.18, 0.012, 0.012], c.trim, 0.8);
        }
        self.solid(kit.block, on(0.04, 3.52, 0.07), lean * rz(-8.0), [0.3, 0.56, 0.09], c.shell, 0.7);
        for k in 0..6 {
            self.small(kit.drum, on(0.24, 3.32 + 0.075 * k as f32, 0.07), lean * rz(82.0), [0.04, 0.14, 0.04], c.trim, 0.9);
        }
        for y in [0.86, 1.2] {
            self.small(kit.block, on(0.0, y, 0.13), lean, [0.4, 0.13, 0.05], c.dark, 0.4);
        }
        self.metal(kit.block, on(0.0, 0.58, 0.13), lean, [0.42, 0.13, 0.07], c.trim);
        for k in 0..4 {
            self.small(kit.cube, on(-0.06 + 0.04 * k as f32, 1.98, 0.175), lean, [0.008, 2.8, 0.008], [0.75; 3], 0.8);
        }
        for (x, y) in [(0.36, 0.62), (0.45, 0.46)] {
            self.small(kit.drum, on(x, y, 0.13), lean * rx(90.0), [0.11, 0.09, 0.11], c.trim, 0.7);
        }
        // What it leans on.
        for x in [-0.42, 0.42] {
            self.solid(kit.drum, [x, 0.6, -0.42], rx(24.0) * rz(-x * 22.0), [0.05, 1.5, 0.05], c.dark, 0.5);
            self.solid(kit.drum, [x * 0.62, 0.2, 0.1], rx(90.0), [0.05, 0.6, 0.05], c.dark, 0.5);
        }
    }

    fn heart(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let act = [Moves::Swell as u32 as f32, 0.0, 0.09, 0.0];
        if c.flat {
            let body = self.solid(kit.heart, [0.0, 1.25, 0.0], rz(-6.0), [2.4, 2.25, 0.7], c.shell, 0.9);
            body.act = act;
            return;
        }
        self.solid(kit.heart, [0.0, 1.25, 0.0], rz(-6.0), [2.3, 2.15, 0.5], mul(c.lit, 0.3), 0.9).act = act;
        self.lamp(kit.heart, [0.0, 1.25, -0.12], rz(-6.0), [2.55, 2.4, 0.3], c.lit, 1.0, 0.9).act = act;
        self.halo([0.0, 1.25, -0.4], 5.0, c.lit, 0.4);
    }

    fn mic(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        self.solid(kit.drum, [0.0, 0.06, 0.0], NONE, [1.0, 0.12, 1.0], c.dark, 0.6);
        self.metal(kit.drum, [0.0, 1.2, 0.0], NONE, [0.08, 2.3, 0.08], c.trim);
        self.metal(kit.drum, [0.0, 1.4, 0.0], NONE, [0.14, 0.2, 0.14], c.trim);
        let tip = rx(-12.0);
        let on = |x: f32, y: f32, z: f32| (Vec3::new(0.0, 2.3, 0.0) + tip * Vec3::new(x, y, z)).to_array();
        // The head: a chrome shell with ribs, and a band about it.
        self.metal(kit.block, on(0.0, 0.42, 0.0), tip, [0.74, 1.02, 0.56], c.trim);
        self.small(kit.ball, on(0.0, 0.46, 0.0), tip, [0.68, 1.12, 0.66], c.dark, 0.3);
        for k in 0..5 {
            let x = -0.26 + 0.13 * k as f32;
            let deep = (0.36 - x * x * 1.4).max(0.0).sqrt() * 1.18;
            self.metal(kit.block, on(x, 0.46, 0.0), tip, [0.05, 1.02 - x.abs() * 0.5, deep], c.trim);
        }
        self.metal(kit.block, on(0.0, 0.36, 0.0), tip, [0.78, 0.13, 0.7], c.trim);
        self.lamp(kit.cube, on(0.0, 0.36, 0.36), tip, [0.3, 0.05, 0.02], c.lit, 0.9, 0.7);
    }

    fn mirror_ball(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let (light, shade) = if c.flat { (c.trim, c.shell) } else { ([0.95; 3], mix([0.2; 3], c.lit2, 0.3)) };
        let ball = self.solid(kit.ball, [0.0, 1.0, 0.0], NONE, [2.0; 3], light, 1.0);
        ball.side = [shade[0], shade[1], shade[2], 0.0];
        ball.mat = [Stuff::Checks as u32 as f32, 1.0, if c.flat { 0.4 } else { 0.0 }, 0.0];
        ball.fx[2] = 30.0;
        ball.act = [Moves::Turn as u32 as f32, 0.0, 0.0, 0.35];
        self.small(kit.drum, [0.0, 2.04, 0.0], NONE, [0.3, 0.16, 0.3], c.dark, 0.7);
        let (at, turn, k) = (self.to([0.0, 2.1, 0.0]), self.turn, self.k);
        let line = mul(c.trim, 0.5);
        self.b.solid(kit.cube, How::SET, at + Vec3::Y * 12.0 * k, turn, Vec3::new(0.02 * k, 24.0 * k, 0.02 * k), line, line, Stuff::Matte, 0.0);
        // Where it throws the light back at the reader.
        for i in 0..7 {
            let a = (i as f32 * 2.399 + 0.4).sin_cos();
            let r = 0.25 + 0.62 * ((i * 5 % 7) as f32 / 7.0);
            let p = [a.0 * r, 1.0 + a.1 * r, (1.0 - r * r).max(0.0).sqrt() + 0.06];
            let (at, size) = (self.to(p), self.k * (0.5 + 0.35 * (i % 3) as f32));
            let light = if i % 2 == 0 { [1.0; 3] } else { c.lit };
            let glint = self.b.air(Air::Glint, kit.quad, How::CLEAR, at, self.turn, Vec3::splat(size), light, 0.9, 1.0);
            glint.act = [Moves::Swell as u32 as f32, 0.0, 0.7, 0.0];
        }
    }

    fn palm(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let (bark, leaf) = if c.flat { (c.dark, c.shell) } else { ([0.02, 0.018, 0.016], mix([0.012, 0.02, 0.014], mul(c.lit2, 0.08), 0.5)) };
        let bend = if self.b.rng.chance(0.5) { 1.0 } else { -1.0 };
        let at = |k: f32| Vec3::new(bend * 0.95 * k * k, 4.5 * k, 0.0);
        let n = 7;
        for i in 0..n {
            let (a, b) = (at(i as f32 / n as f32), at((i + 1) as f32 / n as f32));
            let turn = Quat::from_rotation_arc(Vec3::Y, (b - a).normalize());
            let w = 0.34 - 0.024 * i as f32;
            self.solid(kit.drum, ((a + b) * 0.5).to_array(), turn, [w, a.distance(b) * 1.08, w], bark, 0.1);
        }
        let top = at(1.0);
        let n = 11;
        for i in 0..n {
            let round = i as f32 / n as f32 * 360.0 + self.b.rng.range(-10.0, 10.0);
            let pitch = [34.0, 6.0, -20.0][i % 3];
            let long = self.b.rng.range(1.75, 2.2);
            let tone = mul(leaf, self.b.rng.range(0.75, 1.15));
            let body = self.solid(kit.frond, top.to_array(), ry(round) * rz(pitch), [long, 1.9, 1.7], tone, 0.35);
            body.act = [Moves::Swing as u32 as f32, i as f32, 0.05, 1.1];
        }
        for x in [-0.12, 0.1, 0.0] {
            self.small(kit.ball, [top.x + x, top.y - 0.12, 0.12 - x.abs()], NONE, [0.24; 3], if c.flat { c.lit } else { bark }, 0.3);
        }
    }

    fn cactus(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let skin = if c.flat { c.shell } else { mul(c.shell, 1.2) };
        let mut limb = |x: f32, y0: f32, y1: f32, w: f32| {
            self.solid(kit.drum, [x, (y0 + y1) * 0.5, 0.0], NONE, [w, y1 - y0, w], skin, 0.25);
            self.solid(kit.ball, [x, y1, 0.0], NONE, [w; 3], skin, 0.25);
        };
        limb(0.0, 0.0, 2.7, 0.66);
        limb(-0.86, 1.25, 2.2, 0.42);
        limb(0.82, 1.65, 2.45, 0.38);
        self.solid(kit.ball, [-0.86, 1.25, 0.0], NONE, [0.42; 3], skin, 0.25);
        self.solid(kit.ball, [0.82, 1.65, 0.0], NONE, [0.38; 3], skin, 0.25);
        self.solid(kit.drum, [-0.45, 1.25, 0.0], rz(90.0), [0.42, 0.85, 0.42], skin, 0.25);
        self.solid(kit.drum, [0.42, 1.65, 0.0], rz(90.0), [0.38, 0.8, 0.38], skin, 0.25);
        // Its spines, in rows, and a flower or two.
        for k in 0..7 {
            let y = 0.35 + 0.36 * k as f32;
            for x in [-0.16, 0.02, 0.2] {
                let z = (0.33f32 * 0.33 - x * x).max(0.0).sqrt();
                self.small(kit.cube, [x, y + 0.1 * (x * 9.0).sin(), z], rz(x * 90.0), [0.018, 0.12, 0.05], c.trim, 0.2);
            }
        }
        self.solid(kit.ball, [0.1, 3.04, 0.1], NONE, [0.26, 0.2, 0.26], c.lit, 0.4);
        self.solid(kit.ball, [-0.86, 2.44, 0.05], NONE, [0.19, 0.15, 0.19], c.lit, 0.4);
        self.small(kit.ball, [0.0, 0.0, 0.0], NONE, [2.0, 0.24, 1.6], mul(c.shell, 0.6), 0.0);
    }

    fn pads(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        self.solid(kit.block, [0.0, 0.42, -0.15], NONE, [1.3, 0.84, 0.7], c.dark, 0.3);
        let tip = rx(56.0);
        let on = |x: f32, y: f32, z: f32| (Vec3::new(0.0, 1.2, 0.05) + tip * Vec3::new(x, y, z)).to_array();
        self.solid(kit.block, on(0.0, 0.0, 0.0), tip, [2.5, 0.28, 2.0], c.shell, 0.4);
        for i in 0..16 {
            let (x, z) = (0.0 + 0.32 * (i % 4) as f32, -0.18 + 0.32 * (i / 4) as f32);
            // The ones the beat plays.
            let hit = i * 7 % 5 == 0;
            if hit {
                self.lamp(kit.block, on(x, 0.17, z), tip, [0.27, 0.1, 0.27], if i % 2 == 0 { c.lit } else { c.lit2 }, 0.8, 1.0);
            } else {
                self.small(kit.block, on(x, 0.17, z), tip, [0.27, 0.1, 0.27], c.trim, 0.1);
            }
        }
        self.small(kit.cube, on(-0.62, 0.15, -0.58), tip, [0.92, 0.04, 0.5], c.dark, 0.8);
        self.lamp(kit.cube, on(-0.62, 0.17, -0.58), tip, [0.8, 0.03, 0.38], c.lit2, 0.35, 0.0);
        for k in 0..9 {
            let act = [Moves::Bar as u32 as f32, k as f32, 0.8, 0.0];
            let up = tip * rx(-90.0);
            self.lamp(kit.cube, on(-0.94 + 0.08 * k as f32, 0.2, -0.58), up, [0.05, 0.3, 0.02], c.lit, 0.9, 0.0).act = act;
        }
        for k in 0..4 {
            self.metal(kit.drum, on(0.02 + 0.32 * k as f32, 0.2, -0.66), tip, [0.17, 0.16, 0.17], c.trim);
        }
        for k in 0..6 {
            let (x, z) = (-0.98 + 0.29 * (k % 3) as f32, 0.02 + 0.26 * (k / 3) as f32);
            self.small(kit.block, on(x, 0.16, z), tip, [0.2, 0.07, 0.14], c.dark, 0.4);
        }
        self.metal(kit.drum, on(-0.68, 0.17, 0.7), tip, [0.4, 0.08, 0.4], c.trim);
    }

    fn arcade(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        for x in [-0.8, 0.8] {
            self.solid(kit.cube, [x, 1.72, 0.0], NONE, [0.1, 3.44, 1.3], c.shell, 0.4);
            self.lamp(kit.cube, [x, 1.72, 0.66], NONE, [0.05, 3.44, 0.03], c.lit, 0.9, 0.6);
        }
        self.solid(kit.cube, [0.0, 1.7, -0.25], NONE, [1.5, 3.36, 0.8], c.dark, 0.3);
        self.lamp(kit.cube, [0.0, 3.16, 0.4], NONE, [1.5, 0.46, 0.4], c.lit2, 0.75, 0.2);
        let title = self.b.title();
        let ink = if luma(c.lit2) > 0.18 { [0.012; 3] } else { [0.95; 3] };
        self.words(&title, self.b.film.typo.big, [0.0, 3.16, 0.62], NONE, 1.36, 0.27, ink, 1.0);
        let back = rx(-13.0);
        self.small(kit.cube, [0.0, 2.32, 0.3], back, [1.5, 1.3, 0.08], c.dark, 0.6);
        let layer = self.face();
        self.screen(layer, [0.0, 2.32, 0.37], back, [1.24, 1.02]);
        self.halo([0.0, 2.32, 0.6], 3.4, c.lit, 0.22);
        let tip = rx(16.0);
        self.solid(kit.block, [0.0, 1.5, 0.55], tip, [1.5, 0.16, 0.7], c.shell, 0.4);
        self.small(kit.drum, [-0.45, 1.7, 0.55], tip, [0.05, 0.28, 0.05], c.trim, 0.8);
        self.small(kit.ball, [-0.45, 1.86, 0.59], NONE, [0.18; 3], c.lit, 0.9);
        for k in 0..6 {
            let p = [0.04 + 0.2 * (k % 3) as f32, 1.63 - 0.055 * (k / 3) as f32, 0.45 + 0.19 * (k / 3) as f32];
            self.lamp(kit.drum, p, tip, [0.14, 0.07, 0.14], if k % 2 == 0 { c.lit } else { c.lit2 }, 0.7, 0.5);
        }
        self.small(kit.block, [0.0, 0.78, 0.16], NONE, [0.8, 0.9, 0.06], c.shell, 0.4);
        for x in [-0.17, 0.17] {
            self.lamp(kit.cube, [x, 0.98, 0.2], NONE, [0.12, 0.17, 0.03], [1.0, 0.1, 0.05], 0.8, 0.4);
        }
    }

    fn vending(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        self.solid(kit.block, [0.0, 1.65, 0.0], NONE, [1.8, 3.3, 1.15], c.shell, 0.5);
        let pane = if c.flat { c.trim } else { mix([0.8, 0.88, 1.0], c.lit, 0.25) };
        self.lamp(kit.cube, [-0.2, 1.98, 0.57], NONE, [1.2, 1.94, 0.03], pane, 0.42, 0.0);
        let cans = [c.lit, c.lit2, c.shell, c.dark];
        for row in 0..4 {
            let y = 1.2 + 0.48 * row as f32;
            self.small(kit.cube, [-0.2, y - 0.03, 0.62], NONE, [1.2, 0.05, 0.12], c.dark, 0.4);
            for k in 0..5 {
                let x = -0.66 + 0.23 * k as f32;
                self.small(kit.drum, [x, y + 0.18, 0.62], NONE, [0.17, 0.34, 0.17], cans[(row * 3 + k * 2 + k / 2) % 4], 0.7);
            }
        }
        self.small(kit.cube, [0.66, 1.9, 0.58], NONE, [0.32, 1.7, 0.03], c.dark, 0.5);
        for k in 0..6 {
            self.lamp(kit.block, [0.66, 2.55 - 0.2 * k as f32, 0.6], NONE, [0.18, 0.1, 0.03], if k == 2 { c.lit2 } else { c.lit }, 0.7, 0.0);
        }
        self.small(kit.block, [-0.2, 0.52, 0.57], NONE, [1.1, 0.42, 0.06], c.dark, 0.3);
        let name = self.name();
        self.words(&name, self.b.film.typo.big, [0.0, 3.1, 0.59], NONE, 1.5, 0.2, c.trim, 1.0);
        self.halo([-0.2, 1.98, 0.8], 4.4, pane, 0.24);
    }

    fn candles(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let wax = if c.flat { c.trim } else { [0.5, 0.42, 0.33] };
        for (k, (x, z, h)) in [(0.0, 0.0, 1.05), (-0.42, 0.16, 0.7), (0.4, 0.2, 0.5), (0.16, 0.5, 0.32), (-0.72, -0.2, 0.42), (0.76, -0.12, 0.8), (-0.2, 0.52, 0.22)].into_iter().enumerate() {
            let w = 0.22 + 0.05 * (k % 3) as f32;
            self.solid(kit.drum, [x, h * 0.5, z], NONE, [w, h, w], wax, 0.3);
            self.small(kit.ball, [x, h - 0.02, z], NONE, [w * 1.05, 0.08, w * 1.05], wax, 0.5);
            let act = [Moves::Swell as u32 as f32, 0.0, 0.18, 0.0];
            self.lamp(kit.ball, [x, h + 0.17, z], NONE, [0.09, 0.26, 0.09], [1.0, 0.62, 0.2], 1.7, 0.35).act = act;
            self.halo([x, h + 0.2, z + 0.05], 1.3, [1.0, 0.5, 0.15], 0.5);
        }
        self.halo([0.0, 0.7, 0.2], 4.2, [1.0, 0.42, 0.12], 0.3);
    }

    fn keys(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let tip = rx(34.0);
        let on = |x: f32, y: f32, z: f32| (Vec3::new(0.0, 1.5, 0.0) + tip * Vec3::new(x, y, z)).to_array();
        self.solid(kit.block, on(0.0, 0.0, 0.0), tip, [3.5, 0.3, 1.3], c.shell, 0.5);
        self.small(kit.cube, on(0.0, 0.15, 0.3), tip, [3.2, 0.05, 0.62], [0.82, 0.8, 0.76], 0.6);
        for k in 1..18 {
            self.small(kit.cube, on(-1.6 + 0.178 * k as f32, 0.17, 0.3), tip, [0.014, 0.05, 0.62], [0.02; 3], 0.0);
        }
        for k in 0..17 {
            if [2, 6].contains(&(k % 7)) {
                continue;
            }
            // Pressed on the beat, one after another.
            let body = self.small(kit.block, on(-1.422 + 0.178 * k as f32, 0.22, 0.17), tip, [0.1, 0.1, 0.38], [0.015; 3], 0.7);
            body.act = [Moves::Hop as u32 as f32, k as f32 * 0.31, if k % 3 == 0 { 0.03 } else { 0.0 }, 0.0];
        }
        for k in 0..8 {
            self.metal(kit.drum, on(-0.2 + 0.23 * k as f32, 0.2, -0.36), tip, [0.13, 0.12, 0.13], c.trim);
        }
        self.lamp(kit.cube, on(-1.0, 0.16, -0.36), tip, [0.8, 0.03, 0.26], c.lit, 0.6, 0.3);
        for k in 0..5 {
            self.lamp(kit.cube, on(0.0 + 0.32 * k as f32, 0.16, -0.15), tip, [0.12, 0.03, 0.05], if k % 2 == 0 { c.lit } else { c.lit2 }, 0.9, if k % 2 == 0 { 0.8 } else { 0.0 });
        }
        for z in [-0.35, 0.35] {
            for s in [-1.0, 1.0] {
                self.solid(kit.cube, [0.0, 0.72, z], rz(s * 52.0), [0.11, 2.25, 0.09], c.dark, 0.5);
            }
        }
    }

    fn crate_of(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let wood = if c.flat { c.shell } else { mix(WOOD, mul(c.shell, 1.5), 0.25) };
        for y in [0.24, 0.62] {
            self.solid(kit.cube, [0.0, y, 0.62], NONE, [1.7, 0.3, 0.07], wood, 0.1);
            for x in [-0.82, 0.82] {
                self.solid(kit.cube, [x, y, 0.0], NONE, [0.07, 0.3, 1.2], wood, 0.1);
            }
        }
        for x in [-0.78, 0.78] {
            self.solid(kit.cube, [x, 0.42, 0.56], NONE, [0.1, 0.84, 0.1], mul(wood, 0.7), 0.1);
        }
        self.solid(kit.cube, [0.0, 0.42, -0.6], NONE, [1.7, 0.84, 0.07], wood, 0.1);
        for k in 0..8 {
            let lean = rx(-6.0 - 2.4 * k as f32);
            let z = 0.42 - 0.12 * k as f32;
            let layer = self.sleeve(8 - k);
            let body = self.picture(kit.cube, layer, [0.03 * (k as f32 * 2.4).sin(), 0.78 + 0.05 * (k % 3) as f32, z], lean, [1.36, 1.36, 0.035], 0.0);
            body.side = [0.5, 0.48, 0.44, 0.0];
        }
        // One taken out to look at.
        self.picture(kit.cube, 0, [0.62, 0.7, 0.86], ry(-16.0) * rx(-14.0) * rz(-5.0), [1.36, 1.36, 0.04], 0.0);
    }

    fn traffic(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let paint = if c.flat { c.shell } else { mul(mix([1.0, 0.24, 0.03], c.lit, 0.45), 0.55) };
        self.solid(kit.block, [0.0, 0.06, 0.0], NONE, [1.3, 0.12, 1.3], paint, 0.3);
        self.solid(kit.cone, [0.0, 0.92, 0.0], NONE, [1.0, 1.7, 1.0], paint, 0.35);
        for (y, h) in [(0.72, 0.24), (1.12, 0.16)] {
            // As wide as the cone is there, and a little.
            let w = 1.0 * (1.0 - (y - 0.07) / 1.7) + 0.05;
            self.small(kit.drum, [0.0, y, 0.0], NONE, [w, h, w], if c.flat { c.trim } else { [0.7; 3] }, 0.5);
        }
    }

    fn barrier(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        for x in [-1.15, 1.15] {
            for s in [-1.0, 1.0] {
                self.solid(kit.cube, [x, 0.68, s * 0.16], rx(-s * 13.0), [0.11, 1.42, 0.09], c.trim, 0.3);
            }
        }
        let (a, z) = if c.flat { (c.shell, c.trim) } else { (mix([1.0, 0.62, 0.04], c.lit, 0.5), [0.015; 3]) };
        for (y, d) in [(1.12, 0.14), (0.62, 0.26)] {
            let body = self.solid(kit.cube, [0.0, y, d], NONE, [3.1, 0.36, 0.08], a, 0.2);
            body.side = [z[0], z[1], z[2], 0.0];
            body.mat[0] = Stuff::Stripes as u32 as f32;
            body.fx[2] = 9.0;
        }
        self.solid(kit.drum, [-1.15, 1.42, 0.0], NONE, [0.3, 0.1, 0.3], c.dark, 0.4);
        self.lamp(kit.ball, [-1.15, 1.58, 0.0], NONE, [0.28, 0.32, 0.28], [1.0, 0.45, 0.05], 1.3, 1.0);
        self.halo([-1.15, 1.58, 0.2], 1.8, [1.0, 0.4, 0.05], 0.5);
    }

    fn graves(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let stone = if c.flat { mix(c.shell, c.dark, 0.62) } else { mix([0.09, 0.09, 0.1], mul(self.b.tones.air, 0.2), 0.3) };
        let mut slab = |x: f32, z: f32, h: f32, lean: f32| {
            let turn = rz(lean);
            let top = turn * Vec3::Y * h;
            self.solid(kit.cube, [x + top.x * 0.5, top.y * 0.5, z], turn, [0.9, h, 0.2], stone, 0.1);
            self.solid(kit.drum, [x + top.x, top.y, z], turn * rx(90.0), [0.9, 0.2, 0.9], stone, 0.1);
        };
        slab(-0.85, 0.1, 1.05, 5.0);
        slab(0.35, -0.35, 1.3, -3.0);
        // A cross.
        let turn = rz(-6.0);
        self.solid(kit.cube, [1.2, 0.95, 0.3], turn, [0.2, 1.95, 0.2], stone, 0.1);
        self.solid(kit.cube, [1.25, 1.36, 0.3], turn, [0.98, 0.2, 0.2], stone, 0.1);
        self.small(kit.ball, [0.1, -0.02, 0.1], NONE, [3.2, 0.3, 1.7], mul(stone, 0.5), 0.0);
        if !c.flat {
            for (x, z) in [(-0.3, 0.6), (0.75, 0.55)] {
                self.lamp(kit.ball, [x, 0.36, z], NONE, [0.08, 0.2, 0.08], [1.0, 0.6, 0.2], 1.6, 0.3);
                self.solid(kit.drum, [x, 0.15, z], NONE, [0.14, 0.3, 0.14], [0.4, 0.34, 0.28], 0.2);
                self.halo([x, 0.36, z + 0.05], 1.4, [1.0, 0.5, 0.15], 0.5);
            }
        }
    }

    fn tree(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let bark = if c.flat { c.dark } else { [0.02, 0.017, 0.015] };
        let bloom = if c.flat { c.shell } else { mul(c.lit2, 0.42) };
        let mut boughs: Vec<(Vec3, Vec3, f32)> = vec![(Vec3::ZERO, Vec3::new(0.12, 1.7, 0.0), 0.32)];
        let mut ends: Vec<Vec3> = Vec::new();
        let fork = Vec3::new(0.12, 1.7, 0.0);
        for i in 0..5 {
            let a = i as f32 * 72.0 + self.b.rng.range(-16.0, 16.0);
            let out = ry(a) * Vec3::new(self.b.rng.range(0.7, 1.15), self.b.rng.range(0.95, 1.5), 0.0);
            let end = fork + out;
            boughs.push((fork - Vec3::Y * 0.1, end, 0.17));
            for s in [-1.0, 1.0] {
                let twig = end + ry(a + s * 38.0) * Vec3::new(self.b.rng.range(0.4, 0.7), self.b.rng.range(0.35, 0.8), 0.0);
                boughs.push((end, twig, 0.08));
                ends.push(twig);
            }
        }
        for (a, b, w) in boughs {
            let turn = Quat::from_rotation_arc(Vec3::Y, (b - a).normalize_or(Vec3::Y));
            self.solid(kit.drum, ((a + b) * 0.5).to_array(), turn, [w, a.distance(b) * 1.06, w], bark, 0.05);
        }
        // Bare where it is bleak.
        if self.b.film.mood.dark() && !c.flat {
            return;
        }
        for (k, p) in ends.into_iter().enumerate() {
            let s = self.b.rng.range(0.75, 1.15);
            let tone = mul(bloom, 0.8 + 0.12 * (k % 4) as f32);
            self.solid(kit.ball, p.to_array(), NONE, [s * 1.15, s * 0.85, s], tone, 0.05);
        }
    }

    fn pole(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let wood = if c.flat { c.dark } else { [0.03, 0.024, 0.02] };
        self.solid(kit.drum, [0.0, 3.0, 0.0], NONE, [0.2, 6.0, 0.2], wood, 0.05);
        for (y, w) in [(5.5, 2.5), (4.9, 1.9)] {
            self.solid(kit.cube, [0.0, y, 0.08], NONE, [w, 0.15, 0.13], wood, 0.05);
            for x in [-0.44, -0.24, 0.24, 0.44] {
                self.small(kit.drum, [x * w, y + 0.15, 0.08], NONE, [0.1, 0.16, 0.1], c.trim, 0.7);
            }
        }
        self.solid(kit.drum, [0.32, 4.1, 0.1], NONE, [0.4, 0.62, 0.4], wood, 0.2);
    }

    fn photos(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let n = self.b.film.photos();
        for (k, (p, turn, w, h)) in [([-0.35, 1.75, 0.0], ry(8.0) * rx(-5.0), 2.2, 2.9), ([1.05, 1.2, -0.5], ry(-14.0) * rx(-6.0), 1.6, 2.0)].into_iter().enumerate() {
            let layer = if n > 0 { 1 + (k + self.b.rng.below(n)) % n } else { 0 };
            let (paper, ink) = if k == 0 { (c.trim, c.shell) } else { (c.lit, c.dark) };
            let (paper, ink) = if luma(paper) > luma(ink) { (paper, ink) } else { (ink, paper) };
            // The dark of a night's own colour, not a black hole.
            let ink = if c.flat { ink } else { mul(ink, 0.7) };
            let back = Vec3::from(p) - turn * Vec3::Z * 0.06;
            self.solid(kit.cube, back.to_array(), turn, [w + 0.1, h + 0.1, 0.1], mul(ink, 0.8), 0.1);
            let shown = self.b.shown(layer, w / h);
            let body = self.small(kit.quad, p, turn, [w, h, 1.0], paper, 0.0);
            body.color = [paper[0], paper[1], paper[2], 0.0];
            body.side = [ink[0], ink[1], ink[2], 0.0];
            body.mat = [Stuff::Dots as u32 as f32, 0.0, if c.flat { 0.9 } else { 0.5 }, 0.0];
            body.fx = [0.0, h * 11.0, layer as f32, k as f32 * 3.7];
            body.act = shown;
            for x in [-0.4, 0.4] {
                let foot = Vec3::new(p[0] + x * w, 0.45, p[2] - 0.35);
                self.solid(kit.cube, foot.to_array(), turn * rx(18.0), [0.08, 1.2, 0.08], c.dark, 0.2);
            }
        }
    }

    fn phone(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        self.solid(kit.block, [0.0, 0.24, 0.0], NONE, [1.9, 0.46, 1.5], c.shell, 0.7);
        let tip = rx(48.0);
        let on = |x: f32, y: f32, z: f32| (Vec3::new(0.0, 0.56, 0.18) + tip * Vec3::new(x, y, z)).to_array();
        self.solid(kit.block, on(0.0, 0.0, 0.0), tip, [1.4, 0.44, 1.15], c.shell, 0.7);
        self.small(kit.drum, on(0.0, 0.25, 0.0), tip, [1.06, 0.09, 1.06], c.trim, 0.5);
        for k in 0..10 {
            let (s, r) = ((k as f32 * 30.0 + 50.0).to_radians().sin_cos(), 0.385);
            self.small(kit.drum, on(s.0 * r, 0.3, -s.1 * r), tip, [0.17, 0.02, 0.17], c.dark, 0.4);
        }
        self.small(kit.drum, on(0.0, 0.3, 0.0), tip, [0.42, 0.04, 0.42], c.lit, 0.5);
        // The receiver, now and then off the hook with the beat.
        let act = [Moves::Hop as u32 as f32, 0.0, 0.05, 0.0];
        self.solid(kit.block, [0.0, 1.2, -0.3], NONE, [1.8, 0.22, 0.3], c.shell, 0.8).act = act;
        for x in [-0.82, 0.82] {
            self.solid(kit.drum, [x, 1.06, -0.26], rx(14.0), [0.5, 0.32, 0.5], c.shell, 0.8).act = act;
        }
        for k in 0..9 {
            let a = k as f32 / 8.0;
            self.small(kit.donut, [-1.02 - 0.1 * (a * 3.0).sin(), 0.95 - 0.78 * a, -0.2 + 0.3 * a], rx(70.0), [0.14, 0.14, 0.2], c.dark, 0.5);
        }
    }

    fn drums(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let skin = [0.72, 0.7, 0.66];
        self.solid(kit.drum, [0.0, 0.86, 0.0], rx(90.0), [1.7, 0.85, 1.7], c.shell, 0.8);
        self.small(kit.drum, [0.0, 0.86, 0.43], rx(90.0), [1.55, 0.02, 1.55], skin, 0.2).act = [Moves::Swell as u32 as f32, 0.0, 0.015, 0.0];
        self.small(kit.hoop, [0.0, 0.86, 0.44], NONE, [1.62, 1.62, 3.4], c.trim, 0.8);
        let name = self.name();
        self.words(&name, self.b.film.typo.key, [0.0, 0.86, 0.46], NONE, 1.2, 0.3, [0.015; 3], 0.5);
        for (x, y, z, w, h, tip) in [(-0.44, 2.0, 0.05, 0.72, 0.5, 20.0), (0.44, 2.0, 0.05, 0.72, 0.5, 20.0), (1.35, 0.62, 0.15, 0.95, 0.9, 5.0), (-1.3, 0.95, 0.35, 0.8, 0.34, 12.0)] {
            let turn = rx(tip);
            self.solid(kit.drum, [x, y, z], turn, [w, h, w], c.shell, 0.8);
            let top = Vec3::new(x, y, z) + turn * Vec3::Y * (h * 0.5 + 0.01);
            self.small(kit.drum, top.to_array(), turn, [w * 0.95, 0.02, w * 0.95], skin, 0.2);
        }
        self.solid(kit.drum, [-1.3, 0.4, 0.3], NONE, [0.07, 0.8, 0.07], c.trim, 0.8);
        for (x, y, z, w) in [(-1.45, 2.35, -0.25, 1.25), (1.45, 2.5, -0.3, 1.35)] {
            self.metal(kit.drum, [x, y, z], rx(14.0) * rz(-x * 5.0), [w, 0.03, w], GOLD);
            self.solid(kit.drum, [x, y * 0.5, z], NONE, [0.05, y, 0.05], c.trim, 0.8);
        }
    }

    fn horn(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let gold = if c.flat { mix(GOLD, c.lit, 0.3) } else { mix(GOLD, c.lit, 0.15) };
        let tip = rz(20.0);
        let on = |x: f32, y: f32, z: f32| (Vec3::new(0.0, 1.55, 0.0) + tip * Vec3::new(x, y, z)).to_array();
        let across = tip * rz(90.0);
        self.metal(kit.drum, on(-0.35, 0.18, 0.0), across, [0.12, 2.4, 0.12], gold);
        self.metal(kit.cone, on(1.22, 0.18, 0.0), across, [1.05, 1.0, 1.05], gold);
        self.metal(kit.cone, on(-1.62, 0.18, 0.0), across, [0.24, 0.26, 0.24], gold);
        self.metal(kit.drum, on(0.0, -0.32, 0.0), across, [0.12, 1.5, 0.12], gold);
        for x in [-0.75, 0.75] {
            self.metal(kit.donut, on(x, -0.07, 0.0), tip, [0.42, 0.44, 0.38], gold);
        }
        for k in 0..3 {
            let x = -0.22 + 0.22 * k as f32;
            self.metal(kit.drum, on(x, -0.06, 0.0), tip, [0.17, 0.72, 0.17], gold);
            let body = self.metal(kit.drum, on(x, 0.42, 0.0), tip, [0.12, 0.14, 0.12], c.trim);
            body.act = [Moves::Hop as u32 as f32, k as f32 * 0.33, 0.06, 0.0];
        }
        self.solid(kit.drum, [0.0, 0.6, 0.0], NONE, [0.07, 1.2, 0.07], c.dark, 0.5);
        self.solid(kit.drum, [0.0, 0.05, 0.0], NONE, [0.9, 0.1, 0.9], c.dark, 0.5);
    }

    fn flowers(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let stem = if c.flat { c.dark } else { [0.012, 0.03, 0.018] };
        for (k, (x, z, h, s)) in [(0.0, 0.1, 2.4, 1.0), (-0.75, 0.0, 1.8, 0.85), (0.8, -0.1, 1.95, 0.8), (-0.35, 0.45, 1.15, 0.65), (0.45, 0.5, 1.0, 0.6)].into_iter().enumerate() {
            let turn = ry(x * -14.0) * rx(-10.0 - 4.0 * k as f32) * rz(x * 10.0);
            self.solid(kit.drum, [x * 0.8, h * 0.5, z], rz(-x * 6.0), [0.07, h, 0.07], stem, 0.1);
            let (petal, heart) = match k % 3 {
                0 => (c.shell, c.lit),
                1 => (c.lit, c.trim),
                _ => (c.trim, c.lit2),
            };
            let shine = if c.flat { 1.0 } else { 0.55 };
            let (petal, heart) = (mul(petal, shine), mul(heart, shine));
            let head = Vec3::new(x, h, z);
            let act = [Moves::Swell as u32 as f32, 0.0, 0.06, 0.0];
            for i in 0..8 {
                let round = rz(i as f32 * 45.0 + 9.0 * k as f32);
                let p = head + turn * round * Vec3::new(0.0, 0.42 * s, 0.0);
                self.solid(kit.ball, p.to_array(), turn * round, [0.36 * s, 0.6 * s, 0.1 * s], petal, 0.2).act = act;
            }
            let p = head + turn * Vec3::Z * 0.05;
            self.solid(kit.ball, p.to_array(), turn, [0.4 * s, 0.4 * s, 0.24 * s], heart, 0.3).act = act;
        }
        for (x, y, turn) in [(-0.16, 0.9, 50.0), (0.24, 1.2, -46.0), (-0.72, 0.7, 48.0)] {
            self.solid(kit.ball, [x, y, 0.1], rz(turn), [0.2, 0.75, 0.05], stem, 0.2);
        }
    }

    fn parasol(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let tip = rz(9.0);
        let on = |x: f32, y: f32, z: f32| (tip * Vec3::new(x, y, z)).to_array();
        self.solid(kit.drum, on(0.0, 1.55, 0.0), tip, [0.08, 3.1, 0.08], c.trim, 0.4);
        let stripes = |body: &mut Body, z: [f32; 3], n: f32| {
            body.side = [z[0], z[1], z[2], 0.0];
            body.mat[0] = Stuff::Stripes as u32 as f32;
            body.fx[2] = n;
        };
        let body = self.solid(kit.cone, on(0.0, 2.75, 0.0), tip, [3.7, 0.95, 3.7], c.shell, 0.15);
        stripes(body, c.trim, 10.0);
        self.small(kit.ball, on(0.0, 3.25, 0.0), NONE, [0.16; 3], c.lit, 0.5);
        let body = self.solid(kit.ball, [1.0, 0.42, 0.75], rz(24.0), [0.84; 3], c.lit, 0.7);
        stripes(body, c.trim, 6.0);
        body.act = [Moves::Hop as u32 as f32, 0.0, 0.14, 0.0];
    }

    fn car(&mut self) {
        let kit = *self.b.kit;
        let c = self.coat;
        let paint = if c.flat { c.shell } else { mix(c.shell, mul(c.lit, 0.12), 0.5) };
        self.solid(kit.block, [0.0, 0.56, 0.0], NONE, [1.98, 0.52, 4.5], paint, 0.95);
        self.solid(kit.block, [0.0, 0.95, -0.35], NONE, [1.62, 0.52, 2.2], c.dark, 1.0);
        self.solid(kit.block, [0.0, 1.22, -0.45], NONE, [1.44, 0.07, 1.4], paint, 0.95);
        // Pillars and the slope of its back window.
        for x in [-0.74, 0.74] {
            self.solid(kit.cube, [x, 0.98, 0.52], rx(-58.0), [0.08, 0.86, 0.06], paint, 0.9);
            self.solid(kit.cube, [x * 0.95, 0.9, 2.02], NONE, [0.07, 0.2, 0.2], paint, 0.9);
        }
        self.solid(kit.block, [0.0, 1.02, 2.05], NONE, [1.86, 0.06, 0.34], paint, 0.95);
        // Its tail, lights across it.
        self.small(kit.cube, [0.0, 0.64, 2.25], NONE, [1.8, 0.24, 0.02], c.dark, 0.9);
        let red = mix([1.0, 0.03, 0.02], c.lit, if c.flat { 0.8 } else { 0.25 });
        for x in [-0.62, 0.62] {
            for d in [-0.17, 0.0, 0.17] {
                self.lamp(kit.cube, [x + d, 0.65, 2.27], NONE, [0.13, 0.15, 0.02], red, 1.5, 0.5);
            }
            self.halo([x, 0.65, 2.4], 2.4, red, 0.42);
            self.small(kit.drum, [x * 1.1, 0.24, 2.24], rx(90.0), [0.13, 0.2, 0.13], c.trim, 0.9);
        }
        self.lamp(kit.cube, [0.0, 0.65, 2.27], NONE, [0.72, 0.03, 0.02], red, 1.2, 0.5);
        self.small(kit.block, [0.0, 0.38, 2.2], NONE, [1.98, 0.2, 0.24], c.dark, 0.6);
        self.small(kit.cube, [0.0, 0.41, 2.33], NONE, [0.66, 0.19, 0.02], [0.62, 0.6, 0.55], 0.3);
        let title: String = self.b.title().chars().filter(|c| c.is_alphanumeric() || *c == ' ').take(9).collect();
        self.words(title.trim(), self.b.film.typo.big, [0.0, 0.41, 2.345], NONE, 0.58, 0.11, [0.015; 3], 0.5);
        for x in [-0.94, 0.94] {
            for z in [-1.42, 1.38] {
                self.solid(kit.drum, [x, 0.36, z], rz(90.0), [0.72, 0.28, 0.72], [0.012; 3], 0.2);
                self.metal(kit.drum, [x * 1.02, 0.36, z], rz(90.0), [0.42, 0.28, 0.42], c.trim);
            }
        }
        // Light from under it.
        if !c.flat {
            let (at, size) = (self.to([0.0, 0.05, 0.0]), Vec3::new(4.2, 6.6, 1.0) * self.k);
            let turn = self.turn * rx(-90.0);
            self.b.air(Air::Glow, kit.quad, How::CLEAR, at, turn, size, c.lit2, 0.75, 1.0);
        }
    }
}

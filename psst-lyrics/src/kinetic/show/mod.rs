//! Plays a film in three dimensions. The song's parts are acts, each in a world of its own;
//! each line stands somewhere in that world as solid type; and one camera goes from line to
//! line as they are sung. Everything follows from the song time, so it can be entered
//! anywhere and paused anywhere.

mod apart;
mod arena;
mod asides;
mod camera;
mod cast;
mod clay;
pub mod crew;
mod danced;
mod desk;
mod direct;
mod folk;
mod gear;
mod kit;
mod letters;
mod motion;
mod night;
mod onair;
mod pads;
mod places;
mod play;
mod printed;
mod sight;
pub mod singers;
mod staging;
mod station;
mod still;
mod sung;
mod takes;
mod walk;
mod watch;
mod world;

use std::{
    ops::ControlFlow,
    sync::Arc,
    time::{Duration, Instant},
};

use glam::{Mat4, Vec3};

pub use self::crew::wake;
use self::{
    camera::Pose,
    cast::{cast, Act, Cast, World},
    crew::Crew,
    kit::Kit,
    letters::{Letters, Make},
    motion::{either, into, out, sat, smooth},
    play::Now,
    singers::Steps,
    staging::{audition, Stager, Staging},
    station::{above, between, flown, Carry, Come, Piece, Prop, Station, Travel},
    world::{luma, mix, mul, Builder, Rig, Tones},
};
use super::{
    art,
    director::Rng,
    film::*,
    genre::{Genre, Tint},
    music::{Music, Source},
    palette,
};
use crate::{
    space::{Baked, Body, Camera, Engine, Figure, Frame, Globals, List, MeshId, Post, Tally},
    text::TextEngine,
    GpuTimer,
};

/// How the reader likes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// How much things move, 0.25 to 1.5.
    pub intensity: f32,
    /// Fades instead of flying, no camera moves.
    pub reduce_motion: bool,
    /// No white flashes or flicker.
    pub no_flashes: bool,
    /// Film grain over everything.
    pub grain: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            intensity: 1.0,
            reduce_motion: false,
            no_flashes: false,
            grain: true,
        }
    }
}

/// How soon the picture next changes, for the frame pacing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// Song time until which things move fast: every frame counts.
    pub fast_until: f32,
    /// Song time when something next starts moving fast.
    pub next: f32,
    /// Frames a second that show what drifts slowly in between; none when nothing does.
    pub drift: f32,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            fast_until: f32::MAX,
            next: 0.0,
            drift: 30.0,
        }
    }
}

/// The shot playing at `t`: the last one that has started.
pub fn current_shot(shots: &[Shot], t: f32) -> usize {
    shots.partition_point(|s| s.start <= t).saturating_sub(1)
}

/// sRGB to linear light.
pub fn linear(c: [f32; 3]) -> [f32; 3] {
    c.map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
}

fn encoded(c: [f32; 3]) -> [f32; 3] {
    c.map(|c| {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        }
    })
}

/// How long the picture the smear is measured against lies back.
const SHUTTER: f32 = 1.0 / 50.0;
/// How long a line stays after the camera has left it.
const LINGER: f32 = 1.5;
/// How far ahead letters are cut and worlds are built.
const AHEAD: f32 = 5.0;
/// Time a frame may spend on that.
const BUDGET: Duration = Duration::from_micros(1500);
const WIPE: f32 = 0.66;

/// An act built: its lines in their places, and the world round them.
struct Built {
    act: usize,
    stations: Vec<Station>,
    tones: Tones,
    rig: Rig,
    set: Baked,
    /// What is solid of the set, kept only while somebody checks the staging.
    solids: Vec<(MeshId, Body)>,
}

/// An act on its way, a few steps from being built: its lines stand, and the world is put up
/// round them. All at once would hold up the picture that is on.
struct Making {
    act: usize,
    stations: Vec<Station>,
    /// The lines on a ground of their own, and where they belong among the others.
    away: Vec<(usize, Station)>,
    tones: Tones,
    /// What has to stay clear, and how the camera sees whoever sings.
    clear: Vec<walk::Keep>,
    guests: Vec<sight::Guest>,
    dressed: Option<Dressed>,
}

/// The world of an act before the graphics card has it.
struct Dressed {
    rig: Rig,
    list: List,
    ways: Vec<sight::Way>,
    /// Where each thing that stands about is, with the room it takes.
    wholes: Vec<(Vec3, f32)>,
    /// How many steps it has been through since it was put up.
    steps: u8,
}

/// A frame ready to draw.
struct Still {
    camera: Camera,
    before: Camera,
    globals: Globals,
    post: Post,
    dust: u32,
    floor: bool,
    act: usize,
    /// The world itself is not in the picture: a line stands on a ground of its own.
    apart: bool,
    /// Which picture of a film that keeps still it is, and how far it has taken over.
    over: Option<(u32, f32)>,
}

/// What to play everything in, for whoever looks at it: one world, one staging, one kind of
/// picture with whoever sings, and whether on pages of print.
#[derive(Clone, Copy, Default)]
struct Only {
    world: Option<World>,
    staging: Option<Staging>,
    take: Option<(sung::Kind, sung::Crop)>,
    page: bool,
}

pub struct Show {
    kit: Kit,
    /// The first mesh that belongs to a song rather than to the kit.
    songs: MeshId,
    letters: Letters,
    cast: Cast,
    built: Vec<Built>,
    making: Option<Making>,
    /// The shape of the window the lines are laid out for, and whether calmly.
    aspect: f32,
    calm: bool,
    /// Whether they are laid out for a reader who wants no flashes.
    steady: bool,
    list: List,
    /// What the singers of the film dance, and how they are in the frame laid out last.
    steps: Option<Steps>,
    figures: Vec<Figure>,
    still: Option<Still>,
    /// Which bodies of the list belong to which word, while somebody checks the staging.
    watched: bool,
    marks: Vec<sight::Mark>,
    /// Play everything in one world or one staging, to look at it.
    only: Only,
    pub pace: Pace,
    /// The beat heard as the song plays, for a film made without it, and the one it had when the
    /// last frame was laid out, if it is another.
    pub live: Option<Arc<Music>>,
    was_live: Option<Option<Arc<Music>>>,
    /// How far the music runs ahead of the words.
    pub music_shift: f32,
    /// The song stands still, and with it the camera, however fast it was.
    pub held: bool,
}

impl Show {
    pub fn new(engine: &mut Engine) -> Self {
        let kit = Kit::new(engine);
        Self {
            kit,
            songs: engine.next_mesh(),
            letters: Letters::default(),
            cast: Cast::default(),
            built: Vec::new(),
            making: None,
            aspect: 0.0,
            calm: false,
            steady: false,
            list: List::default(),
            steps: None,
            figures: Vec::new(),
            still: None,
            watched: false,
            marks: Vec::new(),
            only: Only::default(),
            pace: Pace::default(),
            live: None,
            was_live: None,
            music_shift: 0.0,
            held: false,
        }
    }

    /// Gets ready for another film.
    pub fn set_film(&mut self, film: Option<&Film>, engine: &mut Engine) {
        self.unbuild();
        self.still = None;
        self.letters = Letters::default();
        engine.forget_from(self.songs);
        self.kit.crew = film.filter(|f| f.theme.is_some()).map(|_| Crew::new(engine));
        self.steps = None;
        self.figures.clear();
        singers::call(engine, film.map_or(&[], |f| &f.voices));
        self.recast(film);
    }

    /// Lets go of every act that is built or being built.
    fn unbuild(&mut self) {
        self.built.clear();
        self.making = None;
    }

    fn recast(&mut self, film: Option<&Film>) {
        self.unbuild();
        self.cast = film.map(cast).unwrap_or_default();
        if let (true, Some(film)) = (self.calm, film) {
            still::calmed(&mut self.cast, film);
        }
        let Only { world, staging, take, page } = self.only;
        if let Some(world) = world {
            self.cast.acts.iter_mut().for_each(|a| a.world = world);
        }
        if let Some((kind, crop)) = take {
            for plan in self.cast.parts.iter_mut().filter_map(|p| p.plan.as_mut()) {
                plan.all.iter_mut().for_each(|t| (t.kind, t.crop) = (kind, crop));
            }
        }
        if page {
            for (i, p) in self.cast.parts.iter_mut().enumerate().filter(|(_, p)| p.staging == Staging::Sung) {
                (p.apart, p.cut) = (Some((i % 3) as u8), true);
            }
        }
        if let Some(staging) = staging {
            let suits = |p: &cast::Part| if staging.wordless() { p.staging.wordless() && !matches!(p.staging, Staging::Title | Staging::Outro) } else { !p.staging.fixed() };
            for (i, p) in self.cast.parts.iter_mut().enumerate().filter(|(_, p)| suits(p)) {
                p.staging = staging;
                if staging == Staging::Vista {
                    p.key = i;
                    p.apart = None;
                }
                p.apart = staging.apart().then_some(i as u8 % 3).or(p.apart);
            }
        }
    }

    /// Plays everything in one world, in one staging or in one kind of picture with whoever sings
    /// (as `Side Knees`), by name, to look at it; with ` Page` after it, on pages of print.
    pub fn rehearse(&mut self, world: &str, staging: &str) {
        let (staging, page) = staging.strip_suffix(" Page").map_or((staging, false), |s| (s, true));
        self.only = Only {
            world: World::ALL.into_iter().find(|w| format!("{w:?}") == world),
            staging: Staging::ALL.into_iter().find(|s| format!("{s:?}") == staging),
            take: sung::Kind::ALL.into_iter().flat_map(|k| sung::Crop::ALL.map(|c| (k, c))).find(|(k, c)| format!("{k:?} {c:?}") == staging),
            page,
        };
    }

    /// What plays at `t`, for whoever is looking at frames.
    pub fn describe(&self, film: &Film, t: f32) -> String {
        let i = current_shot(&film.shots, t);
        let act = self.act_at(t);
        let st = self.act(act).and_then(|b| b.stations.iter().find(|s| s.shot == i));
        match (self.cast.acts.get(act), self.cast.parts.get(i)) {
            (Some(a), Some(p)) => format!(
                "{}{:?}{}{}{}",
                if p.apart.is_some() { "Apart ".into() } else { format!("{:?} ", a.world) },
                st.map_or(p.staging, |s| s.staging),
                p.plan.map_or(String::new(), |p| p.takes().iter().map(|t| format!(" {}{:?}/{:?}", t.first, t.kind, t.crop)).collect()),
                if p.cut { " cut" } else { "" },
                if st.is_some_and(|s| s.looks.iter().skip(1).any(|l| l.cut)) { " covered" } else { "" },
            ),
            _ => String::new(),
        }
    }

    /// The beat is known otherwise than before.
    pub fn set_live(&mut self, live: Option<Arc<Music>>) {
        let was = std::mem::replace(&mut self.live, live);
        self.was_live.get_or_insert(was);
    }

    /// Goes on with that beat at `t`: whoever dances from where they are, and what is built but
    /// not on yet is built again if its beats are elsewhere now.
    fn renew(&mut self, film: &Film, t: f32) {
        let Some(was) = self.was_live.take() else { return };
        if film.music.source == Source::Audio {
            return;
        }
        let live = self.live.clone();
        let (was, music) = (was.as_deref().unwrap_or(&film.music), live.as_deref().unwrap_or(&film.music));
        let shift = self.music_shift;
        if let Some(mut steps) = self.steps.take() {
            for st in self.built.iter().flat_map(|b| &b.stations) {
                for p in st.places.iter().filter(|p| p.gone(t).is_some()) {
                    steps.settle(was, p, st, t, shift);
                }
            }
            let next = self.steps.insert(steps.renewed(film, was, music, shift, t, &singers::dancers(film)));
            for b in &mut self.built {
                singers::anew(&mut b.stations, &singers::Dance { steps: next, music, shift }, t);
            }
        }
        let on = self.act_at(t);
        let stays = self.cast.acts.get(on + 1).is_some_and(|next| {
            // What is about to come is no longer built again.
            next.start - t < 1.2 || same_beats(was, music, next.start + shift)
        });
        if !stays {
            self.making = None;
        }
        self.built.retain(|b| b.act <= on || stays);
    }

    /// Which singers are in the last frame, and where the joints of their bodies are.
    pub fn joints(&self) -> Vec<(usize, Vec<Vec3>)> {
        self.figures.iter().map(|f| (f.model, singers::joints(f))).collect()
    }

    /// Whether the last frame begins another take.
    pub fn cut(&self) -> bool {
        self.still.as_ref().is_some_and(|s| s.camera.eye == s.before.eye)
    }

    /// Bodies the last frame drew, beside its set.
    pub fn bodies(&self) -> usize {
        self.list.len()
    }

    fn act_at(&self, t: f32) -> usize {
        self.cast.acts.partition_point(|a| a.start <= t).saturating_sub(1)
    }

    fn act(&self, index: usize) -> Option<&Built> {
        self.built.iter().find(|b| b.act == index)
    }

    /// Builds act `index` if it is not there, and lets go of those far from it.
    fn ensure(&mut self, film: &Film, index: usize, on: usize, engine: &mut Engine, text: &mut TextEngine) {
        if self.act(index).is_some() || index >= self.cast.acts.len() {
            return;
        }
        while !self.further(film, index, on, engine, text) {}
    }

    /// Takes one step towards act `index`, and says whether it is there now. None of them holds
    /// a frame up for long.
    fn further(&mut self, film: &Film, index: usize, on: usize, engine: &mut Engine, text: &mut TextEngine) -> bool {
        let act = self.cast.acts[index].clone();
        let made = match self.making.take().filter(|m| m.act == index) {
            Some(making) => self.build(film, &act, making, engine, text),
            None => ControlFlow::Continue(self.stand(film, index, &act, text)),
        };
        match made {
            ControlFlow::Continue(making) => self.making = Some(making),
            ControlFlow::Break(built) => {
                self.built.retain(|b| b.act + 1 >= on && b.act <= on + 1);
                self.built.push(built);
            }
        }
        self.making.is_none()
    }

    /// The first step towards an act: its lines, and whoever sings them, in their places.
    fn stand(&mut self, film: &Film, index: usize, act: &Act, text: &mut TextEngine) -> Making {
        text.speak(film.tongue);
        let live = self.live.clone().filter(|_| film.music.source != Source::Audio);
        let tones = tones(act.world, film, &film.shots[act.shots.start], None);
        let parts = &self.cast.parts[act.shots.clone()];
        let mut stations = Vec::with_capacity(act.shots.len());
        let mut was = tones;
        for (k, i) in act.shots.clone().enumerate() {
            let part = parts[k];
            let shot = match &live {
                Some(live) if live.source == Source::Audio => retimed(&film.shots[i], live, self.music_shift),
                _ => film.shots[i].clone(),
            };
            let apart = part.apart.map(|k| self::ground(film, act.world, &shot, was, k, act.seed));
            let heavy = part.staging == Staging::Heavy && apart.is_none();
            // A plain cove changes its colour from line to line; other worlds keep theirs.
            let own = if let Some((paint, other)) = &apart {
                apart::tones(paint, other)
            } else if heavy {
                heavy_tones(film, &shot)
            } else if act.world == World::Studio {
                self::tones(act.world, film, &shot, Some(was))
            } else {
                tones
            };
            if !heavy && apart.is_none() {
                was = own;
            }
            let style = match &apart {
                Some((paint, other)) => {
                    let hard = shot.energy > 0.4 && !matches!(film.look, Look::Dream | Look::Editorial | Look::Film);
                    apart::style(world::style(World::Studio, film, &own, part.seed, shot.energy), paint, other, hard, part.seed)
                }
                None => world::style(act.world, film, &own, part.seed, shot.energy),
            };
            let mut stager = Stager {
                film,
                shot: &shot,
                text,
                letters: &mut self.letters,
                kit: &self.kit,
                style,
                aspect: self.aspect,
                seed: part.seed,
                key: part.key,
                tones: own,
                apart,
                covered: part.covered && !self.calm,
                steady: self.steady || self.calm,
                calm: self.calm,
                world: act.world,
                share: singers::share(film, i, part.staging, act.role, part.seed, self.aspect, barred(film, act, index, self.aspect)),
                plan: part.plan.map(|p| sung::Plan { barred: barred(film, act, index, self.aspect), ..p }),
            };
            let until = film.shots.get(i + 1).map_or(film.duration, |s| s.start).max(shot.start + 0.3);
            let (mut st, staging) = audition(&mut stager, part.staging, act.world, until);
            // Where there is no way round it for the camera, or somebody stands beside it, it
            // turns on a table, and now and then where there is.
            st.table = matches!(staging, Staging::Ring | Staging::Cube)
                && (st.share.is_some() || st.apart.is_some() || !matches!(act.world, World::Studio | World::Water | World::Sky | World::Blocks) || motion::rand(part.seed, 90) < 0.4);
            st.staging = staging;
            if act.world == World::Wall && st.apart.is_none() {
                // There is no room behind it: what echoes, echoes close by.
                for p in &mut st.pieces {
                    p.trail.1.z *= 0.22;
                }
            }
            stager.throw_in(&mut st, until);
            st.shot = i;
            st.pounce = part.pounce;
            st.tones = own;
            st.dark = if heavy { 1.0 } else { 0.0 };
            stations.push(st);
        }
        // Each line stays until the next one starts, whatever the shot said.
        for k in 1..stations.len() {
            let next = stations[k].start;
            stations[k - 1].end = next;
        }
        // Lines on a ground of their own are not in the world: the walk goes on past them.
        let mut away: Vec<(usize, Station)> = Vec::new();
        let mut here: Vec<Station> = Vec::with_capacity(stations.len());
        let mut parts_here = Vec::with_capacity(stations.len());
        let mut after = false;
        // Whether the shot before was that of whoever sings, with nothing in it to read.
        let mut theirs = false;
        for (k, mut st) in stations.into_iter().enumerate() {
            // From one of those to the next is a cut: on the way there nobody would be anywhere.
            let own = !st.places.is_empty() && !st.home;
            after |= theirs && own;
            theirs = own;
            if st.apart.is_some() {
                st.travel = Travel::Cut;
                st.ground = if st.apart.is_some_and(|r| r.floor) { 0.0 } else { -1e4 };
                away.push((k, st));
                after = true;
            } else {
                let mut part = parts[k];
                part.cut |= after;
                after = false;
                here.push(st);
                parts_here.push(part);
            }
        }
        let mut stations = here;
        let mut rng = Rng::new(act.seed as u64 ^ (index as u64) << 40);
        let mut clear = walk::walk(act.world, &mut stations, &parts_here, self.aspect, act.energy, &mut rng);
        // Two lines share one spot on the stage: what belongs to the next is not there before it.
        for st in stations.iter_mut().chain(away.iter_mut().map(|a| &mut a.1)).filter(|s| s.home) {
            let from = match st.travel {
                Travel::Cut => st.start,
                Travel::Fly { from, dur, .. } => from + dur * 0.45,
            };
            st.props.iter_mut().for_each(|p| p.on = p.on.max(from));
            st.pieces.iter_mut().for_each(|p| p.on = p.on.max(from));
        }
        let mut guests = Vec::new();
        if !film.voices.is_empty() {
            // The camera knows what will be danced.
            let (music, shift) = (live.as_deref().unwrap_or(&film.music), self.music_shift);
            let steps = self.steps.get_or_insert_with(|| Steps::of(film, music, shift, &singers::dancers(film)));
            let dance = (!self.calm).then_some(singers::Dance { steps, music, shift });
            guests = enter(film, act, &self.kit, self.aspect, &mut stations, &mut away, &mut clear, dance.as_ref());
            if let Some(dance) = &dance {
                for st in stations.iter_mut().filter(|s| s.share.is_none() && !s.places.is_empty() && !s.home) {
                    singers::freed(st, dance, self.aspect);
                }
            }
        }
        Making { act: index, stations, away, tones, clear, guests, dressed: None }
    }

    /// The steps after that: the world round the lines, a free view of them, and all of it to
    /// the graphics card.
    fn build(&mut self, film: &Film, act: &Act, mut making: Making, engine: &mut Engine, text: &mut TextEngine) -> ControlFlow<Built, Making> {
        let (stations, tones) = (&making.stations, making.tones);
        let Some(world) = &mut making.dressed else {
            let mut b = Builder {
                kit: &self.kit,
                list: List::default(),
                rng: Rng::new(act.seed as u64),
                tones,
                film,
                stations,
                letters: &mut self.letters,
                text,
                engine,
                clear: std::mem::take(&mut making.clear),
                energy: act.energy,
                aspect: self.aspect,
            };
            // What stands about is given its room first; the place is built round it.
            let spots = gear::plan(act.world, &mut b, act.seed as u64);
            let rig = world::dress(act.world, &mut b);
            let ways = sight::Way::all(stations, self.aspect);
            gear::build(act.world, &mut b, &spots, &ways, act.seed as u64);
            let wholes = spots.iter().map(|s| (s.mid, s.r)).collect();
            making.dressed = Some(Dressed { rig, list: b.list, ways, wholes, steps: 0 });
            return ControlFlow::Continue(making);
        };
        world.steps += 1;
        match world.steps {
            1 => {
                sight::clear_view(&mut world.list, stations, &world.ways, &making.guests, &self.kit, &world.wholes);
                return ControlFlow::Continue(making);
            }
            2 => {
                if act.world.flat() && act.world != World::Wall {
                    sight::stand_out(&mut world.list, stations, &world.ways, &world.wholes);
                } else {
                    sight::dim(&mut world.list, stations, &world.ways, &self.kit);
                }
                return ControlFlow::Continue(making);
            }
            _ => (),
        }
        let set = engine.bake(&mut world.list);
        let solids = if self.watched { world.list.items().filter(|i| !i.1.clear).map(|(m, _, b)| (m, *b)).collect() } else { Vec::new() };
        let rig = world.rig;
        let mut stations = making.stations;
        for (k, st) in making.away {
            stations.insert(k, st);
        }
        ControlFlow::Break(Built { act: making.act, stations, tones: making.tones, rig, set, solids })
    }

    /// Lays out everything a frame at song time `t` shows.
    #[allow(clippy::too_many_arguments)]
    pub fn compose(&mut self, film: &Film, text: &mut TextEngine, engine: &mut Engine, t: f32, size: [f32; 2], options: &Options) {
        let start = Instant::now();
        let aspect = size[0].max(1.0) / size[1].max(1.0);
        if self.aspect <= 0.0 || (self.aspect / aspect).ln().abs() > 0.07 || self.calm != options.reduce_motion || self.steady != options.no_flashes {
            self.aspect = aspect;
            self.steady = options.no_flashes;
            self.unbuild();
            if self.calm != options.reduce_motion {
                self.calm = options.reduce_motion;
                self.recast(Some(film));
            }
        }
        self.list.clear();
        self.figures.clear();
        self.marks.clear();
        self.still = None;
        if self.cast.acts.is_empty() {
            return;
        }
        self.renew(film, t);
        let on = self.act_at(t);
        self.ensure(film, on, on, engine, text);
        let motion = if options.reduce_motion {
            0.0
        } else {
            (options.intensity.clamp(0.25, 1.5) * (0.35 + 0.65 * film.look.motion())).min(1.5)
        };
        // One picture a line for somebody who wants it still: the air in it and its lights stand
        // as they do when the line begins.
        let calm = self.calm;
        let air = if calm { film.shots.get(current_shot(&film.shots, t)).map_or(t, |s| s.start) } else { t };
        let live = self.live.clone().filter(|_| film.music.source != Source::Audio);
        let music: &Music = live.as_deref().unwrap_or(&film.music);
        let heard = music.source == Source::Audio;
        let mt = if heard { air + self.music_shift } else { air };
        let pulse = if heard && !calm { music.pulse(mt) } else { 0.0 };
        let bar = if heard && !calm { music.bar_pulse(mt) } else { 0.0 };
        let loud = music.energy_at(mt);
        let beats = if heard { music.beat_phase(mt) } else { air * 0.6 };
        let hit = if calm {
            0.0
        } else if live.is_some() {
            music.hit(mt).max(film.music.hit(t))
        } else {
            music.hit(mt)
        };

        // Take the act out while its frame is made, so letters can be cut meanwhile.
        let Some(at) = self.built.iter().position(|b| b.act == on) else { return };
        let built = self.built.swap_remove(at);
        let acts = &self.cast.acts;
        let act = &acts[on];
        let eye = Eye {
            stations: &built.stations,
            aspect,
            motion,
            seed: act.seed,
        };
        let (index, pose, flying) = eye.at(t);
        let knocks = built.stations.iter().rev().take(built.stations.len() - index.saturating_sub(1));
        let knock = knocks.map(|s| play::knocked(&s.knocks, t)).fold(0.0, f32::max) * motion.min(1.2);
        let kick = Kick {
            pulse: pulse * (0.35 + loud) * motion,
            bar: bar * (0.35 + loud) * motion,
            hit: hit * motion,
            knock,
        };
        let turn = |t: f32| turned(acts, on, t, motion);
        let mut pose_now = pose;
        // Whoever dances where there is nothing to read has the camera go along with them.
        let shift = self.music_shift;
        let dancer = film.voices.first().and_then(|who| who.dancer()).filter(|_| motion > 0.0);
        let steps = dancer.map(|_| &*self.steps.get_or_insert_with(|| Steps::of(film, music, shift, &singers::dancers(film))));
        let along = |index: usize, t: f32| steps.map_or(Vec3::ZERO, |steps| singers::along(&built.stations[index], &singers::Dance { steps, music, shift }, t));
        // On the way from one of them to the next it lets go of the one as it takes up the other.
        let along = |index: usize, t: f32| match built.stations[index].travel {
            Travel::Fly { from, dur, .. } if index > 0 && t < from + dur && built.stations[index].home => along(index - 1, t).lerp(along(index, t), motion::smoother(flown(t, from, dur))),
            _ => along(index, t),
        };
        pose_now.focus += along(index, t);
        turn(t).apply(&mut pose_now);
        let camera = eye.held(pose_now, t, &kick);
        // The shutter opened a moment ago, unless there was a cut since.
        let t0 = t - SHUTTER;
        let (was_index, mut was, _) = eye.at(t0);
        let st = &built.stations[index];
        let apart = st.apart.as_ref();
        let cut = was_index != index && st.travel == Travel::Cut || t0 < act.start || st.cuts(t0, t);
        let before = if cut || self.held || motion <= 0.0 {
            camera
        } else {
            was.focus += along(was_index, t0);
            turn(t0).apply(&mut was);
            // What a dive has made larger was as good as farther off.
            was.dist *= st.grown(t0, t, aspect);
            eye.held(was, t0, &kick)
        };

        // The words.
        let mut busy = f32::MIN;
        let mut soon = f32::MAX;
        for (j, s) in built.stations.iter().enumerate().skip(index.saturating_sub(3)) {
            let leave = match built.stations.get(j + 1) {
                Some(n) if n.travel == Travel::Cut && t >= n.start => 1.0,
                Some(n) => sat((t - n.travel.there(n.start) - 0.15) / LINGER),
                None => 0.0,
            };
            if leave >= 1.0 {
                continue;
            }
            // On a ground of its own a line is alone, and nobody sees it from the world. So is
            // every line of a film that keeps still.
            if j != index && (calm || apart.is_some() || s.apart.is_some()) {
                if s.start > t {
                    soon = soon.min(s.start);
                    if s.start > t + AHEAD {
                        break;
                    }
                }
                continue;
            }
            if leave > 0.0 {
                busy = busy.max(t + 0.05);
            }
            let ground = if apart.is_some() {
                s.tones.ground
            } else if built.rig.flat.is_some() { self::station_ground(&built, index) } else { mul(s.tones.ground, 0.7) };
            // The letters of a dive are ground to stand on: they keep still.
            let firm = !s.levels.is_empty();
            let now = Now {
                t,
                beat: if firm { 0.0 } else { pulse },
                bar: if firm { 0.0 } else { bar },
                count: beats.max(0.0) as u32,
                motion: motion.min(1.25),
                steady: options.no_flashes,
                eye: camera.eye,
                ground,
                leave,
            };
            let mut carry = s.carry(t, aspect);
            if s.home && t >= s.start {
                // The words go along with a camera that follows somebody.
                let gone = along(j, t);
                if gone != Vec3::ZERO {
                    carry = Carry::Turned(Mat4::from_translation(gone * 0.85));
                }
            }
            if !carry.still() && t >= s.start {
                busy = busy.max(t + 0.05);
            }
            for p in &s.props {
                if t >= p.on {
                    let Some(m) = carry.of(0) else { continue };
                    let from = self.list.len();
                    if carry.still() {
                        play::prop(p, &now, &mut self.list);
                    } else {
                        play::prop(&Prop { place: m * p.place, ..*p }, &now, &mut self.list);
                    }
                    if self.watched {
                        self.marks.push(sight::Mark {
                            station: j,
                            piece: None,
                            bodies: from..self.list.len(),
                        });
                    }
                    if t < p.on + 0.7 || (t >= p.off && t < p.off + 1.2) {
                        busy = busy.max(p.on.max(p.off.min(t)) + 0.7);
                    }
                } else {
                    soon = soon.min(p.on);
                }
            }
            for (k, p) in s.pieces.iter().enumerate() {
                let turned;
                let p = match &carry {
                    Carry::Still => p,
                    _ if t < p.on => p,
                    _ => {
                        let Some(m) = carry.of(p.level) else { continue };
                        turned = Piece { place: m * p.place, ..p.clone() };
                        &turned
                    }
                };
                if t >= p.on {
                    if p.drift != Vec3::ZERO && motion > 0.0 {
                        busy = busy.max(t + 0.05);
                    }
                    if seen(p, t, &camera, aspect) {
                        let from = self.list.len();
                        play::piece(p, &now, &self.kit, &mut self.letters, engine, &mut self.list);
                        if self.watched {
                            self.marks.push(sight::Mark {
                                station: j,
                                piece: Some(k),
                                bodies: from..self.list.len(),
                            });
                        }
                    }
                    let until = play::busy_until(p);
                    if p.come == Come::Light {
                        let from = p.sung - still::EARLY;
                        if t < from {
                            soon = soon.min(from);
                        } else if t < from + still::LIGHTS {
                            busy = busy.max(from + still::LIGHTS);
                        }
                    } else if calm && t < p.on + 0.3 {
                        busy = busy.max(p.on + 0.3);
                    } else if !calm && t < until {
                        busy = busy.max(until);
                    }
                    if t >= p.off && t < p.off + 1.2 {
                        busy = busy.max(p.off + 1.2);
                    }
                } else {
                    soon = soon.min(p.on);
                }
            }
            if s.start > t + AHEAD {
                break;
            }
        }
        // Where each of them stands, how much of them is there, and their light.
        let mut feet: Vec<([f32; 4], [f32; 3])> = Vec::new();
        // They are got ready off to the side: until then the words are there without them.
        if !film.voices.is_empty() && engine.has_dolls(false) {
            let steps = self.steps.get_or_insert_with(|| Steps::of(film, music, self.music_shift, &singers::dancers(film)));
            let beat = steps.count(music, mt);
            let dance = singers::Dance { steps, music, shift: self.music_shift };
            for (j, s) in built.stations.iter().enumerate().skip(index.saturating_sub(1)).take(3) {
                if j != index && (calm || apart.is_some() || s.apart.is_some()) {
                    continue;
                }
                let mut own: Vec<singers::Who> = s.places.iter().map(|p| p.who).collect();
                own.dedup();
                for p in &s.places {
                    let (stirs, next) = p.stirs(t);
                    if stirs {
                        busy = busy.max(t + 0.05);
                    }
                    soon = soon.min(next);
                    let (Some(gone), Some(dancer)) = (p.gone(t), p.who.dancer()) else { continue };
                    // Somebody who wants it still has them in one pose a line.
                    let step = dance.step(p, s, dancer, t, calm);
                    let (whole, mut face) = dancer.at(&step, if calm { 1.0 } else { t }, p.sees(t, camera.eye));
                    if !calm {
                        singers::look(&mut face, film, &film.shots[s.shot], t, p.who, &own);
                        busy = busy.max(t + 0.1);
                    }
                    // Where they are now: in one pose right over their place.
                    let (spot, light) = if calm {
                        let mid = dancer.moves.way(&dancer.bones, &step)[0].with_y(0.0);
                        (singers::Spot { foot: p.spot.foot - p.turned(mid), ..p.spot }, p.spot.foot)
                    } else {
                        (p.stands(t), p.lit(s, &dance, t))
                    };
                    let figure = singers::figure(p.who, dancer, &whole, &face, &spot, &p.who.light(gone, p.streaks(t), 0.2 * pulse));
                    singers::trail(&mut self.list, &self.kit, p, &figure, t, camera.eye);
                    self.figures.push(figure);
                    let hard = if heard && motion > 0.0 { 0.3 + 0.7 * loud } else { 0.0 };
                    // One with every beat, and one as they land.
                    let rings = [(beat.rem_euclid(1.0), hard), (p.landed(t) / 0.4, if motion > 0.0 { 1.0 } else { 0.0 })];
                    singers::limelight(&mut self.list, &self.kit, p, &singers::Spot { foot: light, ..spot }, gone, &rings, s.print);
                    feet.push(([light.x, light.z, 1.0 - gone, spot.size], p.who.colors()[0]));
                    if let (Some(lamps), None) = (&built.rig.follow, apart) {
                        arena::follow(&mut self.list, &self.kit, lamps, p, light, camera.eye, 1.0 - gone);
                    }
                }
            }
        }
        let mut jump = 0.0;
        if let (Some(who), Some(crew), false) = (st.pounce, self.kit.crew, calm || options.no_flashes) {
            let from = st.end - watch::POUNCE;
            if t >= from {
                crew.pounce(&mut self.list, who, &camera, t - from, &crew::Paint::new(&st.tones));
                busy = busy.max(st.end);
                jump = 1.0;
            } else {
                soon = soon.min(from);
            }
        }
        if film.theme.is_some() {
            let now = if calm { air + watch::LAST } else { t };
            let w = watch::Watch {
                over: now / watch::dawn(film),
                room: act.world,
                line: index,
                loud,
                lit: calm || (t * 0.9).fract() < 0.62,
                ink: st.tones.ink,
                pop: st.tones.pop,
            };
            watch::print(&mut self.list, &self.kit, &mut self.letters, text, engine, &camera, aspect, &w);
        }
        self.list.seal();

        // Light, air and film.
        let rig = apart.unwrap_or(&built.rig);
        let mut g = rig.globals;
        let mut post = rig.post;
        let dark = if apart.is_some() {
            0.0
        } else if calm {
            st.dark
        } else {
            darkness(&built.stations, index, t)
        };
        if let Some(k) = rig.flat {
            let ground = station_ground_at(&built, index, t);
            world::repaint(&mut g, ground, st.tones.deco, k);
        }
        if dark > 0.0 {
            let down = 1.0 - 0.93 * dark;
            for c in [&mut g.key, &mut g.high, &mut g.low, &mut g.sky_high, &mut g.sky_low, &mut g.dust_col] {
                for v in &mut c[..3] {
                    *v *= down;
                }
            }
            for v in &mut g.sun_col[..3] {
                *v *= 1.0 - 0.6 * dark;
            }
            // What stands in the dark is caught from behind by the word's own colour.
            let own = built.stations[index].tones.pop;
            let rim = mix([g.rim[0], g.rim[1], g.rim[2]], mul(own, 1.2), dark);
            g.rim = [rim[0], rim[1], rim[2], g.rim[3] + (0.9 - g.rim[3]) * dark];
            if rig.flat.is_some() {
                let floor = mix([g.ground_a[0], g.ground_a[1], g.ground_a[2]], mul(built.stations[index].tones.ground, 1.5), dark);
                g.ground_a = [floor[0], floor[1], floor[2], g.ground_a[3]];
                g.ground_b = [floor[0], floor[1], floor[2], g.ground_b[3]];
                g.ground[1] = g.ground[1].max(0.5 * dark);
            }
        }
        // A light on the floor where the camera looks.
        let focus = pose.focus;
        if g.pool[3] > 0.0 || dark > 0.0 {
            g.pool = [focus.x, focus.z, g.pool[2].max(9.0), g.pool[3]];
        }
        g.beat = [air, beats, pulse, bar];
        (g.cues, g.hung) = desk::Now { film, music, t, mt, heard, hit: hit * motion.min(1.0), calm, steady: options.no_flashes }.levels();
        feet.sort_by(|a, b| b.0[2].total_cmp(&a.0[2]));
        for (k, (at, color)) in feet.into_iter().take(2).enumerate() {
            g.feet[k] = at;
            g.feet_col[k] = world::four(color, 1.0);
        }
        if rig.lit {
            let up = 0.12 * g.cues[0][0] + 0.5 * g.cues[0][1] + 0.38 * g.cues[1][1];
            for c in [&mut g.sky_high, &mut g.sky_low, &mut g.dust_col] {
                c.iter_mut().take(3).for_each(|v| *v *= up);
            }
            g.rim.iter_mut().take(3).for_each(|v| *v *= motion::lerp(0.12, 1.0, up.min(1.0)));
        }
        g.song = [loud, hit, motion.min(1.2) * if heard { 1.0 } else { 0.55 }, (act.seed % 97) as f32];
        let mut waves = 0;
        for s in built.stations[..=index].iter().rev().take(if apart.is_some() { 1 } else { 3 }).filter(|s| s.apart.is_some() == apart.is_some()) {
            for k in s.knocks.iter().filter(|k| t >= k.at && t < k.at + 3.5) {
                if waves < 4 {
                    g.waves[waves] = [k.place.x, k.place.z, k.at, k.force * motion.min(1.0)];
                    waves += 1;
                }
            }
        }
        light(&mut g, &pose_now, aspect, rig.reach);

        post.misc[0] = air;
        post.lens[0] = pose_now.dist;
        post.lens[1] = st.soft * 9.0;
        if st.soft <= 0.0 {
            post.lens[1] = 0.0;
        }
        post.lens[3] *= motion.min(1.0);
        post.bloom[3] = (hit * 0.05 + knock * 0.09) * motion.min(1.0);
        post.grade[0] *= 1.0 + 0.05 * pulse * loud * motion;
        if !options.grain {
            post.shade[3] = 0.0;
        }
        if !options.no_flashes {
            let line = &film.shots[st.shot];
            let since = t - st.start;
            let bright = if heard { music.pulse(st.start + 0.05) } else { 0.5 };
            if line.page.flash && (0.0..0.16).contains(&since) && motion > 0.0 {
                let c = encoded(mix(st.tones.ink, [1.0; 3], 0.4));
                post.flash = [c[0], c[1], c[2], 0.55 * (1.0 - since / 0.16) * (0.5 + 0.5 * bright)];
            }
            // The blow of a heavy word.
            if knock > 0.45 && st.dark > 0.0 {
                let c = encoded(st.tones.pop);
                post.flash = [c[0], c[1], c[2], 0.35 * sat((knock - 0.45) / 0.5)];
            }
        }
        if motion > 0.0 {
            let torn = st
                .pieces
                .iter()
                .filter(|p| p.fx == Fx::Glitch && t >= p.on && t < p.on + 0.5)
                .map(|p| 1.0 - (t - p.on) / 0.5)
                .fold(0.0, f32::max);
            post.broken[0] += torn * 0.03 + hit * 0.012;
            post.broken[1] = torn * 0.6;
        }
        if motion > 0.0 {
            wipe(&mut post, acts, film, on, t, options.no_flashes);
        }
        if film.theme.is_some() {
            // Another camera: for a moment its picture has not settled.
            let since = t - st.start;
            if st.travel == Travel::Cut && motion > 0.0 && !options.no_flashes && (0.0..0.2).contains(&since) {
                let k = 1.0 - since / 0.2;
                post.broken[1] = post.broken[1].max(0.5 * k * k);
                post.broken[0] += 0.02 * k;
                post.shade[3] *= 1.0 + 3.0 * k;
            }
            post.broken[0] += 0.012 * jump;
            post.broken[1] = post.broken[1].max(0.16 * jump);
            post.shade[3] *= 1.0 + jump;
            // The sun is up.
            let up = if act.role == Role::Outro { smooth(sat((t - st.start - watch::LAST) / 1.4 + f32::from(u8::from(calm)) * 2.0)) } else { 0.0 };
            for (c, k) in [(&mut g.key, 0.9), (&mut g.high, 1.8), (&mut g.low, 1.4)] {
                for (v, warm) in c[..3].iter_mut().zip([1.0, 0.86, 0.66]) {
                    *v *= 1.0 + k * up * warm;
                }
            }
        } else if barred(film, act, on, aspect) {
            post.broken[2] = 0.055;
        }

        // How soon the next frame has to be there.
        let flights = built.stations[index..].iter().take(2).map(|s| (s.travel.sets_off(s.start), s.travel.there(s.start).max(s.start + 0.05)));
        for (from, to) in flights {
            if t >= from && t < to {
                busy = busy.max(to);
            } else if from > t {
                soon = soon.min(from);
            }
        }
        for l in &st.looks {
            if t >= l.at && t < l.at + l.dur {
                busy = busy.max(l.at + l.dur);
            } else if l.at > t {
                soon = soon.min(l.at);
            }
        }
        if knock > 0.02 || flying || (st.slide != Vec3::ZERO && motion > 0.0) {
            busy = busy.max(t + 0.1);
        }
        if heard && motion > 0.0 {
            // The kick of a beat, and the next one.
            if let Some((i, since)) = music.beat_at(mt) {
                if since < 0.22 {
                    busy = busy.max(t - since + 0.22);
                }
                if let Some(next) = music.beats.get(i + 1) {
                    soon = soon.min(next - self.music_shift);
                }
            }
        }
        if let Some(next) = acts.get(on + 1) {
            let from = next.start - WIPE * 0.5;
            if t >= from {
                busy = busy.max(next.start);
            } else {
                soon = soon.min(from);
            }
        }
        if t < act.start + WIPE * 0.5 && on > 0 {
            busy = busy.max(act.start + WIPE * 0.5);
        }
        // The one picture gives way to the next.
        let over = calm.then(|| (st.shot as u32, smooth(sat((t - st.start) / still::OVER))));
        if calm && t < st.start + still::OVER {
            busy = busy.max(st.start + still::OVER);
        }
        self.pace = if calm {
            // What lights up or gives way does so without going anywhere: half the frames will do,
            // and in between nothing is drawn at all.
            Pace {
                fast_until: f32::MIN,
                next: soon,
                drift: if t < busy { 30.0 } else { 0.0 },
            }
        } else {
            Pace {
                fast_until: busy,
                next: soon,
                drift: if motion > 0.0 { 30.0 } else { 0.0 },
            }
        };
        self.still = Some(Still {
            camera,
            before,
            globals: g,
            post,
            dust: (rig.dust as f32 * motion.clamp(0.0, 1.0)) as u32,
            floor: rig.floor,
            act: on,
            apart: apart.is_some(),
            over,
        });
        self.built.push(built);
        self.prepare(film, t, on, engine, text, start);
    }

    /// Cuts letters and builds the next act before they are needed, a little each frame.
    fn prepare(&mut self, film: &Film, t: f32, on: usize, engine: &mut Engine, text: &mut TextEngine, start: Instant) {
        let next = on + 1;
        if self.cast.acts.get(next).is_some_and(|a| a.start - t < AHEAD) && self.act(next).is_none() {
            if !self.further(film, next, on, engine, text) {
                // The rest of it soon, though nothing in the picture may ask for another.
                self.pace.next = self.pace.next.min(t + 1.0 / 30.0);
            }
            return;
        }
        for b in self.built.iter().filter(|b| b.act == on || b.act == next) {
            for p in b.stations.iter().filter(|s| s.end > t && s.start < t + AHEAD * 1.5).flat_map(|s| &s.pieces) {
                for l in &p.word.letters {
                    let make = if p.ghost > 0.0 { Make::Flat } else { p.make() };
                    if self.letters.uncut(l.glyph, make) {
                        if start.elapsed() > BUDGET {
                            return;
                        }
                        self.letters.mesh(engine, l.glyph, make);
                    }
                }
            }
        }
    }

    /// The frame laid out last.
    fn frame(&self) -> Option<Frame<'_>> {
        let still = self.still.as_ref()?;
        Some(Frame {
            camera: still.camera,
            before: still.before,
            globals: still.globals,
            post: still.post,
            dust: still.dust,
            floor: still.floor,
            set: self.act(still.act).filter(|_| !still.apart).map(|b| &b.set),
            list: &self.list,
            dolls: &self.figures,
            over: still.over,
        })
    }

    /// Records what draws the frame laid out last. Returns whether there was one.
    pub fn draw(&self, engine: &mut Engine, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, screen: (u32, u32), timer: Option<&GpuTimer>) -> bool {
        let Some(frame) = self.frame() else { return false };
        engine.render(encoder, target, screen, &frame, timer);
        true
    }

    /// How much the frame laid out last draws into the shadows, the mirror and the picture.
    pub fn tally(&self, engine: &Engine, screen: (u32, u32)) -> [Tally; 3] {
        self.frame().map_or_else(Default::default, |f| engine.tally(&f, screen))
    }
}

/// Whether any of a piece can be in the picture.
fn seen(p: &Piece, t: f32, camera: &Camera, aspect: f32) -> bool {
    // What flies in or away, and what trails, reaches beyond its place.
    let r = p.radius() * 1.3 + 3.0 + p.trail.0 as f32 * p.trail.1.length();
    let d = p.middle() + p.drift * (t - p.on).max(0.0) - camera.eye;
    let [right, up, fwd] = camera.axes();
    let z = d.dot(fwd);
    if z < -r {
        return false;
    }
    let side = |x: f32, tan: f32| x.abs() - r * (1.0 + tan * tan).sqrt() < z.max(0.0) * tan;
    side(d.dot(right), camera.spread * aspect) && side(d.dot(up), camera.spread)
}

/// The camera of an act.
struct Eye<'a> {
    stations: &'a [Station],
    aspect: f32,
    motion: f32,
    seed: u32,
}

struct Kick {
    pulse: f32,
    bar: f32,
    hit: f32,
    knock: f32,
}

impl Eye<'_> {
    /// The line the camera is on or on its way to at `t`, where it is, and whether it is
    /// under way.
    fn at(&self, t: f32) -> (usize, Pose, bool) {
        let i = (0..self.stations.len()).rev().find(|&i| i == 0 || t >= self.stations[i].travel.sets_off(self.stations[i].start)).unwrap_or(0);
        let (pose, flying) = self.pose(i, t);
        (i, pose, flying)
    }

    fn pose(&self, i: usize, t: f32) -> (Pose, bool) {
        let s = &self.stations[i];
        let mut own = s.pose(t, self.aspect);
        // What a dive goes through has scales and grounds of its own.
        let ground = if s.levels.is_empty() { s.ground } else { f32::MIN };
        above(ground, &mut own);
        let Travel::Fly { from, dur, hump, rolls } = s.travel else { return (own, false) };
        let k = flown(t, from, dur);
        if i == 0 || k >= 1.0 {
            return (own, false);
        }
        let (was, _) = self.pose(i - 1, t);
        let mut way = between(&was, &own, k, hump, rolls * self.motion.min(1.0).ceil());
        above(ground, &mut way);
        (way, true)
    }

    /// The camera at `pose` as somebody holds it: never quite still, leaning into the beat,
    /// shaken by what lands.
    fn held(&self, mut pose: Pose, t: f32, kick: &Kick) -> Camera {
        let m = self.motion;
        if m > 0.0 {
            let own = self.seed as f32 * 0.37 % 10.0;
            pose.angle.yaw += ((t * 0.71 + own).sin() * 0.010 + (t * 1.63 + own).sin() * 0.004) * m;
            pose.angle.pitch += ((t * 0.83 + own * 2.0).sin() * 0.007 + (t * 1.91).sin() * 0.003) * m;
            pose.angle.roll += (t * 0.53 + own).sin() * 0.006 * m;
            pose.dist *= 1.0 - 0.02 * kick.pulse - 0.022 * kick.bar - 0.05 * kick.hit;
            let shake = kick.knock + kick.hit * 0.25;
            if shake > 0.0 {
                pose.angle.yaw += (t * 71.0).sin() * 0.018 * shake;
                pose.angle.pitch += (t * 83.0 + 1.0).sin() * 0.018 * shake;
                pose.angle.roll += (t * 59.0 + 2.0).sin() * 0.022 * shake;
            }
        }
        pose.camera()
    }
}

/// What a change of world does to the camera on either side of it.
#[derive(Clone, Copy, Debug, Default)]
struct Turned {
    yaw: f32,
    roll: f32,
    spread: f32,
}

impl Turned {
    fn apply(&self, pose: &mut Pose) {
        // It turns where it stands.
        if self.yaw != 0.0 {
            let eye = pose.camera().eye;
            pose.angle.yaw += self.yaw;
            let cam = Camera {
                eye,
                yaw: pose.angle.yaw,
                pitch: pose.angle.pitch,
                roll: pose.angle.roll,
                spread: pose.angle.spread,
            };
            pose.focus = eye + cam.axes()[2] * pose.dist;
        }
        pose.angle.roll += self.roll;
        pose.angle.spread *= 1.0 + self.spread;
    }
}

/// Whether act `k` is seen with bars above and below, like a film: not in a window that is high
/// already.
fn barred(film: &Film, act: &Act, k: usize, aspect: f32) -> bool {
    aspect >= 1.25 && film.theme.is_none() && (film.look == Look::Film || (act.role == Role::Intro && k == 0))
}

fn turned(acts: &[Act], on: usize, t: f32, motion: f32) -> Turned {
    let mut out_ = Turned::default();
    if motion <= 0.0 {
        return out_;
    }
    if let Some(next) = acts.get(on + 1) {
        let s = either(next.seed, 9).signum();
        match next.enter {
            Trans::Whip => {
                let k = into(sat((t - (next.start - 0.24)) / 0.24));
                out_.yaw += s * 1.1 * k;
                out_.roll += s * 0.1 * k;
            }
            Trans::Zoom => out_.spread -= 0.72 * into(sat((t - (next.start - 0.34)) / 0.34)),
            _ => {}
        }
    }
    if on > 0 {
        let act = &acts[on];
        let s = either(act.seed, 9).signum();
        let u = t - act.start;
        match act.enter {
            Trans::Whip => {
                let k = 1.0 - out(sat(u / 0.5));
                out_.yaw -= s * 1.1 * k;
                out_.roll -= s * 0.1 * k;
            }
            Trans::Zoom => out_.spread += 1.3 * (1.0 - out(sat(u / 0.55))),
            _ => {}
        }
    }
    out_
}

/// Colour crossing the picture as one world gives way to another.
fn wipe(post: &mut Post, acts: &[Act], film: &Film, on: usize, t: f32, no_flashes: bool) {
    let next = acts.get(on + 1).filter(|a| t >= a.start - WIPE * 0.5);
    let act = match next {
        Some(a) => a,
        None if on > 0 && t < acts[on].start + WIPE * 0.5 => &acts[on],
        None => return,
    };
    let k = sat((t - act.start) / WIPE + 0.5);
    let kind = match act.enter {
        Trans::Wipe => 1.0,
        Trans::Blinds => 2.0,
        Trans::Iris => 3.0,
        Trans::Whip | Trans::Zoom => {
            // The smear and a push outward carry these.
            let near = 1.0 - (k * 2.0 - 1.0).abs();
            post.bloom[3] = f32::max(post.bloom[3], if act.enter == Trans::Zoom { 0.35 * near * near } else { 0.0 });
            return;
        }
        Trans::Cut => return,
    };
    let tones = tones(act.world, film, &film.shots[act.shots.start], None);
    let shade = mix(tones.ground, tones.air, 0.12);
    let pop = encoded(if no_flashes { mix(shade, tones.pop, 0.3) } else { tones.pop });
    // Nobody wants a white sheet in the eyes: where white goes with the colour, it is the edge
    // of a sheet at most, and the sheet has the colour.
    let (a, b) = if act.world.flat() || film.mood.dark() || no_flashes {
        (pop, encoded(shade))
    } else if kind == 1.0 {
        (encoded(tones.ink), pop)
    } else {
        (pop, encoded(tones.ink))
    };
    // Blocks now and then instead of slats.
    let kind = if kind == 2.0 && act.seed % 2 == 0 { 4.0 } else { kind };
    let angle = [0.0, 0.5, -0.5, std::f32::consts::FRAC_PI_2, 2.6][(act.seed / 7 % 5) as usize];
    post.wipe = [kind, k, angle, (act.seed % 31) as f32];
    post.wipe_a = [a[0], a[1], a[2], 1.0];
    post.wipe_b = [b[0], b[1], b[2], 1.0];
}

/// How far the lights are down for a line that hits hard.
fn darkness(stations: &[Station], index: usize, t: f32) -> f32 {
    let mut k = 0.0f32;
    for s in &stations[index.saturating_sub(1)..(index + 2).min(stations.len())] {
        if s.dark > 0.0 {
            let up = sat((t - (s.start - 0.22)) / 0.2);
            let down = 1.0 - sat((t - (s.end - 0.06)) / 0.35);
            k = k.max(s.dark * up.min(down));
        }
        if let Some([from, to]) = s.gloom {
            // It is over at a stroke.
            k = k.max(sat((t - from) / 0.3).min(1.0 - sat((t - to) / 0.06)) * 0.94);
        }
    }
    k
}

/// The ground a line stands on, for worlds that change theirs.
fn station_ground(built: &Built, index: usize) -> [f32; 3] {
    let s = &built.stations[index];
    if s.dark > 0.0 {
        built.stations[..index].iter().rev().find(|s| s.dark == 0.0).map_or(built.tones.ground, |s| s.tones.ground)
    } else {
        s.tones.ground
    }
}

/// The same as the camera moves over from the line before.
fn station_ground_at(built: &Built, index: usize, t: f32) -> [f32; 3] {
    let to = station_ground(built, index);
    let s = &built.stations[index];
    match s.travel {
        Travel::Fly { from, dur, .. } if index > 0 => {
            let was = station_ground(built, index - 1);
            mix(was, to, smooth(sat((flown(t, from, dur) - 0.35) / 0.3)))
        }
        _ => to,
    }
}

/// Points the shadow map at what the camera is on, in steps of whole texels so that edges
/// stand still while it moves.
fn light(g: &mut Globals, pose: &Pose, aspect: f32, reach: f32) {
    let toward = Vec3::new(g.light[0], g.light[1], g.light[2]).normalize_or(Vec3::Y);
    let right = Vec3::Y.cross(toward).normalize_or(Vec3::X);
    let up = toward.cross(right);
    let want = (pose.dist * pose.angle.spread * aspect.max(1.0) * 1.5 * reach).clamp(7.0, 42.0);
    // The reach goes in steps too.
    let radius = 7.0 * 1.25f32.powf(((want / 7.0).ln() / 1.25f32.ln()).ceil());
    let range = 60.0;
    let texel = radius * 2.0 / 2048.0;
    let snap = |v: f32| (v / texel).round() * texel;
    let (cx, cy, cz) = (snap(pose.focus.dot(right)), snap(pose.focus.dot(up)), pose.focus.dot(toward));
    let (a, z) = (1.0 / radius, -0.5 / range);
    g.light_vp = [
        [right.x * a, up.x * a, toward.x * z, 0.0],
        [right.y * a, up.y * a, toward.y * z, 0.0],
        [right.z * a, up.z * a, toward.z * z, 0.0],
        [-cx * a, -cy * a, 0.5 - cz * z, 1.0],
    ];
    g.key[3] *= 14.0 / radius;
}

/// The ground a line has for itself, and the one it plays against: the `k`th of the song's, or
/// another when that is what is there already.
fn ground(film: &Film, world: World, shot: &Shot, was: Tones, k: u8, seed: u32) -> (apart::Paint, apart::Paint) {
    let all = apart::paints(film, shot.start, seed);
    let n = all.len();
    let mut k = k as usize % n;
    if world.flat() {
        let here = apart::Paint { ground: was.ground, ink: was.ink, key: was.pop };
        for _ in 0..n {
            if !apart::alike(&all[k], &here) {
                break;
            }
            k = (k + 1) % n;
        }
    }
    (all[k], all[(k + 1) % n])
}

/// Gives whoever sings the lines of an act their places, those in its world and those `away` from
/// it, and says which room they need there and how the camera sees them.
#[allow(clippy::too_many_arguments)]
fn enter(film: &Film, act: &Act, kit: &Kit, aspect: f32, stations: &mut [Station], away: &mut [(usize, Station)], clear: &mut Vec<walk::Keep>, dance: Option<&singers::Dance>) -> Vec<sight::Guest> {
    let mut order: Vec<(usize, f32, Travel)> = stations.iter().chain(away.iter().map(|a| &a.1)).map(|s| (s.shot, s.start, s.travel)).collect();
    order.sort_by_key(|o| o.0);
    // When the camera goes on from a line, and whether that is a cut.
    let leaves = |shot: usize| order.iter().find(|o| o.0 > shot).map_or((act.end, true), |o| (o.2.sets_off(o.1), o.2 == Travel::Cut));
    let mut guests = Vec::new();
    for k in 0..stations.len() {
        // A few moments of the way over from the line before.
        let flight = match stations[k].travel {
            Travel::Fly { from, dur, .. } if k > 0 => {
                let eye = Eye { stations, aspect, motion: 1.0, seed: act.seed };
                (0..=7).map(|n| from + dur * n as f32 / 7.0).map(|t| (t, eye.pose(k, t).0.camera())).collect()
            }
            _ => Vec::new(),
        };
        let (before, rest) = stations.split_at_mut(k);
        let st = &mut rest[0];
        let (to, cut) = leaves(st.shot);
        let was = before.last_mut().filter(|b| st.travel != Travel::Cut && b.shot + 1 == st.shot);
        let was = was.map(|b| singers::Before { places: &mut b.places, flight });
        singers::settle(st, kit, aspect, act.seed ^ (st.shot as u32 * 31), to, cut, was, dance);
        let (room, ways) = singers::keeps(st, singers::room(&film.shots[st.shot]), aspect);
        clear.extend(room);
        guests.extend(ways);
    }
    for (_, st) in away.iter_mut() {
        let (to, cut) = leaves(st.shot);
        singers::settle(st, kit, aspect, act.seed ^ (st.shot as u32 * 31), to, cut, None, dance);
    }
    singers::tied(stations);
    if let Some(dance) = dance {
        singers::centred(stations, dance);
        away.iter_mut().for_each(|a| singers::centred(std::slice::from_mut(&mut a.1), dance));
    }
    guests
}

/// Whether the beats from `from` on are where they were thought to be.
fn same_beats(was: &Music, music: &Music, from: f32) -> bool {
    let theirs = was.beats.iter().filter(|b| **b >= from && **b < from + 6.0);
    was.source == music.source && theirs.clone().count() > 2 && theirs.clone().all(|b| music.snap(*b, 0.03).is_some())
}

/// `shot` with its words pulled onto `live`, the beat heard as the song plays.
fn retimed(shot: &Shot, live: &Music, shift: f32) -> Shot {
    let mut shot = shot.clone();
    for range in shot.lines() {
        let words = &mut shot.words[range];
        let Some(last) = words.last() else { continue };
        let end = last.at + last.hold;
        let mut times: Vec<f32> = words.iter().map(|w| w.at).collect();
        let fast = words.len() as f32 / (end - times[0]).max(0.1) > 3.4;
        live.snap_words(&mut times, fast, shift);
        for (k, word) in words.iter_mut().enumerate() {
            word.at = times[k];
            word.hold = (times.get(k + 1).copied().unwrap_or(end) - word.at).clamp(0.05, 4.0);
        }
    }
    shot
}

fn colourful(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

/// `c` made lighter until it stands out from `ground`, keeping its hue and its strength: a
/// red stays red rather than going pink.
fn lifted(c: [f32; 3], ground: [f32; 3], least: f32) -> [f32; 3] {
    let lab = palette::oklab(c);
    let chroma = lab[1].hypot(lab[2]);
    let hue = lab[2].atan2(lab[1]).to_degrees();
    let mut out = c;
    let mut l = lab[0];
    while art::contrast(out, ground) < least && l < 0.95 {
        l += 0.02;
        out = palette::lch(l, chroma, hue);
    }
    out
}

/// The colours a shot has in a world.
fn tones(world: World, film: &Film, shot: &Shot, before: Option<Tones>) -> Tones {
    let at = shot.start + 0.01;
    if let Some(night) = singers::night(film, at) {
        return match (world.flat(), singers::lights(film, at)) {
            (true, _) => day(film, at).unwrap_or(night),
            (_, Some(lights)) if matches!(world, World::Arena | World::Roll | World::Pads) => singers::before(film, night, lights),
            _ => night,
        };
    }
    let scheme = film.scheme_at(at);
    if world.flat() {
        let readable = |s: Swatch| Swatch::ALL.iter().any(|&o| o != s && art::contrast(scheme.get(o), scheme.get(s)) >= 4.5);
        let mut ground = if readable(shot.page.ground) { shot.page.ground } else { Swatch::Bg };
        // Lines one after the other rarely share a ground when there is a choice.
        if let Some(was) = before {
            if linear(scheme.get(ground)) == was.ground && rand_of(shot) < 0.5 {
                let others: Vec<Swatch> = Swatch::ALL
                    .into_iter()
                    .filter(|&s| s != ground && readable(s) && !(film.mood.dark() && luma(linear(scheme.get(s))) > 0.35))
                    .collect();
                if !others.is_empty() {
                    ground = others[(rand_of(shot) * 2.0 * others.len() as f32) as usize % others.len()];
                }
            }
        }
        // Paper takes a deep accent; on every other ground, and as one, it has its own light.
        let lit = ground != Swatch::Bg || luma(linear(scheme.bg)) < 0.2;
        let accent = if lit { palette::alight(scheme.accent, film.mood) } else { scheme.accent };
        let i = art::inks(&Scheme { accent, ..*scheme }, ground);
        return Tones {
            ground: linear(i.ground),
            ink: linear(i.ink),
            pop: linear(i.pop),
            pop2: linear(i.pop2),
            deco: linear(i.deco),
            air: night_air(linear(i.pop), film.mood),
        };
    }
    dark(film, at)
}

/// The colours of a bright place in a song of the singers', another for each part of it; a
/// break and what leads to another part are dark.
fn day(film: &Film, at: f32) -> Option<Tones> {
    let on = film.scene_at(at);
    let role = film.scenes.get(on)?.role;
    let same = film.scenes[..on].iter().filter(|s| s.role == role).count();
    let turn = crate::kinetic::director::hash(&film.track_id) as usize >> 5;
    let which = match role {
        Role::Bridge | Role::Break => return None,
        Role::Verse => [1, 0, 2][(same + turn % 2) % if film.mood.dark() { 2 } else { 3 }],
        _ => (same + turn) % 2,
    };
    singers::day(film, which)
}

/// The colours of a dark place at `at`.
fn dark(film: &Film, at: f32) -> Tones {
    singers::night(film, at).unwrap_or_else(|| dark_tones(film.scheme_at(at), film.mood, film.genre.map(Genre::tint).as_ref()))
}

fn rand_of(shot: &Shot) -> f32 {
    motion::rand(shot.seed, 31)
}

/// A scheme for places that are dark whatever its own stage is: its darkest colour nearly
/// black, its lightest for words, its two most colourful for light. `beside` is what goes with
/// the song's own colour in its family of music.
fn dark_tones(scheme: &Scheme, mood: Mood, beside: Option<&Tint>) -> Tones {
    let mut colours = Swatch::ALL.map(|s| scheme.get(s));
    colours.sort_by(|a, b| luma(linear(*a)).total_cmp(&luma(linear(*b))));
    let mut ground = colours[0];
    let l = luma(linear(ground));
    if l > 0.018 {
        // Down to near black, with a breath of its colour left.
        let k = (0.018 / l).powf(0.45);
        ground = ground.map(|v| v * k);
    }
    let ink = if luma(linear(colours[3])) > 0.45 { colours[3] } else { [0.95, 0.93, 0.9] };
    let mut rest: Vec<[f32; 3]> = colours.iter().copied().filter(|c| *c != ink).collect();
    rest.sort_by(|a, b| colourful(*b).total_cmp(&colourful(*a)));
    // A stage in a loud colour has the song's own there, and only what goes with it on top.
    let strong = |c: [f32; 3]| {
        let lab = palette::oklab(c);
        lab[1].hypot(lab[2])
    };
    let loud = strong(scheme.bg) >= 0.07;
    if loud {
        rest.retain(|c| *c != scheme.bg);
        rest.insert(0, scheme.bg);
    }
    let first = rest.first().copied().filter(|c| colourful(*c) > 0.12).unwrap_or(ink);
    let second = beside
        .filter(|_| loud)
        .and_then(|t| palette::away(t, &[palette::hue(palette::oklab(first))], 60.0))
        .map(|h| palette::lch(0.7, 0.17, h))
        .or_else(|| {
            rest.iter()
                .copied()
                .skip(1)
                .find(|c| colourful(*c) > 0.28 && (0..3).map(|i| (c[i] - first[i]).abs()).sum::<f32>() > 0.35)
        })
        .unwrap_or(first);
    let pop = lifted(palette::alight(first, mood), ground, 4.2);
    let air = night_air(linear(pop), mood);
    // One colour alone has the colour of its own shadows beside it, made bright.
    let pop2 = if second == first {
        let lab = palette::oklab(encoded(air));
        palette::lch(0.72, lab[1].hypot(lab[2]) * 1.45, lab[2].atan2(lab[1]).to_degrees())
    } else {
        lifted(palette::alight(second, mood), ground, 3.2)
    };
    Tones {
        ground: linear(ground),
        ink: linear(ink),
        pop: linear(pop),
        pop2: linear(pop2),
        deco: linear(pop2),
        air,
    }
}

/// The colour of the dark round a loud colour: what a photographer would put in the shadows,
/// off to the cold side of it, so a night is never one hue all over. Quiet for quiet moods.
fn night_air(pop: [f32; 3], mood: Mood) -> [f32; 3] {
    let lab = palette::oklab(encoded(pop));
    let (chroma, hue) = (lab[1].hypot(lab[2]), lab[2].atan2(lab[1]).to_degrees().rem_euclid(360.0));
    let hue = match hue {
        _ if chroma < 0.035 => 258.0,
        h if h < 42.0 => 298.0,
        h if h < 118.0 => 258.0,
        h if h < 172.0 => 222.0,
        h if h < 225.0 => 285.0,
        h if h < 285.0 => 318.0,
        h if h < 335.0 => 262.0,
        _ => 292.0,
    };
    let much = match mood {
        Mood::Bleak => 0.035,
        Mood::Grim => 0.055,
        Mood::Neutral => 0.095,
        Mood::Hype => 0.115,
        Mood::Sensual => 0.12,
    };
    linear(palette::lch(0.56, much, hue))
}

/// A line that hits hard: black, bone, and the scheme's strongest colour.
fn heavy_tones(film: &Film, shot: &Shot) -> Tones {
    let mut t = dark(film, shot.start + 0.01);
    t.ground = mul(t.ground, 0.35);
    t.ink = linear([0.94, 0.92, 0.88]);
    t
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::{
        ipc::{LyricLine, LyricsPayload, LyricsStatus},
        kinetic::{
            director::{direct, FilmInput},
            genre::Genre,
            FONT_FILES,
        },
    };

    /// A film of an invented song, with a beat.
    pub fn film() -> Film {
        film_by("Nobody Yet")
    }

    /// The same as if `artist` played it.
    fn film_by(artist: &str) -> Film {
        film_of(&LINES, artist)
    }

    pub const LINES: [&str; 16] = [
        "Paper lanterns over the canal tonight",
        "I kept your number in a coat I never wear",
        "Seven seconds till the traffic light",
        "Every window burning like a flare",
        "Louder louder till the ceiling breaks",
        "Hold me under neon rain",
        "Louder louder till the morning shakes",
        "Hold me under neon rain",
        "Silver engines humming in the dark",
        "We drew a map on the back of a receipt",
        "You said the river always finds the park",
        "I said the river never misses a beat",
        "Louder louder till the ceiling breaks",
        "Hold me under neon rain",
        "Louder louder till the morning shakes",
        "Hold me under neon rain",
    ];

    /// A film of a song that goes like this.
    pub fn film_of(lines: &[&str], artist: &str) -> Film {
        let lyrics = LyricsPayload {
            track_id: "show".into(),
            status: LyricsStatus::Synced,
            lines: lines
                .iter()
                .enumerate()
                .map(|(i, text)| LyricLine {
                    start_ms: 6000 + i as u64 * 3100 + if i >= 8 { 9000 } else { 0 },
                    end_ms: 0,
                    text: text.to_string(),
                    words: Vec::new(),
                })
                .collect(),
        };
        let mut film = direct(&FilmInput {
            track_id: "show",
            title: "Neon Rain",
            artist,
            album: "Tests",
            duration: 72.0,
            lyrics: &lyrics,
            cover: None,
            analysis: None,
            hearing: None,
            genres: &[],
            about: &crate::kinetic::genre::NOBODY,
            pictures: &[],
            look: None,
            explicit: false,
        });
        let (beats, downbeats) = crate::kinetic::music::grid(0.5, 0.0, 72.0);
        film.music.source = Source::Audio;
        film.music.tempo = 120.0;
        film.music.beats = beats;
        film.music.downbeats = downbeats;
        film
    }

    /// The lines of `film` as they stand in `world`, act by act and with their parts, every line
    /// set the same way when `staging` says so.
    pub fn stood(film: &Film, world: World, staging: Option<Staging>, covered: bool, aspect: f32, text: &mut TextEngine) -> Vec<(Vec<Station>, Vec<cast::Part>)> {
        let mut letters = Letters::default();
        let kit = kit::tests::kit();
        let mut out = Vec::new();
        let mut cast = cast(film);
        for part in cast.parts.iter_mut().filter(|p| !p.staging.fixed()) {
            part.staging = staging.unwrap_or(part.staging);
            // This is about lines that stand in the world.
            if part.staging.apart() {
                part.staging = Staging::Poster;
            }
        }
        for act in &cast.acts {
            let parts = &cast.parts[act.shots.clone()];
            let tones = tones(world, film, &film.shots[act.shots.start], None);
            let mut stations: Vec<Station> = act
                .shots
                .clone()
                .zip(parts)
                .map(|(i, part)| {
                    let mut st = Stager {
                        film,
                        shot: &film.shots[i],
                        text,
                        letters: &mut letters,
                        kit: &kit,
                        style: world::style(world, film, &tones, part.seed, 0.5),
                        aspect,
                        seed: part.seed,
                        key: part.key,
                        tones,
                        apart: None,
                        covered,
                        steady: false,
                        calm: false,
                        world,
                        share: singers::share(film, i, part.staging, act.role, part.seed, aspect, false),
                        plan: part.plan,
                    }
                    .build(part.staging);
                    st.shot = i;
                    st
                })
                .collect();
            for k in 1..stations.len() {
                stations[k - 1].end = stations[k].start;
            }
            walk::walk(world, &mut stations, parts, aspect, 0.6, &mut Rng::new(7));
            out.push((stations, parts.to_vec()));
        }
        out
    }

    /// The words of `film` that are out of the picture as they are sung.
    fn out_of_picture(film: &Film, world: World, staging: Option<Staging>, aspect: f32, text: &mut TextEngine) -> Vec<String> {
        let mut out = Vec::new();
        for (stations, parts) in stood(film, world, staging, false, aspect, text) {
            let eye = Eye {
                stations: &stations,
                aspect,
                motion: 0.0,
                seed: 1,
            };
            for (k, st) in stations.iter().enumerate() {
                for p in st.pieces.iter().filter(|p| p.life.is_none() && p.off > st.end) {
                    let t = (p.sung + 0.12).min(st.end - 0.02);
                    let (on, pose, _) = eye.at(t);
                    if on != k {
                        continue;
                    }
                    let (x, y, z) = pose.camera().project(p.middle(), aspect);
                    if x.abs() > 1.0 || y.abs() > 1.0 || z <= 0.0 {
                        let since = t - st.start;
                        out.push(format!(
                            "{world:?} at {aspect}: a word of a {:?} is at {x:.2} {y:.2} {z:.2}, {since:.2} s into it after a {:?}",
                            parts[k].staging, st.travel
                        ));
                    }
                }
            }
        }
        out
    }

    /// The camera never looks at the world from under its ground, however low it goes.
    #[test]
    fn the_camera_stays_above_the_ground() {
        let film = film();
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let mut under = Vec::new();
        for (aspect, world) in [0.6, 1.78].into_iter().flat_map(|a| World::ALL.map(|w| (a, w))) {
            for staging in [None, Some(Staging::Poster), Some(Staging::Tower), Some(Staging::Vista)] {
                for (stations, _) in stood(&film, world, staging, true, aspect, &mut text) {
                    let eye = Eye {
                        stations: &stations,
                        aspect,
                        motion: 0.0,
                        seed: 1,
                    };
                    let (from, to) = (stations[0].start, stations[stations.len() - 1].end);
                    for i in 0..((to - from) * 8.0) as usize {
                        let t = from + i as f32 / 8.0;
                        let (on, pose, _) = eye.at(t);
                        let high = pose.camera().eye.y - stations[on].ground;
                        if high < 0.2 && stations[on].levels.is_empty() {
                            under.push(format!("{world:?} at {aspect}: {high:.2} above it on a {:?} at {t:.2}", stations[on].staging));
                        }
                    }
                }
            }
        }
        assert!(under.is_empty(), "{} times:\n{}", under.len(), under[..under.len().min(20)].join("\n"));
    }

    /// Whoever dances where there is nothing to read has their head in the picture, and is never
    /// looked at from lower down than their knees.
    #[test]
    fn nobody_who_dances_is_looked_at_from_below() {
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        for artist in ["Somebody, Hatsune Miku", "Hatsune Miku, Kasane Teto"] {
            let film = film_of(&LINES, artist);
            assert!(!film.voices.is_empty());
            for (aspect, world) in [0.7, 1.53, 1.78].into_iter().flat_map(|a| [World::Arena, World::Roll, World::Stage, World::Sky].map(|w| (a, w))) {
                for (stations, _) in stood(&film, world, Some(Staging::Solo), false, aspect, &mut text) {
                    for st in stations.iter().filter(|s| s.staging == Staging::Solo) {
                        assert!(!st.places.is_empty() && st.looks.iter().all(|l| l.near.is_some()));
                        for i in 0..=20 {
                            let t = motion::lerp(st.start, st.end - 0.03, i as f32 / 20.0);
                            let camera = st.pose(t, aspect).camera();
                            let mut there = 0;
                            for p in &st.places {
                                let high = (camera.eye.y - p.spot.foot.y) / p.spot.size;
                                assert!(high > 0.55, "{world:?} at {aspect}: seen from {high:.2} of her size at {t:.2}");
                                let (x, y, far) = camera.project(p.eyes(), aspect);
                                there += usize::from(far > 0.5 && x.abs() < 0.9 && y.abs() < 0.92);
                            }
                            assert!(there > 0, "{world:?} at {aspect}: nobody's face is in the picture at {t:.2}");
                        }
                    }
                }
            }
        }
    }

    /// Whoever sings is there for most of a song, dances wherever nobody sings, and is nowhere
    /// in a song of somebody else.
    #[test]
    fn whoever_sings_is_there_for_most_of_it() {
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let mut there = |artist: &str, aspect: f32| {
            let film = film_of(&LINES, artist);
            let (mut all, mut with, mut bare, mut danced) = (0.0, 0.0, 0.0, 0.0);
            for (stations, parts) in stood(&film, World::Arena, None, false, aspect, &mut text) {
                for (st, part) in stations.iter().zip(&parts) {
                    let long = st.end - st.start;
                    let on = if st.places.is_empty() && st.share.is_none() { 0.0 } else { long };
                    all += long;
                    with += on;
                    if part.staging.wordless() && !matches!(part.staging, Staging::Title | Staging::Break | Staging::Outro) {
                        bare += long;
                        danced += on;
                    }
                }
            }
            (with / all, danced / f32::max(bare, 0.01))
        };
        for artist in ["Somebody, Hatsune Miku", "Kasane Teto", "Hatsune Miku, Kasane Teto"] {
            for aspect in [1.0, 1.53, 1.78] {
                let (with, danced) = there(artist, aspect);
                assert!(with > 0.6, "{artist} at {aspect}: there for {:.0}% of it", with * 100.0);
                assert!(danced > 0.6, "{artist} at {aspect}: {:.0}% of what is left without words is danced", danced * 100.0);
            }
        }
        assert_eq!(there("Somebody", 1.53).0, 0.0);
    }

    /// Nobody sings cut in half by the edge of the picture: whoever is there beside a line has
    /// their head in it, wherever the dance takes them meanwhile.
    #[test]
    fn whoever_sings_is_whole_in_the_picture() {
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let kit = kit::tests::kit();
        for (artist, aspect) in [("Somebody, Hatsune Miku", 1.6), ("Kasane Teto", 0.9), ("Hatsune Miku, Kasane Teto", 1.78)] {
            let film = film_of(&LINES, artist);
            let steps = Steps::of(&film, &film.music, 0.0, &singers::dancers(&film));
            let dance = singers::Dance { steps: &steps, music: &film.music, shift: 0.0 };
            let (mut all, mut off, mut longest) = (0, 0, 0.0f32);
            for (act, (mut stations, _)) in cast(&film).acts.iter().zip(stood(&film, World::Arena, None, false, aspect, &mut text)) {
                enter(&film, act, &kit, aspect, &mut stations, &mut [], &mut Vec::new(), Some(&dance));
                for st in stations.iter().filter(|s| s.share.is_some() || s.home) {
                    for p in &st.places {
                        // In a picture of one of them the other may stand beside it.
                        let whom = st.whom((p.from + p.to) * 0.5);
                        if whom != 0 && whom & (1 << p.who as u8) == 0 {
                            continue;
                        }
                        let dancer = p.who.dancer().expect("one who dances");
                        let mut since = p.from;
                        for i in 0..((p.to - p.from) / 0.05) as usize {
                            let t = p.from + i as f32 * 0.05;
                            let (whole, _) = dancer.at(&dance.step(p, st, dancer, t, false), t, [0.0; 2]);
                            let head = whole.at[4] + whole.turn[4] * Vec3::Y * 0.11;
                            let mut camera = st.pose(t, aspect).camera();
                            if st.home {
                                camera.eye += singers::along(st, &dance, t);
                            }
                            let (x, y, far) = camera.project(p.stands(t).over(head), aspect);
                            all += 1;
                            if far > 0.0 && x.abs() < 1.0 && y.abs() < 1.0 {
                                since = t;
                            } else {
                                off += 1;
                                longest = longest.max(t - since);
                            }
                        }
                    }
                }
            }
            println!("{artist}: a head is out of {off} of {all} pictures, for {longest:.2} s at most");
            assert!(all > 300 && off * 60 < all && longest < 0.5, "{artist}: {off} of {all}, {longest:.2} s");
        }
    }

    /// Whoever goes along with the camera to another place sets off from right where they were,
    /// is there all the way and comes to stand where they are meant to.
    #[test]
    fn nobody_is_gone_on_the_way_over() {
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let kit = kit::tests::kit();
        let mut film = film_of(&LINES, "Hatsune Miku, Kasane Teto");
        let steps = Steps::of(&film, &film.music, 0.0, &singers::dancers(&film));
        let same = |a: singers::Spot, b: singers::Spot| a.foot.distance(b.foot) + (a.size - b.size).abs() + (a.over(Vec3::X).distance(b.over(Vec3::X))) < 1e-2;
        let mut ways = 0;
        for (id, world) in (0..10).flat_map(|id| [World::Arena, World::Roll, World::City].map(|w| (id, w))) {
            film.track_id = format!("way{id}");
            let dance = singers::Dance { steps: &steps, music: &film.music, shift: 0.0 };
            for (act, (mut stations, _)) in cast(&film).acts.iter().zip(stood(&film, world, None, false, 1.6, &mut text)) {
                enter(&film, act, &kit, 1.6, &mut stations, &mut [], &mut Vec::new(), Some(&dance));
                let mut before: [Option<singers::Place>; 2] = [None; 2];
                for p in stations.iter().flat_map(|s| &s.places) {
                    if let (Some(over), Some(was)) = (p.came, before[p.who as usize]) {
                        assert!(was.to == over.at && was.gone(over.at).is_none() && was.gone(over.at - 0.01) == Some(0.0), "{world:?} at {:.2}: gone before", over.at);
                        assert!(same(was.stands(over.at), p.stands(over.at)), "{world:?} at {:.2}: from {:?} and not {:?}", over.at, p.stands(over.at), was.stands(over.at));
                        assert!((0..=20).all(|k| p.gone(motion::lerp(over.at, p.to.min(over.at + over.dur) - 0.01, k as f32 / 20.0)) == Some(0.0)));
                        assert!(same(p.stands(over.at + over.dur - 1e-4), p.stands(f32::MAX)), "{world:?} at {:.2}: not where they are meant to be", over.at);
                        ways += 1;
                    }
                    before[p.who as usize] = Some(*p);
                }
            }
        }
        println!("{ways} ways over");
        assert!(ways > 3, "only {ways}");
    }

    /// The same words by two artists who have nothing in common: other places, other letters,
    /// another print of the film, other names on the signs.
    #[test]
    fn two_artists_look_nothing_alike() {
        let (indie, bass) = (film_by("TV Girl"), film_by("Chase & Status"));
        let played = |film: &Film| cast(film).acts.iter().map(|a| a.world).collect::<Vec<_>>();
        let (a, b) = (played(&indie), played(&bass));
        assert!(a.iter().all(|w| !b.contains(w)), "{a:?} and {b:?}");
        assert_ne!(indie.typo.big, bass.typo.big);
        assert_ne!(indie.typo.small, bass.typo.small);
        assert_ne!(indie.genre.map(Genre::stock), bass.genre.map(Genre::stock));
        assert!(indie.gear.iter().all(|t| !bass.gear.contains(t)), "{:?} and {:?}", indie.gear, bass.gear);
        // Signs say who plays it, the song's name and what is theirs, whole.
        let said = places::names(&bass);
        assert_eq!(said[..2], ["CHASE & STATUS", "NEON RAIN"]);
        assert_eq!(said[2..], bass.refs);
        assert!(!bass.refs.is_empty() && bass.refs.iter().all(|r| !indie.refs.contains(r)));
        // Nothing is made up about an artist nobody knows.
        assert_eq!(places::names(&film()), ["NOBODY YET", "NEON RAIN"]);
    }

    /// However a line is meant to be set, and wherever, in the world or on a ground of its own,
    /// by one camera or several, its words can be read as they are sung.
    #[test]
    fn auditioned_lines_can_be_read() {
        let film = film();
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let mut letters = Letters::default();
        let kit = kit::tests::kit();
        let cast = cast(&film);
        let mut bad = Vec::new();
        let (mut sum, mut n) = (0.0, 0);
        for aspect in [0.6, 1.78] {
            for world in [World::Studio, World::City, World::Room] {
                let tones = tones(world, &film, &film.shots[1], None);
                for staging in Staging::ALL.into_iter().filter(|s| !s.fixed()) {
                    for (i, shot) in film.shots.iter().enumerate().filter(|(i, _)| !cast.parts[*i].staging.fixed()) {
                        let part = &cast.parts[i];
                        let until = film.shots.get(i + 1).map_or(film.duration, |s| s.start);
                        let apart = (staging.apart() || i % 3 == 0).then(|| ground(&film, world, shot, tones, i as u8, 7));
                        let (tones, style) = match &apart {
                            Some((paint, other)) => {
                                let own = apart::tones(paint, other);
                                let style = world::style(World::Studio, &film, &own, part.seed, 0.5);
                                (own, apart::style(style, paint, other, i % 2 == 0, part.seed))
                            }
                            None => (tones, world::style(world, &film, &tones, part.seed, 0.5)),
                        };
                        let mut stager = Stager {
                            film: &film,
                            shot,
                            text: &mut text,
                            letters: &mut letters,
                            kit: &kit,
                            style,
                            aspect,
                            seed: part.seed,
                            key: part.key,
                            tones,
                            apart,
                            covered: i % 2 == 0,
                            steady: false,
                            calm: false,
                            world,
                            share: None,
                            plan: None,
                        };
                        let (st, set) = audition(&mut stager, staging, world, until);
                        let score = sight::judge(&st, &kit, aspect, until);
                        sum += score;
                        n += 1;
                        if score < 0.75 {
                            bad.push(format!("{world:?} at {aspect}: line {i} meant for {staging:?}, set as {set:?}, scores {score:.2}"));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{} of {n} lines are hard to read:\n{}", bad.len(), bad.join("\n"));
        assert!(sum / n as f32 > 0.94, "{:.3} on the whole", sum / n as f32);
    }

    /// For somebody who wants it to keep still a line is one picture: its camera never moves,
    /// and every word waits in its place in it from the start.
    #[test]
    fn a_still_film_keeps_still() {
        let film = film();
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let mut letters = Letters::default();
        let kit = kit::tests::kit();
        let mut bad = Vec::new();
        for (aspect, world) in [0.6, 1.78].into_iter().flat_map(|a| World::ALL.map(|w| (a, w))) {
            let mut cast = cast(&film);
            cast.acts.iter_mut().for_each(|a| a.world = world);
            still::calmed(&mut cast, &film);
            let tones = tones(world, &film, &film.shots[1], None);
            for (i, shot) in film.shots.iter().enumerate() {
                let part = &cast.parts[i];
                let until = film.shots.get(i + 1).map_or(film.duration, |s| s.start);
                let mut stager = Stager {
                    film: &film,
                    shot,
                    text: &mut text,
                    letters: &mut letters,
                    kit: &kit,
                    style: world::style(world, &film, &tones, part.seed, 0.5),
                    aspect,
                    seed: part.seed,
                    key: part.key,
                    tones,
                    apart: None,
                    covered: false,
                    steady: true,
                    calm: true,
                    world,
                    share: None,
                    plan: None,
                };
                let (mut st, set) = audition(&mut stager, part.staging, world, until);
                st.end = until;
                let camera = |k: f32| st.pose(motion::lerp(st.start, until, k), aspect).camera();
                let first = camera(0.0);
                if [0.3, 0.6, 0.99].into_iter().any(|k| camera(k).eye.distance(first.eye) > 1e-3 || (camera(k).spread - first.spread).abs() > 1e-4) {
                    bad.push(format!("{world:?} at {aspect}: the camera moves in line {i}, a {set:?}"));
                }
                for p in st.pieces.iter().filter(|p| p.of != usize::MAX && p.life.is_none()) {
                    let (x, y, z) = first.project(p.middle(), aspect);
                    if x.abs() > 1.0 || y.abs() > 1.0 || z <= 0.0 {
                        bad.push(format!("{world:?} at {aspect}: word {} of line {i}, a {set:?}, is at {x:.2} {y:.2} {z:.2}", p.of));
                    }
                    if !set.fixed() && (p.on > st.start || p.come != station::Come::Light) {
                        bad.push(format!("{world:?} at {aspect}: word {} of line {i}, a {set:?}, is not there from the start", p.of));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{} times:\n{}", bad.len(), bad[..bad.len().min(20)].join("\n"));
    }

    /// What stands behind a word never has its colour, and what has none behind it keeps its own.
    #[test]
    fn nothing_behind_a_word_has_its_colour() {
        let film = film();
        let t = tones(World::Studio, &film, &film.shots[1], None);
        for c in [t.ink, t.pop, t.pop2, t.deco, t.ground] {
            assert_eq!(sight::behind(c, &[], &t), c);
            for words in [vec![t.ink], vec![t.pop], vec![t.ink, t.pop], vec![[0.9; 3], t.ink]] {
                let now = sight::behind(c, &words, &t);
                let least = words.iter().map(|w| sight::gap(*w, now)).fold(f32::MAX, f32::min);
                let ground = words.iter().map(|w| sight::gap(*w, t.ground)).fold(f32::MAX, f32::min);
                assert!(least >= ground.min(0.239), "{c:?} behind {words:?} becomes {now:?}, {least:.2} off");
            }
        }
    }

    /// A lamp right behind a word is turned down; one beside it, one before it and one that goes
    /// round it like a frame shine on.
    #[test]
    fn a_lamp_behind_a_word_is_turned_down() {
        use glam::{Mat4, Quat};

        use crate::space::{How, Stuff};

        let film = film();
        let kit = kit::tests::kit();
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let (mut stations, _) = stood(&film, World::Stage, Some(Staging::Poster), false, 1.78, &mut text).remove(0);
        // One word by itself, so that no other has the lamps behind it.
        stations.truncate(1);
        let st = &mut stations[0];
        st.pieces.retain(|p| p.of != usize::MAX);
        st.pieces.truncate(1);
        let p = &st.pieces[0];
        let eye = st.pose(p.sung + 0.05, 1.78).camera().eye;
        let (middle, away) = (p.middle(), (p.middle() - eye).normalize());
        let turn = Quat::from_rotation_arc(Vec3::Z, -away);
        let aside = turn * Vec3::X;
        let lamp = |at: Vec3, size: f32, stuff: Stuff| {
            let mut b = Body::new(Mat4::from_scale_rotation_translation(Vec3::new(size, size, 0.1), turn, at));
            b.color[..3].copy_from_slice(&p.finish.face);
            b.mat = [stuff as u32 as f32, 0.0, 0.0, 1.0];
            b
        };
        let far = 60.0;
        let mut list = List::default();
        list.push(kit.cube, How::SET, lamp(middle + away * 3.0, 6.0, Stuff::Glow));
        list.push(kit.quad, How::SET, lamp(middle + away * 3.0, 6.0, Stuff::Screen));
        list.push(kit.cube, How::SET, lamp(middle + away * 3.0 + aside * far, 6.0, Stuff::Glow));
        list.push(kit.cube, How::SET, lamp(eye + away * 0.5, 0.2, Stuff::Glow));
        list.push(kit.frame, How::SET, lamp(middle + away * 3.0, far, Stuff::Glow));
        let ways = sight::Way::all(&stations, 1.78);
        assert_eq!(sight::dim(&mut list, &stations, &ways, &kit), 2);
        let all: Vec<Body> = list.items().map(|i| *i.2).collect();
        assert!(all[0].mat[3] < 0.7, "the lamp behind it still shines at {}", all[0].mat[3]);
        assert!(all[1].mat[1] < -0.3, "the screen behind it is still at {}", 1.0 + all[1].mat[1]);
        assert!(all[2..].iter().all(|b| b.mat[3] == 1.0 && b.mat[1] == 0.0));
    }

    /// Every word is in the picture as it is sung, in every world, staging and window.
    #[test]
    fn sung_words_are_in_the_picture() {
        let film = film();
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let mut out = Vec::new();
        for aspect in [0.6, 1.78] {
            for world in World::ALL {
                out.extend(out_of_picture(&film, world, None, aspect, &mut text));
            }
            for staging in Staging::ALL.into_iter().filter(|s| !s.fixed() && !s.apart()) {
                out.extend(out_of_picture(&film, World::Studio, Some(staging), aspect, &mut text));
                out.extend(out_of_picture(&film, World::City, Some(staging), aspect, &mut text));
            }
        }
        assert!(out.is_empty(), "{} out of the picture:\n{}", out.len(), out.join("\n"));
    }
}

//! What whoever has the night shift reads off the screen: which camera it is, what time it is,
//! how much power is left, and where in the house they are looking. It is printed on the
//! picture, in corners that no word is set in.

use glam::{Mat4, Vec3};

use super::{
    cast::World,
    kit::Kit,
    letters::{Letters, Make},
    motion::sat,
    world::{four, mix, mul},
};
use crate::{
    kinetic::film::{Face, Film, Page},
    space::{Body, Camera, Engine, How, List, Stuff},
    text::TextEngine,
};

/// How far before the lens it hangs: beyond where things melt that come too close.
const NEAR: f32 = 1.0;

/// How long one of the band is at the lens before the picture is cut.
pub const POUNCE: f32 = 0.8;

/// How long after the song's last card comes up five turns to six on it.
pub const LAST: f32 = 1.6;

/// When the shift is over: on the song's last card, or else with the song.
pub fn dawn(film: &Film) -> f32 {
    let last = film.shots.last().filter(|s| s.page.page == Page::Outro).map(|s| s.start + LAST);
    last.unwrap_or(film.duration).max(1.0)
}

/// What there is to read.
pub struct Watch {
    /// How much of the shift is over.
    pub over: f32,
    pub room: World,
    /// Which line it is: the cameras take turns.
    pub line: usize,
    /// How loud it is, for that is what takes the power.
    pub loud: f32,
    /// Whether the lamp of the recorder is lit.
    pub lit: bool,
    pub ink: [f32; 3],
    pub pop: [f32; 3],
}

/// The hour on the clock.
pub fn hour(over: f32) -> &'static str {
    ["12", "1", "2", "3", "4", "5", "6"][((over.max(0.0) * 6.0) as usize).min(6)]
}

/// What a room is called, its number, and where it is on the plan: left, bottom, right, top.
fn room(world: World) -> (&'static str, usize, [f32; 4]) {
    match world {
        World::Showtime => ("SHOW STAGE", 1, [0.3, 0.78, 0.78, 1.0]),
        World::Passage => ("BACK HALL", 7, [0.84, 0.2, 1.0, 1.0]),
        World::Office => ("CONTROL", 11, [0.5, 0.0, 0.84, 0.2]),
        _ => ("PARTY HALL", 3, [0.24, 0.2, 0.84, 0.78]),
    }
}

/// The rest of the house: nobody has a camera there.
const REST: [[f32; 4]; 3] = [[0.0, 0.46, 0.24, 0.78], [0.0, 0.1, 0.24, 0.46], [0.24, 0.04, 0.5, 0.2]];

struct Print<'a> {
    list: &'a mut List,
    kit: &'a Kit,
    letters: &'a mut Letters,
    text: &'a mut TextEngine,
    engine: &'a mut Engine,
    /// From the picture, half its height being 1, to the world.
    onto: Mat4,
}

impl Print<'_> {
    fn body(&mut self, mesh: crate::space::MeshId, m: Mat4, c: [f32; 3]) {
        let mut body = Body::new(self.onto * m);
        body.color = four(c, 1.0);
        body.side = four(c, 1.0);
        body.mat = [Stuff::Overlay as u32 as f32, 0.0, 0.0, 0.0];
        self.list.push(mesh, How::OVERLAY, body);
    }

    /// Words with their foot at `y`, from `x` to the right, or up to it. Returns how wide.
    fn say(&mut self, words: &str, [x, y]: [f32; 2], cap: f32, up_to: bool, c: [f32; 3]) -> f32 {
        let face = Face::Vt323;
        let sizes = self.letters.sizes(self.text, face);
        let size = cap / sizes.cap.max(0.1);
        let set: Vec<_> = words.split(' ').filter_map(|w| self.letters.word(self.text, face, w)).collect();
        let gap = sizes.space * 0.8;
        let wide = (set.iter().map(|w| w.width()).sum::<f32>() + gap * set.len().saturating_sub(1) as f32) * size;
        let mut at = if up_to { x - wide } else { x };
        for word in &set {
            for l in &word.letters {
                let Some(mesh) = self.letters.mesh(self.engine, l.glyph, Make::Flat) else { continue };
                let place = Vec3::new(at + (l.at.x - word.ink[0]) * size, y + l.at.y * size, 0.0);
                self.body(mesh, Mat4::from_translation(place) * Mat4::from_scale(Vec3::new(size, size, 1.0)), c);
            }
            at += (word.width() + gap) * size;
        }
        wide
    }

    /// A box from its left foot to its right head.
    fn fill(&mut self, [a, b, c, d]: [f32; 4], color: [f32; 3]) {
        let m = Mat4::from_translation(Vec3::new((a + c) * 0.5, (b + d) * 0.5, 0.0)) * Mat4::from_scale(Vec3::new(c - a, d - b, 1.0));
        self.body(self.kit.quad, m, color);
    }

    /// Its edge, `thick`.
    fn edge(&mut self, [a, b, c, d]: [f32; 4], thick: f32, color: [f32; 3]) {
        for side in [[a, b, c, b + thick], [a, d - thick, c, d], [a, b, a + thick, d], [c - thick, b, c, d]] {
            self.fill(side, color);
        }
    }
}

/// Prints it on the picture that `camera` takes.
#[allow(clippy::too_many_arguments)]
pub fn print(list: &mut List, kit: &Kit, letters: &mut Letters, text: &mut TextEngine, engine: &mut Engine, camera: &Camera, aspect: f32, w: &Watch) {
    let [right, up, fwd] = camera.axes();
    let k = camera.spread * NEAR;
    let onto = Mat4::from_cols((right * k).extend(0.0), (up * k).extend(0.0), (-fwd * k).extend(0.0), (camera.eye + fwd * NEAR).extend(1.0));
    let mut p = Print { list, kit, letters, text, engine, onto };
    // On a tall picture there is less room across.
    let s = (aspect / 1.5).clamp(0.5, 1.0);
    let (x, y) = (aspect - 0.09 * s, 0.93);
    let (ink, faint) = (mul(w.ink, 0.86), mix(mul(w.ink, 0.42), mul(w.pop, 0.42), 0.4));
    let (name, camera, _) = room(w.room);

    // The recorder's lamp, the camera, the room.
    let dot = 0.05 * s;
    if w.lit {
        let m = Mat4::from_translation(Vec3::new(-x + dot * 0.5, y - 0.03 * s, 0.0)) * Mat4::from_scale(Vec3::new(dot, dot, 0.001));
        p.body(kit.ball, m, w.pop);
    }
    p.say(&format!("CAM {:02}", camera + w.line % 2), [-x + dot * 1.5, y - 0.06 * s], 0.06 * s, false, ink);
    p.say(name, [-x, y - 0.13 * s], 0.045 * s, false, faint);

    // The time.
    let am = p.say("AM", [x, y - 0.09 * s], 0.05 * s, true, ink);
    p.say(hour(w.over), [x - am - 0.03 * s, y - 0.09 * s], 0.09 * s, true, ink);

    // What is left of the power, and how fast it goes.
    let left = 1.0 - sat(w.over) * 0.99;
    let said = format!("{:.0}%", left * 100.0);
    let foot = -y;
    let [bw, bh] = [0.2 * s, 0.075 * s];
    let low = left < 0.2;
    p.edge([-x, foot, -x + bw, foot + bh], 0.007 * s, ink);
    p.fill([-x + bw, foot + bh * 0.3, -x + bw + 0.014 * s, foot + bh * 0.7], ink);
    let cells = (left * 5.0).ceil().clamp(1.0, 5.0) as i32;
    for i in 0..cells {
        let step = (bw - 0.02 * s) / 5.0;
        let from = -x + 0.013 * s + step * i as f32;
        p.fill([from, foot + 0.014 * s, from + step * 0.78, foot + bh - 0.014 * s], if low { w.pop } else { ink });
    }
    p.say(&said, [-x + bw + 0.04 * s, foot + 0.012 * s], 0.05 * s, false, if low { w.pop } else { ink });
    let draw = 1 + (sat(w.loud) * 4.0).round() as i32;
    for i in 0..5 {
        let from = -x + 0.03 * s * i as f32;
        p.fill([from, foot + bh + 0.025 * s, from + 0.02 * s, foot + bh + 0.055 * s], if i < draw { w.pop } else { mul(faint, 0.6) });
    }

    // The house from above, the room they are looking at lit up.
    let [pw, ph] = [0.32 * s, 0.2 * s];
    let on = |r: [f32; 4]| [x - pw + r[0] * pw, foot + r[1] * ph, x - pw + r[2] * pw, foot + r[3] * ph];
    let thick = 0.0055 * s;
    for r in REST {
        p.edge(on(r), thick, faint);
    }
    for world in [World::Showtime, World::Passage, World::Office, World::Parlour] {
        let r = on(room(world).2);
        if world == w.room {
            p.fill(r, mul(w.pop, 0.5));
        }
        p.edge(r, thick, if world == w.room { ink } else { faint });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_night_ends_at_six() {
        assert_eq!([0.0, 0.1, 0.17, 0.5, 0.99, 1.0, 1.4].map(hour), ["12", "12", "1", "3", "5", "6", "6"]);
    }

    #[test]
    fn no_two_rooms_lie_on_each_other() {
        let mut all: Vec<[f32; 4]> = REST.to_vec();
        all.extend([World::Showtime, World::Passage, World::Office, World::Parlour].map(|w| room(w).2));
        for (i, a) in all.iter().enumerate() {
            assert!(a[0] < a[2] && a[1] < a[3] && a[0] >= 0.0 && a[1] >= 0.0 && a[2] <= 1.0 && a[3] <= 1.0);
            for b in &all[..i] {
                let over = |k: usize| a[k + 2].min(b[k + 2]) - a[k].max(b[k]);
                assert!(over(0) < 0.001 || over(1) < 0.001, "{a:?} lies on {b:?}");
            }
        }
    }
}

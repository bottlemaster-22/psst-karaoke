//! Three more places: a warehouse at night, a record lover's room, and an open road.

use glam::{Mat4, Quat, Vec3};

use super::{
    cast::World,
    folk,
    gear::{self, Coat},
    letters::Make,
    motion::lerp,
    staging::title_words,
    world::{contrast_on, four, lettering, luma, mix, mul, near, poster, rx, ry, rz, Builder, Rig},
};
use crate::{
    kinetic::{
        director::Rng,
        film::{Film, Mood, PictureKind},
        genre::Thing,
        music::Source,
    },
    space::{Act as Moves, Air, How, Stuff},
};

/// How well a colour holds when it is painted dark: greys have nothing to hold, and yellow turns
/// to mud.
fn holds(c: [f32; 3]) -> f32 {
    let (low, high) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]).max(1e-3));
    let muddy = if c[2] < c[0].min(c[1]) { c[0].min(c[1]) / high } else { 0.0 };
    (high - low) / high * (1.0 - 0.8 * muddy)
}

/// A colour made as bright as `l`, whatever it was.
fn toned(c: [f32; 3], l: f32) -> [f32; 3] {
    mul(c, l / luma(c).max(0.02))
}

/// What stands in capitals on signs and bills: the song, who plays it, and what is known of
/// them; never anything made up.
pub(super) fn names(film: &Film) -> Vec<String> {
    let mut out = vec![film.player().to_uppercase(), title_words(&film.title).to_uppercase()];
    out.extend(film.refs.iter().cloned());
    out.retain(|n| !n.is_empty());
    out.dedup();
    out
}

/// A dark hall with walls of loudspeakers down both sides, lamps cutting through the smoke, and
/// the largest wall of all at its end.
pub fn rave(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let mut rig = Rig::new();
    let dark = mix([0.0035; 3], mul(t.air, 0.026), 0.8);
    let haze = mix(t.pop2, t.air, 0.4);
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(0.25, 0.9, 0.5).normalize().to_array(), 0.75);
        g.key = [0.5, 0.52, 0.56, 0.008];
        g.high = four(mix(mul(t.air, 0.2), [0.035; 3], 0.4), 0.0);
        g.low = four(mix(mul(t.pop2, 0.09), [0.03; 3], 0.4), 0.0);
        g.rim = four(t.pop2, 1.4);
        g.sky_high = four(dark, 0.0);
        g.sky_low = four(mix(dark, mul(haze, 0.09), 0.75), 3.0);
        g.fog = [0.03, 11.0, 0.93, 0.0];
        g.ground = [0.0, 0.72, 5.0, 4.4];
        g.ground_a = [0.022, 0.023, 0.025, 0.06];
        g.dust = [1.0, 0.03, 1.0, 10.0];
        g.dust_col = four(mix(t.pop, [1.0; 3], 0.4), 0.4);
        rig.dust = 240;
    }
    rig.post.bloom = [0.82, 1.0, 0.16, 0.0];
    rig.post.grade = [1.1, 1.1, 1.08, 0.62];
    rig.post.lens[3] = 0.6;
    let (lo, hi) = b.extent();
    let mid = (lo.x + hi.x) * 0.5;
    let half = ((hi.x - lo.x) * 0.5 + 2.8).max(8.2);
    let top = (hi.y + 3.0).max(9.5);
    let (from, to) = (hi.z + 14.0, lo.z - 34.0);
    let black = [0.02, 0.02, 0.022];
    let steel = [0.07, 0.07, 0.075];
    let names = names(b.film);
    let big = b.film.typo.big;
    let small = b.film.typo.small;
    // The walls and the roof.
    let zm = (from + to) * 0.5;
    let wall = mix([0.03; 3], mul(t.air, 0.06), 0.5);
    for s in [-1.0f32, 1.0] {
        b.solid(kit.cube, How::SET, Vec3::new(mid + s * (half + 3.0), top * 0.5, zm), Quat::IDENTITY, Vec3::new(0.4, top + 1.0, from - to), wall, wall, Stuff::Matte, 0.0);
    }
    b.solid(kit.cube, How::SET, Vec3::new(mid, top + 0.7, zm), Quat::IDENTITY, Vec3::new(half * 2.0 + 7.0, 0.3, from - to), mul(wall, 0.6), mul(wall, 0.6), Stuff::Matte, 0.0);
    // Stacks of loudspeakers, columns between them with bills pasted on.
    let coat = Coat { shell: black, dark: [0.008; 3], trim: steel, lit: t.pop, lit2: t.pop2, glow: 2.0, flat: false };
    let step = 7.4;
    let n = ((from - to) / step) as i32;
    let bpm = (b.film.music.source == Source::Audio && b.film.music.tempo > 60.0).then(|| format!("{:.0} BPM", b.film.music.tempo));
    for s in [-1.0f32, 1.0] {
        for k in 0..n {
            let z = from - (k as f32 + if s > 0.0 { 0.5 } else { 0.85 }) * step;
            let foot = Vec3::new(mid + s * (half + 1.0), 0.0, z);
            let yaw = -s * (62.0f32).to_radians();
            // Two abreast, one of them higher.
            for (dx, r) in [(0.0, 2.6), (-3.1, 2.15)] {
                gear::stand(b, Thing::Speakers, foot + Vec3::Z * dx, yaw, r, coat);
            }
            let x = mid + s * (half + 0.3);
            let at = Vec3::new(x, top * 0.5, z + step * 0.52);
            b.solid(kit.cube, How::SOLID, at, Quat::IDENTITY, Vec3::new(0.9, top, 0.9), [0.05, 0.05, 0.052], [0.05, 0.05, 0.052], Stuff::Stone, 0.0);
            // Hazard paint round its foot.
            let paint = b.solid(kit.cube, How::SET, Vec3::new(x, 0.7, at.z), Quat::IDENTITY, Vec3::new(0.94, 1.4, 0.94), mul(mix(t.pop, [1.0, 0.7, 0.05], 0.3), 0.32), [0.01; 3], Stuff::Stripes, 0.2);
            paint.fx[2] = 3.0;
            // A bar of light up it, on the beat.
            let c = if (k + i32::from(s > 0.0)) % 2 == 0 { t.pop } else { t.pop2 };
            let bar = b.lamp(kit.cube, Vec3::new(x - s * 0.5, 1.9 + (top - 3.2) * 0.5, at.z + 0.2), Quat::IDENTITY, Vec3::new(0.07, top - 3.2, 0.07), c, 2.4, 0.8);
            bar.act = [Moves::Bar as u32 as f32, k as f32 * 3.0 + s, 0.55, 0.0];
            if k % 2 == 0 {
                bill(b, Vec3::new(x, 3.1, at.z + 0.47), 0.82, 1.2, &names, bpm.as_deref(), k as usize);
            }
        }
    }
    // Steel across the hall, lamps on it that sweep, and tubes that flash.
    let every = 9.0;
    let n = ((from - to) / every) as i32;
    for k in 0..n {
        let z = from - 6.0 - k as f32 * every;
        for y in [top - 0.3, top + 0.35] {
            b.solid(kit.cube, How::SET, Vec3::new(mid, y, z), Quat::IDENTITY, Vec3::new(half * 2.0 + 5.0, 0.1, 0.1), steel, steel, Stuff::Gloss, 0.5);
        }
        for i in 0..12 {
            let x = mid + (i as f32 - 5.5) * half * 2.0 / 11.0;
            b.solid(kit.cube, How::SET, Vec3::new(x, top + 0.02, z), rz(if i % 2 == 0 { 42.0 } else { -42.0 }), Vec3::new(0.05, 0.92, 0.05), steel, steel, Stuff::Gloss, 0.5);
        }
        let c = if k % 2 == 0 { t.pop } else { t.pop2 };
        let phase = k as f32 * 1.7;
        if k % 3 == 1 {
            // White tubes: they are what the drums light.
            for s in [-1.0, 0.0, 1.0] {
                b.lamp(kit.cube, Vec3::new(mid + s * half * 0.55, top - 0.62, z), Quat::IDENTITY, Vec3::new(half * 0.42, 0.1, 0.1), [0.9, 0.96, 1.0], 3.2, 1.0);
            }
            continue;
        }
        for s in [-0.62f32, 0.62] {
            let head = Vec3::new(mid + s * half, top - 0.75, z);
            let act = [Moves::Sweep as u32 as f32, phase + s, 0.55, 0.9 + 0.6 * b.energy];
            b.solid(kit.block, How::SET, head, Quat::IDENTITY, Vec3::new(0.62, 0.7, 0.62), black, black, Stuff::Gloss, 0.5).act = act;
            b.air(Air::Glow, kit.quad, How::LIGHT, head - Vec3::Y * 0.4, Quat::IDENTITY, Vec3::splat(2.2), c, 0.9, 1.0);
            b.air(Air::Beam, kit.ray, How::LIGHT, head, Quat::IDENTITY, Vec3::new(2.6, top + 3.0, 2.6), c, 0.34, 1.0).act = act;
        }
        // A fan of thin beams.
        if k % 3 == 0 {
            let root = Vec3::new(mid, top - 0.6, z - 0.3);
            for i in 0..9 {
                let lean = (i as f32 - 4.0) * 17.0;
                let ray = b.air(Air::Beam, kit.ray, How::LIGHT, root, rz(lean), Vec3::new(0.13, 26.0, 0.13), t.pop, 1.6, 1.0);
                ray.act = [Moves::Sweep as u32 as f32, phase, 0.34, 0.8];
            }
            b.air(Air::Glow, kit.quad, How::LIGHT, root, Quat::IDENTITY, Vec3::splat(1.7), t.pop, 0.9, 1.0);
        }
    }
    // The end of it: one wall of sound, the name over it in light.
    let end = to + 3.0;
    for i in 0..6 {
        let x = mid + (i as f32 - 2.5) * 3.1;
        gear::stand(b, Thing::Speakers, Vec3::new(x, 0.0, end), 0.0, 3.0, coat);
        gear::stand(b, Thing::Speakers, Vec3::new(x, 5.4, end - 0.2), 0.0, 2.5, coat);
    }
    let m = Mat4::from_translation(Vec3::new(mid, 8.0, end + 3.0));
    b.sign(&names[0].clone(), big, Make::Solid, m, half * 1.7, 2.0, t.pop, 2.2, 0.7);
    if let Some(bpm) = &bpm {
        let m = Mat4::from_translation(Vec3::new(mid, 6.1, end + 3.0));
        b.sign(bpm, small, Make::Flat, m, half, 0.6, t.pop2, 1.7, 0.3);
    }
    b.air(Air::Glow, kit.quad, How::LIGHT, Vec3::new(mid, 5.0, end + 1.6), Quat::IDENTITY, Vec3::new(44.0, 30.0, 1.0), haze, 0.5, 1.0);
    folk::crowd(b, None);
    rig
}

/// A bill on a wall with a name on it, and how fast the song goes when that was heard.
fn bill(b: &mut Builder, at: Vec3, w: f32, h: f32, names: &[String], line: Option<&str>, k: usize) {
    let kit = *b.kit;
    let t = b.tones;
    let tilt = rz(((k * 7 % 5) as f32 - 2.0) * 1.3);
    let (paper, ink) = [(t.pop, [0.012; 3]), ([0.62, 0.6, 0.55], [0.015; 3]), ([0.02; 3], t.pop2)][k / 2 % 3];
    let paper = mul(paper, 0.5);
    let sheet = b.solid(kit.sheets[k % 2], How::SET, at, tilt, Vec3::new(w, h, 1.0), paper, paper, Stuff::Paper, 0.0);
    sheet.fx[3] = k as f32 * 3.1;
    let face = b.film.typo.big;
    let on = |y: f32| Mat4::from_rotation_translation(tilt, at + tilt * Vec3::new(0.0, y, 0.004));
    let words: Vec<&str> = names[k / 2 % names.len()].split_whitespace().take(3).collect();
    let row = (h * 0.62 / words.len().max(1) as f32).min(h * 0.34);
    for (i, word) in words.iter().enumerate() {
        lettering(b, word, face, on(h * 0.36 - (i as f32 + 0.4) * row), w * 0.84, row * 0.8, ink);
    }
    if let Some(line) = line {
        lettering(b, line, face, on(-h * 0.36), w * 0.7, h * 0.09, ink);
    }
}

/// Flats like a paper theatre's: photographs in two inks, sleeves, stripes and torn sheets,
/// standing about the lines and turned to whoever looks.
pub(super) fn cutouts(b: &mut Builder, colours: &[[f32; 3]]) {
    let kit = *b.kit;
    let t = b.tones;
    let (lo, hi) = b.extent();
    let eyes: Vec<(Vec3, Vec3)> = b.stations.iter().map(|s| (s.base, s.pose(lerp(s.start, s.end, 0.5), b.aspect).camera().eye)).collect();
    let (photos, sleeves) = (b.film.photos(), b.film.sleeves());
    let bone = [0.8, 0.77, 0.7];
    let night = luma(t.ground) < 0.12;
    let dark = if night { mix(mul(t.ground, 0.4), [0.01; 3], 0.5) } else { mul(t.ground, 0.16) };
    let mut made = 0;
    for _ in 0..500 {
        if made >= 22 {
            break;
        }
        let foot = Vec3::new(b.rng.range(lo.x - 14.0, hi.x + 14.0), 0.0, b.rng.range(lo.z - 17.0, hi.z + 2.0));
        let Some((_, eye)) = eyes.iter().min_by(|a, c| a.0.distance(foot).total_cmp(&c.0.distance(foot))) else { return };
        // The farther off the larger, so that each is as good as a wall.
        let r = (eye.distance(foot) * b.rng.range(0.15, 0.25)).clamp(1.6, 6.0);
        let at = foot + Vec3::Y * r;
        let yaw = (eye.x - at.x).atan2(eye.z - at.z).to_degrees() + b.rng.range(-22.0, 22.0);
        let lean = b.rng.range(-5.0, 5.0);
        let turn = ry(yaw) * rz(lean);
        // Pictures are busy: they keep from behind the words more than plain colour does.
        if !b.free(at, r * 1.05) || b.crossed(at, turn * Vec3::X * r * 0.6, r * 0.6) > 0.45 {
            continue;
        }
        let kind = made % 6;
        made += 1;
        let c = colours[b.rng.below(colours.len())];
        let (w, h) = if kind == 1 { (r * 1.6, r * 1.6) } else { (r * 1.44, r * 1.86) };
        let at = foot + Vec3::Y * h * 0.52;
        let back = at - turn * Vec3::Z * 0.09;
        match kind {
            0 | 2 | 4 if photos + sleeves.len() > 0 => {
                let n = photos + sleeves.len();
                let layer = if photos > 0 && kind != 4 { 1 + b.rng.below(photos) } else { 1 + b.rng.below(n) };
                // Light paper, dark ink.
                let paper = if luma(c) > 0.2 { c } else { bone };
                let ink = [mul(t.deco, 0.2), mul(t.pop, 0.16), dark][b.rng.below(3)];
                let edge = colours[b.rng.below(colours.len())];
                b.solid(kit.cube, How::SOLID, back, turn, Vec3::new(w + 0.3, h + 0.3, 0.14), edge, mul(edge, 0.7), Stuff::Matte, 0.0);
                let shown = b.shown(layer, w / h);
                let body = b.put(kit.quad, How::SET, at, turn, Vec3::new(w, h, 1.0));
                body.color = four(paper, 0.0);
                body.side = four(ink, 0.0);
                body.mat = [Stuff::Dots as u32 as f32, 0.0, 0.85, 0.0];
                body.fx = [0.0, 34.0, layer as f32, made as f32];
                body.act = shown;
            }
            1 => {
                let layer = if sleeves.is_empty() { 0 } else { sleeves.start + b.rng.below(sleeves.len()) };
                let shown = b.shown(layer, 1.0);
                b.solid(kit.cube, How::SOLID, back, turn, Vec3::new(w + 0.12, h + 0.12, 0.14), dark, dark, Stuff::Matte, 0.0);
                let body = b.put(kit.quad, How::SET, at, turn, Vec3::new(w, h, 1.0));
                body.color = [1.0, 1.0, 1.0, 0.0];
                body.side = four(dark, 0.0);
                body.mat = [Stuff::Print as u32 as f32, 0.1, 0.85, 0.0];
                body.fx[2] = layer as f32;
                body.act = shown;
            }
            3 => {
                let other = colours.iter().copied().find(|o| !near(*o, c)).unwrap_or(bone);
                let stuff = if b.rng.chance(0.5) { Stuff::Stripes } else { Stuff::Checks };
                let body = b.solid(kit.cube, How::SOLID, at, turn, Vec3::new(w * 0.8, h * 1.1, 0.16), c, other, stuff, 0.1);
                body.fx[2] = if stuff == Stuff::Stripes { 7.0 } else { 6.0 };
                body.act = [Moves::Swing as u32 as f32, made as f32, 0.03, 0.8];
            }
            5 => {
                // A disc on a stand.
                let body = b.solid(kit.drum, How::SOLID, foot + Vec3::Y * r, turn * rx(90.0), Vec3::new(r * 1.7, 0.2, r * 1.7), c, mul(c, 0.7), Stuff::Gloss, 0.3);
                body.act = [Moves::Swell as u32 as f32, 0.0, 0.05, 0.0];
            }
            _ => {
                let body = b.solid(kit.sheets[made % 4], How::SOLID, at, turn, Vec3::new(w, h, 1.0), c, mul(c, 0.7), Stuff::Paper, 0.0);
                body.fx[3] = made as f32 * 1.7;
            }
        }
    }
}

/// The room of somebody who lives for records, at night: painted walls, sleeves on them, a
/// lamp, a string of lights, a rug.
pub fn den(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let mut rig = Rig::new();
    let (lo, hi) = b.extent();
    let pad = 2.4;
    let a = Vec3::new(lo.x - pad, 0.0, lo.z - pad);
    let c = Vec3::new(hi.x + pad, (hi.y + 2.2).max(7.5), hi.z + pad);
    let mid = (a + c) * 0.5;
    let size = c - a;
    let bleak = b.film.mood == Mood::Bleak;
    // Two of the song's colours on the walls, dark enough to read on: the ones that hold best.
    let depth = if bleak { 0.035 } else { 0.06 };
    let mut paints = [t.pop, t.pop2, t.deco, t.air];
    paints.sort_by(|a, b| holds(*b).total_cmp(&holds(*a)));
    let upper = mix(toned(paints[0], depth), [depth; 3], 0.08);
    let other = paints.into_iter().find(|c| !near(*c, paints[0]) && holds(*c) > 0.3);
    let lower = other.map_or_else(|| mul(upper, 0.45), |c| mix(toned(c, depth * 0.5), [depth * 0.5; 3], 0.1));
    let warm = mix([1.0, 0.62, 0.3], t.pop, 0.2);
    let lamp = mul(warm, 1.0 / warm[0].max(warm[1]).max(warm[2]));
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.5, 0.75, 0.55).normalize().to_array(), 0.85);
        g.key = [lamp[0] * 1.9, lamp[1] * 1.9, lamp[2] * 1.9, 0.006];
        g.high = four(mix([0.3, 0.27, 0.24], mul(t.pop2, 0.5), 0.4), 0.0);
        g.low = four(mix([0.2, 0.15, 0.11], mul(lamp, 0.25), 0.5), 0.0);
        g.rim = four(mix(t.pop2, [1.0; 3], 0.35), 0.45);
        g.sky_high = four(mul(upper, 0.5), 0.0);
        g.sky_low = four(mul(upper, 0.5), 2.0);
        g.fog = [0.004, 10.0, 0.3, 0.0];
        g.ground = if b.rng.chance(0.4) { [0.0, 0.2, 2.0, 1.5] } else { [0.0, 0.16, 7.0, 0.62] };
        let floor = if g.ground[2] < 3.0 { toned(t.pop2, 0.05) } else { [0.13, 0.066, 0.034] };
        g.ground_a = four(floor, 0.0);
        g.ground_b = four(mix([0.36, 0.33, 0.28], t.ink, 0.3).map(|v| v * 0.5), 0.0);
        // The street through the blinds.
        g.gobo = [1.0, 0.9, 0.55, 0.0];
        g.dust = [1.0, 0.016, 0.5, 8.0];
        g.dust_col = four(lamp, 0.35);
        rig.dust = 130;
    }
    rig.post.bloom = [0.95, 0.62, 0.45, 0.0];
    rig.post.grade = [1.12, 1.08, 1.08, 0.6];
    // Walls in two bands with a rail between; the upper one papered on two sides.
    let band = 2.3f32.min(size.y * 0.34);
    let rail = mix([0.34, 0.3, 0.25], t.ink, 0.25).map(|v| v * 0.55);
    let paper = b.rng.below(3);
    for (k, (at, turn, wide)) in [
        (Vec3::new(mid.x, 0.0, a.z), 0.0, size.x),
        (Vec3::new(a.x, 0.0, mid.z), 90.0, size.z),
        (Vec3::new(c.x, 0.0, mid.z), -90.0, size.z),
        (Vec3::new(mid.x, 0.0, c.z), 180.0, size.x),
    ]
    .into_iter()
    .enumerate()
    {
        let turn = ry(turn);
        let on = |y: f32, z: f32| at + Vec3::Y * y + turn * Vec3::Z * z;
        b.solid(kit.cube, How::SET, on(band * 0.5, -0.1), turn, Vec3::new(wide, band, 0.2), lower, lower, Stuff::Matte, 0.0);
        let high = size.y - band;
        let body = b.solid(kit.cube, How::SET, on(band + high * 0.5, -0.12), turn, Vec3::new(wide, high, 0.2), upper, mix(upper, mul(t.ink, 0.12), 0.35), Stuff::Matte, 0.0);
        if k < 3 && paper > 0 {
            body.mat[0] = if paper == 1 { Stuff::Stripes } else { Stuff::Checks } as u32 as f32;
            body.fx[2] = (wide * if paper == 1 { 0.7 } else { 0.8 }).round();
        }
        b.solid(kit.cube, How::SET, on(band, 0.03), turn, Vec3::new(wide, 0.14, 0.1), rail, rail, Stuff::Gloss, 0.2);
        b.solid(kit.cube, How::SET, on(0.12, 0.03), turn, Vec3::new(wide, 0.24, 0.1), mul(rail, 0.7), mul(rail, 0.7), Stuff::Gloss, 0.2);
        // Lights on a wire under the ceiling, some of them following the song.
        let n = (wide / 0.85) as i32;
        let hung = size.y - 0.5;
        for i in 0..n {
            let x = (i as f32 + 0.5 - n as f32 * 0.5) * 0.85;
            let sag = 0.42 * (std::f32::consts::PI * ((i as f32 + 0.5) / 7.0).fract()).sin();
            let col = [t.pop, lamp, t.pop2, lamp][i as usize % 4];
            let p = on(hung - sag, 0.16) + turn * Vec3::X * x;
            b.lamp(kit.ball, p, Quat::IDENTITY, Vec3::splat(0.15), col, 2.6, if i % 3 == 0 { 0.9 } else { 0.1 });
        }
    }
    b.solid(kit.cube, How::SET, Vec3::new(mid.x, size.y + 0.1, mid.z), Quat::IDENTITY, Vec3::new(size.x, 0.2, size.z), mul(upper, 0.6), mul(upper, 0.6), Stuff::Matte, 0.0);
    // A rug of rings under the middle of it all.
    let r = (size.x.min(size.z) * 0.36).clamp(2.5, 6.5);
    for (k, col) in [t.pop, mul(t.ink, 0.8), t.pop2, mul(t.pop, 0.4), mul(t.ink, 0.8)].into_iter().enumerate() {
        let w = r * 2.0 * (1.0 - 0.19 * k as f32);
        b.solid(kit.drum, How::SET, Vec3::new(mid.x, 0.012 + 0.012 * k as f32, mid.z), Quat::IDENTITY, Vec3::new(w, 0.02, w), mul(col, 0.3), mul(col, 0.3), Stuff::Matte, 0.0);
    }
    // Sleeves and bills on the walls, wherever nothing is sung in front of them.
    let title = b.title();
    let artist = b.film.player().to_string();
    let big = b.film.typo.big;
    let pictures = b.pictures();
    let sleeves: Vec<usize> = std::iter::once(0).chain(b.film.sleeves()).collect();
    let names = names(b.film);
    let bone = [0.6, 0.57, 0.5];
    let mut shown = 0;
    for (at, turn, wide) in [
        (Vec3::new(mid.x, 0.0, a.z), 0.0, size.x),
        (Vec3::new(a.x, 0.0, mid.z), 90.0, size.z),
        (Vec3::new(c.x, 0.0, mid.z), -90.0, size.z),
    ] {
        let turn = ry(turn);
        let mut x = -wide * 0.5 + 1.2;
        while x < wide * 0.5 - 1.2 {
            let on = |dx: f32, y: f32, z: f32| at + turn * Vec3::new(x + dx, y, z);
            if b.rng.chance(0.45) {
                // Six sleeves in two rows.
                let s = 1.12;
                let y0 = band + 0.95;
                for i in 0..6 {
                    let p = on((i % 3) as f32 * (s + 0.12), y0 + (i / 3) as f32 * (s + 0.12), 0.05);
                    if p.y + s * 0.5 > size.y - 0.8 || x + (i % 3) as f32 * (s + 0.12) > wide * 0.5 - 0.6 || b.crossed(p, turn * Vec3::X * s * 0.4, s * 0.4) > 0.4 {
                        continue;
                    }
                    let layer = sleeves[(shown + i) % sleeves.len()];
                    let lean = rz((b.rng.f() - 0.5) * 3.0);
                    sleeve(b, layer, p, turn * lean, s);
                }
                shown += 1;
                x += 4.3;
            } else {
                let (w, h) = (1.9 * b.rng.range(0.85, 1.2), 2.6 * b.rng.range(0.9, 1.1));
                let p = on(0.4, band + 0.5 + h * 0.5, 0.05);
                if b.crossed(p, turn * Vec3::X * w * 0.4, h * 0.4) <= 0.4 {
                    let (paper, ink) = [(mul(t.pop, 0.5), [0.02; 3]), (bone, mul(t.pop2, 0.18)), (mul(t.pop2, 0.45), bone), (bone, [0.03; 3])][shown % 4];
                    let kind = [0, 2, 3, 6, 5, 4][b.rng.below(6)];
                    let words = if b.rng.chance(0.5) { names[b.rng.below(names.len())].clone() } else { title.clone() };
                    let lean = rz((b.rng.f() - 0.5) * 5.0);
                    poster(b, p, turn * lean, w, h, paper, ink, kind, &words, &artist, big, pictures);
                }
                shown += 1;
                x += 2.9;
            }
        }
    }
    // Shelves of records along the back wall, a lamp and a player on them.
    let z = a.z + 0.75;
    let mut x = a.x + 1.4;
    let mut k = 0;
    while x + 2.4 < c.x {
        let at = Vec3::new(x + 1.2, 0.65, z);
        if b.free(at, 1.1) {
            let wood = [0.1, 0.055, 0.03];
            b.solid(kit.cube, How::SOLID, at + Vec3::Y * 0.62, Quat::IDENTITY, Vec3::new(2.5, 0.09, 1.2), wood, wood, Stuff::Gloss, 0.2);
            b.solid(kit.cube, How::SOLID, at - Vec3::Y * 0.58, Quat::IDENTITY, Vec3::new(2.5, 0.09, 1.2), wood, wood, Stuff::Gloss, 0.2);
            for s in [-1.0, 0.0, 1.0] {
                b.solid(kit.cube, How::SOLID, at + Vec3::X * s * 1.2, Quat::IDENTITY, Vec3::new(0.09, 1.3, 1.2), wood, wood, Stuff::Gloss, 0.2);
            }
            // Their spines.
            for s in [-1.0, 1.0] {
                let mut u = -0.5f32;
                while u < 0.5 {
                    let w = b.rng.range(0.03, 0.075);
                    let col = [t.pop, t.pop2, t.ink, bone, [0.05; 3], t.deco][b.rng.below(6)];
                    let high = b.rng.range(0.98, 1.06);
                    b.solid(kit.cube, How::SET, at + Vec3::new(s * 0.6 + u * 1.06, -0.03 - (1.06 - high) * 0.5, 0.02), Quat::IDENTITY, Vec3::new(w, high, 1.0), mul(col, 0.4), mul(col, 0.4), Stuff::Gloss, 0.2);
                    u += w + 0.006;
                }
            }
            if k % 3 == 1 {
                // A lamp with a paper shade.
                let foot = at + Vec3::Y * 0.67;
                b.solid(kit.drum, How::SOLID, foot + Vec3::Y * 0.3, Quat::IDENTITY, Vec3::new(0.16, 0.6, 0.16), rail, rail, Stuff::Gloss, 0.6);
                b.lamp(kit.cone, foot + Vec3::Y * 0.95, Quat::IDENTITY, Vec3::new(1.0, 0.8, 1.0), lamp, 1.5, 0.12);
                b.air(Air::Glow, kit.quad, How::LIGHT, foot + Vec3::new(0.0, 0.9, 0.3), Quat::IDENTITY, Vec3::splat(6.5), lamp, 0.55, 1.0);
            }
            k += 1;
        }
        x += 2.9;
    }
    rig
}

/// A record's sleeve hung on a wall.
fn sleeve(b: &mut Builder, layer: usize, at: Vec3, turn: Quat, s: f32) {
    let kit = *b.kit;
    let shown = b.shown(layer, 1.0);
    let body = b.put(kit.cube, How::SET, at, turn, Vec3::new(s, s, 0.05));
    body.color = [1.0, 1.0, 1.0, 0.0];
    body.side = [0.3, 0.28, 0.25, 0.0];
    body.mat = [Stuff::Print as u32 as f32, 0.25, 0.35, 0.0];
    body.fx[2] = layer as f32;
    body.act = shown;
}

/// An open road running to a low sun: a grid of light and palms where the night is electric,
/// else hills, poles and hoardings, all in the page's plain colours.
pub fn road(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let night = luma(t.ground) < 0.1;
    let things = b.film.genre.map_or(&[][..], |g| g.things());
    let electric = b.film.genre == Some(crate::kinetic::genre::Genre::Synthwave) || (night && things.contains(&Thing::Arcade));
    let palms = things.contains(&Thing::Palm);
    let mut rig = Rig::flat(t.ground, if night { 0.35 } else { 0.5 });
    let second = if near(t.pop, t.pop2) || near(t.pop2, t.ground) { t.deco } else { t.pop2 };
    // What the words stand before may lean to the sun only as far as they still read.
    let ink = luma(t.ink);
    let lean = |k: f32| {
        let c = mix(t.ground, second, k);
        let l = luma(c);
        let gap = (l.max(ink) + 0.05) / (l.min(ink) + 0.05);
        (gap >= 4.0).then_some(c)
    };
    let low = [0.55, 0.42, 0.3, 0.2, 0.1].into_iter().find_map(lean).unwrap_or(t.ground);
    let land = if night { mix(mul(t.ground, 0.5), mul(t.air, 0.03), 0.5) } else { mix(t.ground, mul(mix(t.deco, t.pop2, 0.3), 0.75), 0.42) };
    let far = lerp(0.35, 0.6, b.rng.f());
    {
        let g = &mut rig.globals;
        g.sky_high = four(if night { mul(t.ground, 0.8) } else { t.ground }, if electric { 5.0 } else { 6.0 });
        g.sky_low = four(low, if night { 5.0 } else { 3.2 });
        // Never the colour of a word that comes to stand before it, nor as light as the others.
        let own = [t.pop2, t.deco, t.air].into_iter().find(|c| !near(*c, low) && !near(*c, t.pop) && !near(*c, t.ink) && holds(*c) > 0.25);
        let sun = own.unwrap_or_else(|| mix(t.pop, low, 0.5));
        let sun = if night { mul(sun, (0.3 / luma(sun).max(0.02)).min(1.0)) } else { mix(sun, [1.0; 3], (0.42 - luma(sun)).clamp(0.0, 0.42)) };
        g.sun = four(Vec3::new(lerp(-0.1, 0.1, b.rng.f()), if electric { 0.16 } else { 0.13 }, -1.0).normalize().to_array(), if electric { 0.2 } else { 0.13 + 0.05 * far });
        g.sun_col = four(if night { mul(sun, 1.05) } else { sun }, 14.0);
        g.fog = [0.012, 30.0, 0.85, 0.0];
        // How wide the road is, and the lines on it; past them the land, or a grid of light.
        g.ground = [0.0, if night { 0.3 } else { 0.0 }, 8.0, 4.6];
        g.ground_a = four(land, 0.0);
        g.ground_b = if electric { four(second, 1.0) } else { four(if night { mul(t.ink, 0.7) } else { t.ink }, 0.0) };
        g.rim = four(sun, if night { 0.9 } else { 0.25 });
        if night {
            g.dust = [1.0, 0.03, 0.8, 12.0];
            g.dust_col = four(second, 0.4);
            rig.dust = 120;
        }
    }
    rig.post.bloom = if night { [0.9, 0.7, 0.3, 0.0] } else { [1.02, 0.25, 0.2, 0.0] };
    rig.post.grade = [1.0, 1.04, 1.05, 0.4];
    let (lo, hi) = b.extent();
    let (from, to) = (hi.z + 16.0, lo.z - 95.0);
    let mid = 0.0;
    let dark = if night { mix(mul(t.ground, 0.25), [0.006; 3], 0.5) } else { mix(mul(land, 0.4), [0.02; 3], 0.25) };
    // Hills along the horizon, one row behind another.
    for (row, (z, tone)) in [(to - 30.0, 0.55), (to - 6.0, 0.25)].into_iter().enumerate() {
        let c = mix(mix(land, dark, 0.45), low, tone);
        for k in 0..11 {
            let x = (k as f32 - 5.0) * 26.0 + b.rng.range(-8.0, 8.0);
            // The road runs through between them.
            if x.abs() < 15.0 + 8.0 * row as f32 {
                continue;
            }
            let (w, h) = (b.rng.range(34.0, 60.0), b.rng.range(8.0, 20.0) * (1.0 - 0.25 * row as f32));
            let mesh = if electric { kit.cone } else { kit.ball };
            let (y, h) = if electric { (h * 0.5 - 0.5, h) } else { (0.0, h * 1.5) };
            let turn = ry(b.rng.range(0.0, 90.0));
            b.solid(mesh, FAR, Vec3::new(x, y, z), turn, Vec3::new(w, h, w * 0.6), c, c, Stuff::Matte, 0.0);
        }
    }
    let coat = |b: &mut Builder, rng: &mut Rng| {
        let mut c = Coat::pick(World::Road, b, rng, &[]);
        c.dark = dark;
        c
    };
    let mut rng = Rng::new(b.rng.below(1 << 20) as u64);
    let half = 4.6;
    let names = names(b.film);
    if palms || electric {
        // Palms along both sides.
        let mut z = from - 6.0;
        let mut k = 0;
        while z > to {
            for s in [-1.0f32, 1.0] {
                let foot = Vec3::new(mid + s * (half + 3.4 + rng.range(-0.6, 1.2)), 0.0, z + rng.range(-1.5, 1.5));
                let r = rng.range(3.6, 4.6);
                if b.free(foot + Vec3::Y * 3.6, 2.6) {
                    let mut c = coat(b, &mut rng);
                    if night {
                        c.shell = mix(dark, mul(second, 0.05), 0.5);
                    } else {
                        c.shell = mix(mul(t.pop2, 0.55), dark, 0.35);
                    }
                    gear::stand(b, Thing::Palm, foot, rng.range(-0.6, 0.6), r, c);
                }
            }
            z -= 13.0;
            k += 1;
            if k > 9 {
                break;
            }
        }
    } else {
        // Poles down one side, their wires between them.
        let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
        let x = mid + side * (half + 2.6);
        let mut z = from;
        let gap = 15.0;
        while z > to + 10.0 {
            let foot = Vec3::new(x, 0.0, z);
            if b.free(foot + Vec3::Y * 3.0, 1.0) {
                let mut c = coat(b, &mut rng);
                c.trim = mix(dark, t.ink, 0.3);
                gear::stand(b, Thing::Pole, foot, 0.0, 3.6, c);
            }
            for dx in [-1.45, -0.6, 0.6, 1.45] {
                // Each in two halves, hanging a little.
                for (z0, y0, y1) in [(z, 6.55, 6.05), (z - gap * 0.5, 6.05, 6.55)] {
                    let (p, q) = (Vec3::new(x + dx, y0, z0), Vec3::new(x + dx, y1, z0 - gap * 0.5));
                    let turn = Quat::from_rotation_arc(Vec3::Z, (p - q).normalize());
                    b.solid(kit.cube, FAR, (p + q) * 0.5, turn, Vec3::new(0.025, 0.025, p.distance(q)), dark, dark, Stuff::Matte, 0.0);
                }
            }
            z -= gap;
        }
    }
    // Hoardings and road signs: a photograph, a sleeve, the song's name, a place they come from.
    let mut z = from - 16.0;
    let mut k = rng.below(2);
    let photos = b.film.photos();
    let releases = b.film.pictures.iter().filter(|p| p.kind == PictureKind::Release).count();
    while z > to + 24.0 {
        let s = if k.is_multiple_of(2) { 1.0f32 } else { -1.0 };
        let (w, h) = (7.4, 4.2);
        let at = Vec3::new(mid + s * (half + 6.6), 4.6, z);
        let turn = ry(-s * 24.0);
        if b.free(at, 4.0) {
            for dx in [-2.6, 2.6] {
                let p = at + turn * Vec3::new(dx, -3.4, -0.3);
                b.solid(kit.cube, How::SOLID, p, turn, Vec3::new(0.26, 4.0, 0.26), dark, dark, Stuff::Matte, 0.0);
            }
            b.solid(kit.cube, How::SOLID, at - turn * Vec3::Z * 0.2, turn, Vec3::new(w + 0.4, h + 0.4, 0.24), dark, dark, Stuff::Matte, 0.0);
            let m = Mat4::from_rotation_translation(turn, at);
            if k % 3 == 1 || photos + releases == 0 {
                let paint = [t.pop, t.pop2, t.deco].into_iter().find(|c| !near(*c, t.ground)).unwrap_or(t.ink);
                let ink = contrast_on(paint, &t);
                b.solid(kit.quad, How::SET, at, turn, Vec3::new(w, h, 1.0), paint, paint, Stuff::Paper, 0.0);
                let name = &names[(k / 2 + 1) % names.len()].clone();
                let words: Vec<&str> = name.split_whitespace().take(3).collect();
                let row = (h * 0.84 / words.len().max(1) as f32).min(h * 0.62);
                for (i, word) in words.iter().enumerate() {
                    let y = (words.len() as f32 * 0.5 - i as f32 - 0.5) * row;
                    lettering(b, word, b.film.typo.big, m * Mat4::from_translation(Vec3::new(0.0, y, 0.01)), w * 0.88, row * 0.78, ink);
                }
            } else {
                let layer = 1 + k % (photos + releases);
                let shown = b.shown(layer, w / h);
                let (paper, ink) = if luma(t.ink) > luma(t.ground) { (t.ink, dark) } else { (mix(t.ground, [0.9; 3], 0.5), dark) };
                let body = b.put(kit.quad, How::SET, at, turn, Vec3::new(w, h, 1.0));
                body.color = four(paper, 0.0);
                body.side = four(ink, 0.0);
                body.mat = [Stuff::Dots as u32 as f32, 0.0, 0.7, 0.0];
                body.fx = [0.0, 40.0, layer as f32, k as f32];
                body.act = shown;
            }
            if night {
                b.air(Air::Glow, kit.quad, How::LIGHT, at + turn * Vec3::Z * 0.4, turn, Vec3::new(w * 1.7, h * 2.0, 1.0), second, 0.16, 1.0);
            }
        }
        z -= 27.0;
        k += 1;
    }
    rig
}

/// Too far off, or too thin, to be worth a shadow or a place in the mirror.
const FAR: How = How { clear: false, casts: false, mirrored: false };

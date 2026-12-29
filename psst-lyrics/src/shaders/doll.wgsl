// Figures that bend: models that somebody made, painted by them and lit here the way a cartoon
// is, with a hard edge between light and shade, light on their edge and a line round them.
// This goes after space.wgsl and uses what is said there.

struct Doll {
    bones: array<vec4<f32>, 672>, // three rows a bone
    // Which shapes the face takes and how much of each, two a row.
    shapes: array<vec4<f32>, 4>,
    look: vec4<f32>,  // how far gone, how much of the light's colour it takes, its edge, its line
    aura: vec4<f32>,  // the colour it comes and goes in, and how much it glows with the beat
    paint: vec4<f32>, // how dark its shade is, how much its hair shines, rows a shape has, how much is light
};

@group(3) @binding(0) var<uniform> doll: Doll;
@group(3) @binding(1) var picture: texture_2d<f32>;
@group(3) @binding(2) var moves: texture_2d<f32>;

// What a corner is of, as `make.py` numbers it. What is drawn has eyes, brows and the like: no
// light falls on it. A shell is cloth that is dark when one sees into it, and what is inside is
// in the dark always.
const CLOTH: u32 = 0u;
const SKIN: u32 = 1u;
const HAIR: u32 = 2u;
const FACE: u32 = 3u;
const DRAWN: u32 = 4u;
const SHINY: u32 = 5u;
const SHELL: u32 = 6u;
const INSIDE: u32 = 7u;

const SKULL: u32 = 4u;

struct DIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec4<f32>,   // and what it is of
    @location(2) look: vec2<f32>,
    @location(3) bones: vec4<u32>,
    @location(4) much: vec4<f32>,
    @location(5) out: vec4<f32>,   // where its line grows to, and how wide that is
    @location(6) mover: vec2<u32>,
};

struct DOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) look: vec2<f32>,
    @location(3) high: f32,
    @location(4) @interpolate(flat) kind: u32,
    @location(5) comb: vec4<f32>, // which way its hair falls, and which strand it is
};

struct Bent {
    world: vec3<f32>,
    normal: vec3<f32>,
    fall: vec3<f32>, // what was straight down as it was made
};

// How far the face's shapes take one of its corners.
fn moved(id: u32) -> vec3<f32> {
    var off = vec3<f32>(0.0);
    if (id > 0u) {
        let rows = u32(doll.paint.z);
        let x = i32(id & 1023u);
        let y = id >> 10u;
        for (var i = 0; i < 4; i = i + 1) {
            let two = doll.shapes[i];
            off = off + textureLoad(moves, vec2<i32>(x, i32(u32(two.x) * rows + y)), 0).xyz * two.y;
            off = off + textureLoad(moves, vec2<i32>(x, i32(u32(two.z) * rows + y)), 0).xyz * two.w;
        }
    }
    return off;
}

fn bent(in: DIn, way: vec3<f32>) -> Bent {
    let b = in.bones * 3u;
    let r0 = doll.bones[b.x] * in.much.x + doll.bones[b.y] * in.much.y + doll.bones[b.z] * in.much.z + doll.bones[b.w] * in.much.w;
    let r1 = doll.bones[b.x + 1u] * in.much.x + doll.bones[b.y + 1u] * in.much.y + doll.bones[b.z + 1u] * in.much.z + doll.bones[b.w + 1u] * in.much.w;
    let r2 = doll.bones[b.x + 2u] * in.much.x + doll.bones[b.y + 2u] * in.much.y + doll.bones[b.z + 2u] * in.much.z + doll.bones[b.w + 2u] * in.much.w;
    let p = vec4<f32>(in.pos + moved(in.mover.x), 1.0);
    var out: Bent;
    out.world = vec3<f32>(dot(r0, p), dot(r1, p), dot(r2, p));
    out.normal = normalize(vec3<f32>(dot(r0.xyz, way), dot(r1.xyz, way), dot(r2.xyz, way)) + vec3<f32>(0.0, 0.0, 1e-6));
    out.fall = -vec3<f32>(r0.y, r1.y, r2.y);
    return out;
}

@vertex
fn vs_doll(in: DIn) -> DOut {
    let at = bent(in, in.nrm.xyz);
    var out: DOut;
    out.clip = g.vp * vec4<f32>(at.world, 1.0);
    out.world = at.world;
    out.normal = at.normal;
    out.look = in.look;
    out.high = in.pos.y;
    out.kind = u32(in.nrm.w * 127.0 + 0.5);
    out.comb = vec4<f32>(at.fall, in.pos.x + in.pos.z * 0.7);
    return out;
}

@vertex
fn vs_doll_dark(in: DIn) -> @builtin(position) vec4<f32> {
    return g.light_vp * vec4<f32>(bent(in, in.nrm.xyz).world, 1.0);
}

// The same a little larger and inside out: what shows of it is a line round the figure.
@vertex
fn vs_line(in: DIn) -> DOut {
    let at = bent(in, in.out.xyz);
    var out: DOut;
    var clip = g.vp * vec4<f32>(at.world, 1.0);
    // Pixels to a metre there: a line is as wide as a pen makes it on a figure that size.
    let fine = g.screen.y * 0.5 / (length(g.up.xyz) * max(clip.w, 0.01));
    let wide = clamp(fine * 0.0024 * doll.look.w, 0.55, 2.2 * g.screen.y / 1080.0) * in.out.w;
    let way = (g.vp * vec4<f32>(at.normal, 0.0)).xy * g.screen.xy;
    let off = way / max(length(way), 1e-4) * wide * 2.0 * g.screen.zw;
    clip = vec4<f32>(clip.xy + off * clip.w, clip.z * 0.9992, clip.w);
    out.clip = clip;
    out.world = at.world;
    out.normal = at.normal;
    out.look = in.look;
    out.high = in.pos.y;
    out.kind = u32(in.nrm.w * 127.0 + 0.5);
    out.comb = vec4<f32>(at.fall, in.pos.x + in.pos.z * 0.7);
    return out;
}

// It is made of light: it comes and goes in lines, from its feet up. Below 0 where nothing is;
// above, how near the edge of what is.
fn there(in: DOut) -> f32 {
    let gone = doll.look.x;
    if (gone <= 0.0) { return 1.0; }
    let row = floor(in.high * 90.0);
    let up = in.high / 1.62 + (hash1(row) - 0.5) * 0.3 + (grainy(in.clip.xy) - 0.5) * 0.08;
    return (1.0 - gone) * 1.5 - 0.22 - up;
}

@fragment
fn fs_line(in: DOut) -> @location(0) vec4<f32> {
    let paint = textureSampleLevel(picture, smp, in.look, 1.0).rgb;
    let far = length(g.eye.xyz - in.world);
    if (far < min(g.eye.w, 0.3) * (0.55 + 0.9 * grainy(in.clip.xy))) { discard; }
    if (there(in) < 0.0) { discard; }
    // A darker shade of what it goes round.
    var c = paint * vec3<f32>(0.13, 0.11, 0.15);
    if (in.kind == SKIN || in.kind == FACE) { c = paint * vec3<f32>(0.36, 0.13, 0.12); }
    if (in.kind == HAIR) { c = paint * vec3<f32>(0.2, 0.18, 0.24); }
    c = mix(c, doll.aura.rgb * 0.7, doll.paint.w);
    return vec4<f32>(fogged(c, in.world), depth_of(in.world));
}

@fragment
fn fs_doll(in: DOut) -> @location(0) vec4<f32> {
    let pix = in.clip.xy;
    let paint = textureSample(picture, smp, in.look).rgb;
    let to_eye = g.eye.xyz - in.world;
    let far = length(to_eye);
    let v = to_eye / max(far, 1e-4);
    if (far < min(g.eye.w, 0.3) * (0.55 + 0.9 * grainy(pix))) { discard; }
    let at = there(in);
    if (at < 0.0) { discard; }
    var n = normalize(in.normal);
    // Seen from its back, and whether that is the inside of a sleeve or a skirt.
    let turned = dot(n, v) < 0.0;
    if (turned) { n = -n; }
    let inside = in.kind == INSIDE || (turned && in.kind == SHELL);

    // Seen as the stage lights it, but never from behind the one who is looked at.
    let l = normalize(g.light.xyz + v * 0.6 + vec3<f32>(0.0, 0.3, 0.0));
    var m = n;
    var edge_ = 0.1;
    // What its paint turns to in the shade.
    var dark = vec3<f32>(0.42, 0.4, 0.56);
    if (in.kind == FACE) {
        // A face is lit as a whole, or its every hollow would show.
        let ahead = vec3<f32>(doll.bones[SKULL * 3u].z, doll.bones[SKULL * 3u + 1u].z, doll.bones[SKULL * 3u + 2u].z);
        m = normalize(n * 0.4 + normalize(ahead) * 0.6);
        edge_ = 0.0;
        dark = vec3<f32>(0.84, 0.56, 0.56);
    }
    if (in.kind == SKIN) { dark = vec3<f32>(0.8, 0.5, 0.5); }
    var soft = 0.05;
    if (in.kind == HAIR) {
        // Light goes over into shade softly on it, and further down it keeps more of its colour.
        dark = mix(vec3<f32>(0.6, 0.6, 0.76), vec3<f32>(0.5, 0.45, 0.64), smoothstep(0.7, 1.4, in.high));
        edge_ = 0.04;
        soft = 0.32;
    }
    var lit = smoothstep(edge_ - soft, edge_ + soft, dot(m, l));
    if (in.kind == DRAWN) { lit = 1.0; }
    if (inside) {
        lit = 0.0;
        dark = dark * 0.8;
    }
    var c = paint * mix(mix(vec3<f32>(1.0), dark, doll.paint.x), vec3<f32>(1.0), lit);

    // The stage's colours in it: the key light's where it is lit, the room's where it is not.
    let key = g.key.rgb / max(dot(g.key.rgb, vec3<f32>(0.3, 0.5, 0.2)), 0.02);
    let room_ = g.high.rgb + g.low.rgb + g.rim.rgb * 0.3;
    let air = room_ / max(dot(room_, vec3<f32>(0.3, 0.5, 0.2)), 0.02);
    c = c * mix(vec3<f32>(1.0), mix(min(air, vec3<f32>(2.0)), min(key, vec3<f32>(1.6)), lit), doll.look.y * mix(0.75, 0.4, lit));

    let nv = sat(dot(n, v));
    if (in.kind == HAIR) {
        // Light lies across the hair where it bends away from the eye: a ring round the crown and
        // a band on each curve of a tail, a little higher on one strand than on the next.
        let t = normalize(in.comb.xyz - n * dot(in.comb.xyz, n) + vec3<f32>(0.0, -1e-4, 0.0));
        let h = normalize(v + vec3<f32>(0.0, 0.75, 0.0) + l * 0.35);
        let s = in.comb.w;
        let strand = 0.6 * sin(s * 310.0) + 0.4 * sin(s * 137.0 + 1.7);
        let off = dot(t, h) + 0.02 + 0.055 * strand;
        let wide = 0.8 + 0.2 * strand;
        let band = exp(-off * off * 70.0 / wide) * smoothstep(0.15, 0.6, dot(n, h));
        let down = smoothstep(0.35, 1.25, in.high);
        c = c * mix(vec3<f32>(0.74, 0.82, 0.94), vec3<f32>(1.0), down);
        c = c + (paint * 0.9 + 0.13) * band * doll.paint.y * (0.25 + 0.75 * down) * (0.35 + 0.65 * lit) * select(1.0, 0.3, turned);
    }
    if (in.kind == SHINY) {
        let shine = smoothstep(0.93, 0.98, dot(n, normalize(l + v)));
        c = c + vec3<f32>(0.3) * shine;
    }
    if (in.kind != DRAWN && !inside && !(turned && in.kind == HAIR)) {
        // The light behind it catches its edge on one side. From far above all of a face is an
        // edge, and would be nothing but light.
        let back = normalize(vec3<f32>(-l.x, 0.28, -l.z));
        let much = select(1.0, 0.8 - 0.45 * smoothstep(0.3, 0.65, v.y), in.kind == FACE);
        let rim = (1.0 - nv) * (0.6 + 0.55 * dot(n, back)) * much;
        let edge = select(smoothstep(0.5, 0.64, rim), 0.85 * smoothstep(0.4, 0.8, rim), in.kind == HAIR);
        c = c + g.rim.rgb / max(max(g.rim.r, max(g.rim.g, g.rim.b)), 0.05) * edge * doll.look.z * (0.3 + 0.7 * paint);
    }
    c = c + paint * doll.aura.w * (0.4 + 0.6 * g.beat.z * g.song.z);
    // Under way to somewhere else all of it is light, most at its edges, in lines across.
    let lines = 0.82 + 0.18 * sin(pix.y * min(1620.0 * g.screen.w, 1.6));
    let tone = sat(dot(c, vec3<f32>(0.3, 0.5, 0.2)));
    let shown = 0.04 + 1.35 * tone * sqrt(tone) + 1.1 * (1.0 - nv) * (1.0 - nv);
    c = mix(c, (doll.aura.rgb * 1.3 + 0.12) * shown * lines, doll.paint.w * 0.8);
    // What is just coming to be is still all light.
    c = mix(c, doll.aura.rgb * 3.2, (1.0 - smoothstep(0.0, 0.09, at)) * step(0.0001, doll.look.x));
    return vec4<f32>(fogged(c, in.world), depth_of(in.world));
}

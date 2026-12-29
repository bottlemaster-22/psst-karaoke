// The 3D stage of Dynamic Lyrics: solid letters and sets under one key light, a floor that
// can mirror them, light and dust in the air. Colour is linear and may go past 1, which the
// post pass turns into glow; the alpha of the picture holds how far away each pixel is.

struct Globals {
    vp: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    // The camera. `eye.w`: what comes closer than this melts away. `right` and `up` reach
    // from the middle of the picture to its edges at distance 1.
    eye: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    fwd: vec4<f32>,       // `w` is 1 for what the floor sees
    // Toward the key light, and how dark its shadows are; its colour, and how soft they are.
    light: vec4<f32>,
    key: vec4<f32>,
    high: vec4<f32>,      // light from above
    low: vec4<f32>,       // light from below
    rim: vec4<f32>,       // light from behind, and its strength
    sky_high: vec4<f32>,  // the colour overhead, and what kind of sky it is
    sky_low: vec4<f32>,   // the colour at the horizon, and how fast one turns into the other
    sun: vec4<f32>,       // toward the disc, and its size
    sun_col: vec4<f32>,   // its colour, and how wide it glows
    fog: vec4<f32>,       // how thick, where it starts, how much it can hide, the lens' reach
    ground: vec4<f32>,    // height, how much it mirrors, pattern, the pattern's scale
    ground_a: vec4<f32>,  // colour, and how much it ripples
    ground_b: vec4<f32>,  // the pattern's colour, and how much that glows
    pool: vec4<f32>,      // where on the floor the light falls, its reach, its strength
    gobo: vec4<f32>,      // what the key light shines through: kind, scale, strength, slant
    gobo_x: vec4<f32>,    // which way its picture runs through the world, across and up
    gobo_y: vec4<f32>,
    beat: vec4<f32>,      // the time, beats counted, the beat's pulse, the bar's pulse
    song: vec4<f32>,      // loudness, a hit, how much may move, a number of the scene's own
    screen: vec4<f32>,    // the picture's size and its inverse
    dust: vec4<f32>,      // what is in the air: kind, size, speed, reach
    dust_col: vec4<f32>,
    waves: array<vec4<f32>, 4>, // where something hit the floor (x, z), when, and how hard
    cues: array<vec4<f32>, 3>,  // how far up each group of lights is
    hung: vec4<f32>,            // how far down what hangs over the stage is
};

@group(0) @binding(0) var<uniform> g: Globals;

@group(1) @binding(0) var shadow_map: texture_depth_2d;
@group(1) @binding(1) var shadow_smp: sampler_comparison;
@group(1) @binding(2) var pictures: texture_2d_array<f32>;
@group(1) @binding(3) var smp: sampler;
@group(1) @binding(4) var random: texture_2d<f32>;
@group(1) @binding(5) var random_smp: sampler;

@group(2) @binding(0) var mirror_sharp: texture_2d<f32>;
@group(2) @binding(1) var mirror_soft: texture_2d<f32>;

const TAU: f32 = 6.2831853;

fn sat(x: f32) -> f32 { return clamp(x, 0.0, 1.0); }

fn hash1(p: f32) -> f32 { return fract(sin(p * 127.1 + 3.7) * 43758.5453); }
fn hash2(p: vec2<f32>) -> f32 { return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453); }
fn hash3(p: vec3<f32>) -> f32 { return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453); }

// Smooth noise, read from a picture of random numbers: the sampler blends the corners of a
// cell. Its second channel is the first shifted, which makes it the next layer in space.
fn noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    return textureSampleLevel(random, random_smp, (i + u + 0.5) / 256.0, 0.0).x;
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let at = i.xy + i.z * vec2<f32>(37.0, 17.0) + u.xy + 0.5;
    let two = textureSampleLevel(random, random_smp, at / 256.0, 0.0);
    return mix(two.x, two.y, u.z);
}

// The same along a line, for where no picture can be read.
fn noise1(p: f32) -> f32 {
    let f = fract(p);
    return mix(hash1(floor(p)), hash1(floor(p) + 1.0), f * f * (3.0 - 2.0 * f));
}

// The golden angle: a direction turned by it again and again never comes back.
const GOLDEN: vec2<f32> = vec2<f32>(-0.7373688, 0.6754903);
fn onward(d: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(d.x * GOLDEN.x - d.y * GOLDEN.y, d.x * GOLDEN.y + d.y * GOLDEN.x);
}

// Interleaved gradient noise: a dither that leaves no pattern the eye finds.
fn grainy(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(p), vec2<f32>(0.06711056, 0.00583715))));
}

// A line of width `w` about 0, as sharp as the picture allows.
fn line(d: f32, w: f32, px: f32) -> f32 {
    return 1.0 - smoothstep(w - px, w + px, abs(d));
}

// How high a bar of the spectrum stands: a new height each beat, falling away until the next.
fn level(id: f32) -> f32 {
    let b = floor(g.beat.y);
    let f = fract(g.beat.y);
    let a = hash2(vec2<f32>(id, b));
    let c = hash2(vec2<f32>(id, b + 1.0));
    let rest = mix(a, c, smoothstep(0.0, 1.0, f));
    let kick = a * exp(-f * 4.0);
    return (0.25 + 0.75 * g.song.x) * (0.45 * rest + 0.55 * kick);
}

// ---------------------------------------------------------------------------------- bodies

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec4<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) color: vec4<f32>,
    @location(7) side: vec4<f32>,
    // What it is made of: material, gloss, how much its face keeps its own colour, glow.
    @location(8) mat: vec4<f32>,
    // How far gone it is, how much its glow follows the beat, a picture or pattern, a seed.
    @location(9) fx: vec4<f32>,
    // How it moves with the song by itself: kind, phase, amount, speed.
    @location(10) act: vec4<f32>,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec3<f32>,   // z: the part of the body
    // The same all over a body, and exactly so: seeds are hashed from them.
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) side: vec4<f32>,
    @location(5) @interpolate(flat) mat: vec4<f32>,
    @location(6) @interpolate(flat) fx: vec4<f32>,
    @location(7) local: vec3<f32>,
};

struct Placed {
    world: vec3<f32>,
    normal: vec3<f32>,
};

fn about_x(v: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3<f32>(v.x, v.y * c - v.z * s, v.y * s + v.z * c);
}

fn about_y(v: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3<f32>(v.x * c + v.z * s, v.y, v.z * c - v.x * s);
}

fn about_z(v: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3<f32>(v.x * c - v.y * s, v.x * s + v.y * c, v.z);
}

// The robots' bones, and where they turn: the left shoulder (across, up), and the eyes (up,
// forward). The neck and the jaw hang on the middle line.
const LEFT: f32 = 1.0;
const RIGHT: f32 = 2.0;
const HEAD: f32 = 3.0;
const JAW: f32 = 4.0;
const LIDS: f32 = 5.0;
const SHOULDER: vec2<f32> = vec2<f32>(0.58, 1.74);
const EYES: vec2<f32> = vec2<f32>(2.6, 0.36);
const NECK: f32 = 2.06;
const HINGE: vec2<f32> = vec2<f32>(2.26, 0.05);

// A joint on its way from where the last beat left it to where this one wants it, `f` of a beat
// in: there at once, past it, and back.
fn servo(n: f32, f: f32, seed: f32) -> f32 {
    let from_ = hash1(n - 1.0 + seed) * 2.0 - 1.0;
    let to = hash1(n + seed) * 2.0 - 1.0;
    return mix(from_, to, 1.0 - exp(-f * 8.0) * cos(f * 17.0));
}

struct Posed {
    p: vec3<f32>,
    n: vec3<f32>,
};

// One of the robots that stand about the house. `uv.x` is the bone a corner hangs on; `act` its
// own number, how much it moves, and how much longer its neck is. Its head is always on the eye.
fn crew(in: VIn) -> Posed {
    let bone = in.uv.x;
    let seed = in.act.y * 61.0;
    let much = min(in.act.z, 1.0) * g.song.z;
    // It has gone for whoever watches: jaw down, arms out.
    let wild = step(1.5, in.act.z);
    let up = in.act.w;
    let n = floor(g.beat.y);
    let f = fract(g.beat.y);
    let loud = 0.35 + 0.65 * g.song.x;
    var p = in.pos;
    var q = in.nrm.xyz;
    // Where the eye is as the body sees it. What looks up from under the floor for the floor's
    // picture is not who they look at.
    let eye = vec3<f32>(g.eye.x, abs(g.eye.y - g.ground.x) + g.ground.x, g.eye.z);
    let neck = vec3<f32>(0.0, NECK + up, 0.0);
    let from_ = eye - vec3<f32>(dot(in.m0.xyz, neck) + in.m0.w, dot(in.m1.xyz, neck) + in.m1.w, dot(in.m2.xyz, neck) + in.m2.w);
    let e = in.m0.xyz * from_.x + in.m1.xyz * from_.y + in.m2.xyz * from_.z;
    let gaze = clamp(atan2(e.x, e.z), -1.2, 1.2);
    if (bone > 2.5) {
        if (bone > 4.5) {
            // A blink now and then: down and up again.
            let b = fract(g.beat.x * 0.21 + seed);
            let shut = smoothstep(0.94, 0.955, b) * (1.0 - smoothstep(0.97, 0.99, b)) * g.song.z;
            let hinge = vec3<f32>(0.0, EYES.x + up, EYES.y);
            p = about_x(p - hinge, shut * 1.35) + hinge;
            q = about_x(q, shut * 1.35);
        } else if (bone > 3.5) {
            // The jaw drops on some beats and falls shut again.
            let says = step(0.4, hash1(n * 1.7 + seed));
            let open = much * (0.03 + 0.34 * loud * says * exp(-f * 4.2) * smoothstep(0.0, 0.06, f)) + wild * (0.6 + 0.12 * sin(g.beat.x * 63.0));
            let hinge = vec3<f32>(0.0, HINGE.x + up, HINGE.y);
            p = about_x(p - hinge, open) + hinge;
            q = about_x(q, open);
        }
        // Once in a long while something in the neck jumps.
        let tick = floor(g.beat.x * 7.0);
        let jerk = step(0.985, hash1(tick * 0.37 + seed)) * (hash1(tick + seed) - 0.5) * 0.5 * much;
        let tilt = much * 0.15 * servo(n, f, seed) + jerk;
        let nod = much * 0.07 * loud * g.beat.z - clamp(atan2(e.y, max(length(e.xz), 0.01)), -0.55, 0.42);
        let side = gaze + much * 0.07 * servo(n, f, seed + 5.0) + jerk * 0.7;
        p = about_y(about_x(about_z(p - neck, tilt), nod), side * 0.78) + neck;
        q = about_y(about_x(about_z(q, tilt), nod), side * 0.78);
    } else if (bone > 0.5) {
        // The arms swing a little, one forward as the other goes back.
        let s = select(-1.0, 1.0, bone < 1.5);
        let joint = vec3<f32>(SHOULDER.x * s, SHOULDER.y, 0.0);
        let swing = -much * s * 0.13 * servo(n, f, seed + 11.0) - much * 0.05 * g.beat.z * loud - wild * (1.9 + 0.1 * sin(g.beat.x * 47.0 + s));
        let lift = much * s * 0.045 * g.beat.z * loud + wild * s * 0.35;
        p = about_z(about_x(p - joint, swing), lift) + joint;
        q = about_z(about_x(q, swing), lift);
    }
    // What is above the waist turns some of the way with the head; the knees give on the beat,
    // and all of it rocks from foot to foot.
    let turn = smoothstep(0.95, 1.95, p.y) * (gaze * 0.22 + much * 0.05 * servo(n, f, seed + 23.0));
    p = about_y(p, turn);
    q = about_y(q, turn);
    p.y = p.y - much * 0.045 * loud * exp(-f * 6.0) * smoothstep(0.0, 0.05, f) * smoothstep(0.2, 0.95, p.y);
    let rock = much * 0.022 * sin(3.14159 * g.beat.y + seed);
    return Posed(about_z(p, rock), about_z(q, rock));
}

// How much of a note is left: the beat runs past it, and is back after so many beats.
fn played(at: f32, round: f32) -> f32 {
    return exp(-fract((g.beat.y + at) / round) * round * 1.1);
}

fn place(in: VIn) -> Placed {
    var p = in.pos;
    var n = in.nrm.xyz;
    let kind = in.act.x;
    let t = g.beat.x;
    let much = in.act.z * g.song.z;
    var shift = vec3<f32>(0.0);
    if (kind > 0.5) {
        if (kind > 19.5) {
            // Goes by along its own x, from one end of its way to the other in so many beats.
            let k = select(0.5, fract((g.beat.y + in.act.y) / in.act.w), g.song.z > 0.0);
            shift = normalize(vec3<f32>(in.m0.x, in.m1.x, in.m2.x)) * in.act.z * (k - 0.5);
        } else if (kind < 1.5) {
            // Hops, landing on the beat.
            let f = fract(g.beat.y + in.act.y);
            shift.y = much * 4.0 * f * (1.0 - f) * (0.4 + 0.6 * g.song.x);
        } else if (kind < 2.5) {
            // Swells on the beat.
            p = p * (1.0 + much * g.beat.z);
        } else if (kind < 3.5) {
            // A bar of the spectrum, standing on its foot.
            p.y = (p.y + 0.5) * (1.0 - in.act.z + in.act.z * 2.0 * level(in.act.y)) - 0.5;
        } else if (kind < 4.5) {
            // Turns about its own y.
            let a = in.act.y + t * in.act.w * g.song.z;
            let c = cos(a);
            let s = sin(a);
            p = vec3<f32>(p.x * c + p.z * s, p.y, p.z * c - p.x * s);
            n = vec3<f32>(n.x * c + n.z * s, n.y, n.z * c - n.x * s);
        } else if (kind < 5.5) {
            // Swings about its own z, as if hung from its top.
            let a = sin(t * in.act.w + in.act.y) * much;
            let c = cos(a);
            let s = sin(a);
            p = vec3<f32>(p.x * c - p.y * s, p.x * s + p.y * c, p.z);
            n = vec3<f32>(n.x * c - n.y * s, n.x * s + n.y * c, n.z);
        } else if (kind < 6.5) {
            // Floats.
            shift.y = sin(t * in.act.w + in.act.y) * much;
        } else if (kind < 7.5) {
            // Pumps toward its face with the beat.
            p.z = p.z + much * g.beat.z;
        } else if (kind < 8.5) {
            // Turns about its own z.
            let a = in.act.y + t * in.act.w * g.song.z + much * g.beat.w;
            let c = cos(a);
            let s = sin(a);
            p = vec3<f32>(p.x * c - p.y * s, p.x * s + p.y * c, p.z);
            n = vec3<f32>(n.x * c - n.y * s, n.x * s + n.y * c, n.z);
        } else if (kind > 14.5) {
            // Drawn up out of the way until its part of the song.
            shift.y = in.act.z * (1.0 - g.hung[i32(in.act.y + 0.5)]);
        } else if (kind > 13.5) {
            // Held at its foot and leaned from side to side in time.
            let a = sin(3.14159 * (g.beat.y * in.act.w + in.act.y)) * much;
            p = about_z(p + vec3<f32>(0.0, 0.5, 0.0), a) - vec3<f32>(0.0, 0.5, 0.0);
            n = about_z(n, a);
        } else if (kind > 12.5) {
            // A note: up a little as it is played.
            shift.y = 0.05 * much * played(in.act.y, in.act.w);
        } else if (kind > 11.5) {
            // The hand of a clock, as far round as the song says.
            let a = -(in.act.y + g.beat.x * in.act.w);
            p = about_z(p, a);
            n = about_z(n, a);
        } else if (kind > 10.5) {
            let posed = crew(in);
            p = posed.p;
            n = posed.n;
        } else if (kind > 9.5) {
            // The beat runs through a row of them.
            p.z = p.z + much * exp(-fract(g.beat.y - in.act.y) * 3.2) * (0.5 + 0.5 * g.song.x);
        } else {
            // Sweeps about its own x and z, as a lamp does.
            let a = sin(t * in.act.w + in.act.y) * much;
            let b = cos(t * in.act.w * 0.73 + in.act.y * 1.7) * much * 0.6;
            let c = cos(a);
            let s = sin(a);
            p = vec3<f32>(p.x * c - p.y * s, p.x * s + p.y * c, p.z);
            let d = cos(b);
            let e = sin(b);
            p = vec3<f32>(p.x, p.y * d - p.z * e, p.y * e + p.z * d);
        }
    }
    // Something that sinks or tears as it goes: `fx.x` past 1 is how far it has melted.
    if (in.fx.x > 1.0) {
        let m = in.fx.x - 1.0;
        // The whole of it sags; what is low runs down in a few long drops. What is above another
        // point stays above it, so nothing folds over.
        let drip = noise1(p.x * 6.5 + in.fx.w * 131.0);
        let run = smoothstep(0.42, 0.95, drip);
        let low = max(1.0 - p.y / 0.72, 0.0);
        p.y = p.y * (1.0 - m * 0.2 * (0.4 + drip)) - m * (0.03 + 0.42 * run) * low * sqrt(low);
    }
    let r0 = in.m0.xyz;
    let r1 = in.m1.xyz;
    let r2 = in.m2.xyz;
    var out: Placed;
    out.world = vec3<f32>(dot(r0, p) + in.m0.w, dot(r1, p) + in.m1.w, dot(r2, p) + in.m2.w) + shift;
    // The rows of the inverse transpose, up to a scale: right for squashed and deepened bodies.
    let c0 = cross(r1, r2);
    let c1 = cross(r2, r0);
    let c2 = cross(r0, r1);
    let flip = select(-1.0, 1.0, dot(r0, c0) >= 0.0);
    out.normal = normalize(vec3<f32>(dot(c0, n), dot(c1, n), dot(c2, n)) * flip + vec3<f32>(0.0, 0.0, 1e-6));
    return out;
}

@vertex
fn vs_body(in: VIn) -> VOut {
    let at = place(in);
    var out: VOut;
    out.clip = g.vp * vec4<f32>(at.world, 1.0);
    out.world = at.world;
    out.normal = at.normal;
    out.uv = vec3<f32>(in.uv, in.nrm.w);
    if (in.act.x < 0.0) {
        // A picture shown in part: `act` is how wide, the middle, and how high.
        out.uv = vec3<f32>(in.act.yz + (in.uv - 0.5) * vec2<f32>(-in.act.x, in.act.w), in.nrm.w);
    }
    out.color = in.color;
    out.side = in.side;
    if (in.act.x > 10.5 && in.act.x < 11.5) {
        // Painted in two colours and what lies between, and darker in its folds all over.
        out.color = vec4<f32>(mix(in.color.rgb, in.side.rgb, in.nrm.w), in.color.a);
        out.side = vec4<f32>(out.color.rgb, 0.0);
        out.uv = vec3<f32>(0.0, in.uv.y, 1.0);
    }
    out.mat = in.mat;
    out.fx = in.fx;
    // Below zero it is one of a group of lights, and follows the beat besides.
    if (in.fx.y < 0.0) {
        let k = i32(-in.fx.y) - 1;
        let up = g.cues[k / 4][k % 4];
        out.fx.y = fract(-in.fx.y) / 0.99;
        out.mat.w = in.mat.w * up;
        // What isn't lit is dark glass.
        out.color = vec4<f32>(out.color.rgb * mix(0.2, 1.0, sat(up)), out.color.a * up);
    }
    out.mat.w = out.mat.w * (1.0 + out.fx.y * (g.beat.z - 0.35) * step(out.fx.y, 1.0));
    if (in.act.x > 12.5 && in.act.x < 13.5) {
        out.mat.w = out.mat.w * (1.0 + in.act.z * g.song.z * played(in.act.y, in.act.w));
    }
    out.local = in.pos;
    if (in.mat.x > 21.5 && in.mat.x < 23.5) {
        // These are drawn to measure: where on it a point is in metres, and half of how large it
        // is. A drum has all its corners at the same distance from its middle.
        let size = vec3<f32>(length(vec3<f32>(in.m0.x, in.m1.x, in.m2.x)), length(vec3<f32>(in.m0.y, in.m1.y, in.m2.y)), length(vec3<f32>(in.m0.z, in.m1.z, in.m2.z)));
        out.local = in.pos * size;
        out.fx = vec4<f32>(out.fx.xy, size.xy * 0.5);
        out.uv = vec3<f32>(size.z * 0.5, length(in.pos.xz), in.nrm.w);
    }
    return out;
}

@vertex
fn vs_shadow(in: VIn) -> @builtin(position) vec4<f32> {
    return g.light_vp * vec4<f32>(place(in).world, 1.0);
}

// ----------------------------------------------------------------------------------- light

fn shadow(world: vec3<f32>, normal: vec3<f32>, pix: vec2<f32>) -> f32 {
    if (g.light.w <= 0.001) { return 1.0; }
    let p = g.light_vp * vec4<f32>(world + normal * 0.04, 1.0);
    let uv = p.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let out = max(abs(uv.x - 0.5), abs(uv.y - 0.5)) * 2.0;
    if (out >= 1.0 || p.z >= 1.0) { return 1.0; }
    let turn = grainy(pix) * TAU;
    var d = vec2<f32>(cos(turn), sin(turn)) * g.key.w;
    var lit = 0.0;
    // Four round the outside tell whether an edge is near. Most of a picture is not.
    for (var i = 0; i < 4; i = i + 1) {
        lit = lit + textureSampleCompareLevel(shadow_map, shadow_smp, uv + d * sqrt((6.5 - f32(i)) / 7.0), p.z);
        d = onward(d);
    }
    if (lit > 0.01 && lit < 3.99) {
        for (var i = 4; i < 7; i = i + 1) {
            lit = lit + textureSampleCompareLevel(shadow_map, shadow_smp, uv + d * sqrt((6.5 - f32(i)) / 7.0), p.z);
            d = onward(d);
        }
        lit = lit / 7.0;
    } else {
        lit = lit / 4.0;
    }
    return mix(1.0, mix(lit, 1.0, smoothstep(0.82, 1.0, out)), g.light.w);
}

// What the key light shines through: a blind's slats, a window's panes, leaves.
fn gobo(world: vec3<f32>) -> f32 {
    let kind = g.gobo.x;
    if (kind < 0.5) { return 1.0; }
    let q = vec2<f32>(dot(world, g.gobo_x.xyz), dot(world, g.gobo_y.xyz));
    var lit = 1.0;
    if (kind < 1.5) {
        // Tall windows with a lot of wall between, a blind in each.
        let id = floor(q * vec2<f32>(0.115, 0.1));
        let at = fract(q * vec2<f32>(0.115, 0.1));
        let w = vec2<f32>(0.24 + 0.05 * hash1(id.x + 3.0), 0.29);
        let e = abs(at - vec2<f32>(0.5, 0.46 + 0.05 * hash1(id.x)));
        let frame = smoothstep(w.x, w.x - 0.012, e.x) * smoothstep(w.y, w.y - 0.012, e.y);
        let y = q.y * 1.2 + (at.x - 0.5) * 0.35 * (hash1(id.x + 9.0) - 0.5);
        lit = frame * smoothstep(0.13, 0.22, abs(fract(y) - 0.5)) * smoothstep(0.006, 0.016, e.x);
    } else if (kind < 2.5) {
        // Panes of a tall window, one after another.
        let cell = vec2<f32>(fract(q.x * 0.5), fract(q.y * 0.34));
        let a = smoothstep(0.08, 0.13, cell.x) * (1.0 - smoothstep(0.87, 0.92, cell.x));
        let b = smoothstep(0.05, 0.09, cell.y) * (1.0 - smoothstep(0.91, 0.95, cell.y));
        let bar = smoothstep(0.015, 0.05, abs(cell.x - 0.5)) * smoothstep(0.012, 0.035, abs(cell.y - 0.5));
        lit = a * b * bar * step(0.35, hash1(floor(q.x * 0.5) + g.song.w));
    } else {
        // Leaves moving in a slow wind.
        let w = g.beat.x * 0.13;
        let n = noise2(q * 1.4 + vec2<f32>(w, w * 0.6)) * 0.65 + noise2(q * 3.1 - vec2<f32>(w * 1.7, 0.0)) * 0.35;
        lit = smoothstep(0.38, 0.62, n);
    }
    return mix(1.0, lit, g.gobo.z);
}

// The room as a shiny body sees it: light above, dark at the horizon, two bright windows.
fn room(d: vec3<f32>) -> vec3<f32> {
    var c = mix(g.low.rgb, g.high.rgb, smoothstep(-0.35, 0.65, d.y)) * 0.75;
    c = c * mix(0.25, 1.0, smoothstep(0.0, 0.22, abs(d.y + 0.05)));
    c = c + g.key.rgb * smoothstep(0.78, 0.9, dot(d, g.light.xyz)) * 1.5;
    let across = normalize(vec3<f32>(-g.light.z, 0.25, g.light.x));
    c = c + g.rim.rgb * smoothstep(0.84, 0.92, dot(d, across)) * 1.1;
    return c;
}

// What polished letters have in them, `s` above or below the horizon: a sky brightest where it
// meets the land, the dark line of that, and what the ground throws back.
fn polish(s: f32) -> vec3<f32> {
    let high = g.high.rgb / max(max(g.high.r, g.high.g), max(g.high.b, 1e-3));
    let back = g.rim.rgb / max(max(g.rim.r, g.rim.g), max(g.rim.b, 1e-3));
    let above = mix(vec3<f32>(1.12), mix(vec3<f32>(0.5), high * 0.6, 0.55), smoothstep(0.02, 0.62, s));
    let below = mix(vec3<f32>(0.035), mix(vec3<f32>(0.8), back, 0.35), smoothstep(0.03, 0.5, -s));
    return mix(below, above, smoothstep(-0.012, 0.012, s));
}

fn sky(d: vec3<f32>) -> vec3<f32> {
    let k = 1.0 - exp(-max(d.y, 0.0) * g.sky_low.w);
    return mix(g.sky_low.rgb, g.sky_high.rgb, k);
}

fn fogged(color: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let to = world - g.eye.xyz;
    let far = length(to);
    let f = (1.0 - exp(-max(far - g.fog.y, 0.0) * g.fog.x)) * g.fog.z;
    return mix(color, sky(vec3<f32>(0.0, max(to.y / max(far, 0.01), 0.0) * 0.5, -1.0)), f);
}

// What a solid leaves in alpha: how far off it is, or, in the floor's picture, that it is there.
fn depth_of(world: vec3<f32>) -> f32 {
    return mix(dot(world - g.eye.xyz, g.fwd.xyz), 1.0, g.fwd.w);
}

// ----------------------------------------------------------------------------------- solids

@fragment
fn fs_solid(in: VOut) -> @location(0) vec4<f32> {
    let pix = in.clip.xy;
    let kind = i32(in.mat.x + 0.5);
    let part = in.uv.z;
    let to_eye = g.eye.xyz - in.world;
    let far = length(to_eye);
    let v = to_eye / max(far, 1e-4);
    // How everything runs on from this pixel to the next, across and down. It is taken here
    // for all of them: a gradient inside a branch makes some compilers work out that whole
    // branch for every pixel.
    let world_x = dpdx(in.world);
    let world_y = dpdy(in.world);
    let local_x = dpdx(in.local);
    let local_y = dpdy(in.local);
    let uv_x = dpdx(in.uv.xy);
    let uv_y = dpdy(in.uv.xy);
    let wide = abs(world_x) + abs(world_y);

    // Print on the picture, marked as such by a distance nothing has.
    if (kind == 15) { return vec4<f32>(in.color.rgb, 2000.0); }
    // Too close to the lens, or on its way out: it comes apart grain by grain.
    let speck = grainy(pix);
    if (far < g.eye.w * (0.55 + 0.9 * speck)) { discard; }
    var edge = 0.0;
    if (in.fx.x > 0.0 && in.fx.x <= 1.0) {
        let n = noise3(in.world * 2.6 + in.fx.w * 17.0) * 0.72 + noise3(in.world * 8.0) * 0.28;
        let gone = in.fx.x * 1.12 - 0.06;
        if (n < gone) { discard; }
        edge = 1.0 - smoothstep(gone, gone + 0.07, n);
    }

    var n = normalize(in.normal);
    if (dot(n, v) < 0.0) { n = -n; }
    if (kind > 20) {
        // What stands in a street at night.
        var lit = vec3<f32>(0.0);
        if (kind == 21) {
            lit = lamps(in, vec2<f32>(max(abs(local_x.x), abs(local_y.x)), max(abs(local_x.y), abs(local_y.y))));
        } else if (kind == 22) {
            lit = panel(in, n, v, pix, max(length(local_x), length(local_y)));
        } else {
            lit = front(in, n, v, pix, world_x, world_y);
        }
        return vec4<f32>(fogged(lit + in.color.rgb * edge * 2.5, in.world), depth_of(in.world));
    }
    var base = mix(in.color.rgb, in.side.rgb, sat(part));
    var gloss = in.mat.y;
    // Above 1 it holds all round, not only on the face.
    var keep = select(in.mat.z * (1.0 - sat(part * 1.5)), in.mat.z - 1.0, in.mat.z > 1.0);
    var glow = in.mat.w;
    // The sides fall into their own shade toward the back.
    let deep = in.uv.y * step(0.25, part);

    var art = vec3<f32>(0.0);
    if (kind == 4 || kind == 7 || kind == 11) {
        var at = in.uv.xy;
        if (kind == 7) {
            // A screen's picture tears sideways now and then, and its lines wobble.
            let row = floor(in.local.y * 24.0);
            let tick = floor(g.beat.x * 9.0);
            let tear = step(0.93, hash2(vec2<f32>(row, tick + in.fx.w)));
            at.x = at.x + tear * (hash2(vec2<f32>(tick, row)) - 0.5) * 0.12;
        }
        art = textureSampleGrad(pictures, smp, at, i32(max(in.fx.z, 0.0) + 0.5), uv_x, uv_y).rgb;
    }
    if (kind == 4 || kind == 7) {
        // A print, in its own colours or pulled into two tones; or a lit screen.
        let l = sqrt(dot(art, vec3<f32>(0.3, 0.59, 0.11)));
        let duo = mix(in.side.rgb, in.color.rgb, smoothstep(0.1, 0.92, l));
        var shown = mix(art, duo, in.color.a);
        // Darker toward its foot, where words stand in front of it.
        shown = shown * (1.0 - max(-in.side.a, 0.0) * smoothstep(0.24, -0.2, in.local.y));
        let on = 1.0 - sat(part * 2.0);
        base = mix(in.side.rgb, shown, on);
        if (kind == 7) {
            // Its lines fade out where they are too fine to draw.
            let fine = (abs(local_x.y) + abs(local_y.y)) * 260.0;
            let lines = 1.0 - 0.28 * (0.5 - 0.5 * sin(in.local.y * 260.0)) * (1.0 - smoothstep(0.8, 2.2, fine));
            let roll = 0.92 + 0.08 * sin(in.local.y * 9.0 + g.beat.x * 5.0);
            let snow = hash2(floor(in.local.xy * vec2<f32>(120.0, 90.0)) + floor(g.beat.x * 24.0));
            let c = in.local.xy;
            let round = 1.0 - smoothstep(0.16, 0.5, dot(c, c) * 1.5);
            base = mix(base, vec3<f32>(snow) * 0.8, sat(in.side.a) * on);
            // One behind words is turned down by its gloss, below 0.
            base = base * lines * roll * (0.35 + 0.65 * round) * (1.0 + min(in.mat.y, 0.0));
        }
        keep = max(keep, on * 0.6);
    } else if (kind == 5) {
        // Stone or concrete: pitted, stained, a little rough to the light.
        let q = in.world * 0.9 + in.fx.w * 9.0;
        let rough = noise3(q) * 0.5 + noise3(q * 3.7) * 0.3 + noise3(q * 13.0) * 0.2;
        base = base * (0.62 + 0.62 * rough);
        let pit = smoothstep(0.66, 0.9, noise3(q * 7.0));
        base = base * (1.0 - 0.3 * pit);
        n = normalize(n + (vec3<f32>(noise3(q * 9.0), noise3(q * 9.0 + 5.0), noise3(q * 9.0 + 11.0)) - 0.5) * 0.22);
    } else if (kind == 14) {
        // Felt and paint that have seen better days: stained, rubbed dull, a nap that takes the
        // light where it turns away. It keeps to the body's own corners, for that moves.
        // Each layer lies turned against the last, or the cells of the noise would show.
        let q = in.local + in.fx.w * 9.0;
        let q2 = vec3<f32>(q.x * 0.8 + q.y * 0.6, q.y * 0.8 - q.x * 0.6, q.z);
        let q3 = vec3<f32>(q2.x, q2.y * 0.6 - q2.z * 0.8, q2.z * 0.6 + q2.y * 0.8);
        let stain = noise3(q2 * 2.3) * 0.5 + noise3(q3 * 5.3) * 0.32 + noise3(q3.zxy * 11.9) * 0.18;
        base = base * mix(0.5, 1.12, smoothstep(0.34, 0.6, stain));
        let fine = 1.0 - smoothstep(0.002, 0.007, length(local_x) + length(local_y));
        if (fine > 0.0) {
            let nap = vec3<f32>(noise3(q2 * 118.0), noise3(q3 * 131.0), noise3(q2.yzx * 124.0)) - 0.5;
            base = base * (1.0 + 0.55 * nap.x * fine);
            n = normalize(n + nap * 0.45 * fine);
        }
        base = base * (1.0 + 1.4 * pow(1.0 - sat(dot(n, v)), 2.5));
    } else if (kind == 6) {
        // A building: floors and piers, rows of windows, some of them lit and some of those
        // blinking with the song.
        let up = in.world.y;
        let along = select(in.world.x, in.world.z, abs(n.x) > 0.5);
        let cell = vec2<f32>(along * in.fx.z, up * in.fx.z * 0.72);
        let id = floor(cell);
        let f = fract(cell);
        let px = vec2<f32>(select(wide.x, wide.z, abs(n.x) > 0.5), wide.y * 0.72) * abs(in.fx.z) + 1e-4;
        let front = step(abs(n.y), 0.5) * step(3.3, up);
        let near = 1.0 - smoothstep(0.3, 0.85, max(px.x, px.y));
        let own = fract(in.fx.w * 3.7);
        let r = hash3(vec3<f32>(id, floor(in.fx.w * 8.0)));
        // Narrow windows or wide ones, a bar or two across them.
        let m = mix(0.12, 0.27, own);
        let q = vec2<f32>((f.x - m) / (1.0 - 2.0 * m), (f.y - 0.2) / 0.6);
        let qx = px / vec2<f32>(1.0 - 2.0 * m, 0.6);
        let pane = smoothstep(-qx.x, qx.x, min(q.x, 1.0 - q.x)) * smoothstep(-qx.y, qx.y, min(q.y, 1.0 - q.y));
        let bars = (1.0 - 0.8 * line(q.x - 0.5, 0.018, qx.x)) * (1.0 - 0.8 * line(q.y - 0.68, 0.02, qx.y) * step(0.4, own));
        let on = step(1.0 - in.color.a, r);
        // Inside: a lamp under the ceiling, a curtain here and there, somebody's shadow.
        let e = fract(r * 17.0);
        let drape = mix(1.0, 0.3, step(0.62, e) * step(q.x, 0.25 + 0.5 * fract(r * 29.0)));
        let who = 1.0 - 0.85 * step(0.93, e) * smoothstep(0.15, 0.1, length((q - vec2<f32>(0.6, 0.3)) * vec2<f32>(1.0, 0.6)));
        let inside = mix(0.3, 1.25, smoothstep(0.0, 1.0, q.y)) * drape * who * bars;
        let pulse = 0.6 + 0.4 * step(0.8, fract(r * 7.3)) * g.beat.z * 2.5;
        let tone = mix(in.color.rgb, vec3<f32>(dot(in.color.rgb, vec3<f32>(0.33))), 0.5 * step(0.7, fract(r * 11.0)));
        let lamp = tone * (0.35 + 0.85 * fract(r * 3.1)) * pulse;
        // The wall between: a ledge under every window with its shadow, piers, stains.
        let ledge = line(f.y - 0.155, 0.03, px.y);
        let under = smoothstep(0.125, 0.1, f.y) * smoothstep(0.0, 0.1, f.y);
        let recess = smoothstep(0.0, 0.12, q.y) * (1.0 - 0.6 * smoothstep(0.86, 1.0, q.y));
        base = in.side.rgb * (0.75 + 0.4 * noise2(cell * vec2<f32>(0.4, 0.13) + in.fx.w));
        base = base * (1.0 + near * (0.9 * ledge - 0.45 * under));
        var c = shade(base, n, v, in.world, pix, 0.0, 0.0, 0.0);
        // The street lights it from below, in the colour of a sign or of its own windows, and
        // its top is lost in the dark.
        let upright = step(abs(n.y), 0.5);
        let sign = max(mix(vec3<f32>(dot(g.rim.rgb, vec3<f32>(0.3333))), g.rim.rgb, 2.2), vec3<f32>(0.0));
        let wash = mix(sign, in.color.rgb, step(0.6, own));
        c = c * mix(1.0, mix(0.8, 0.3, smoothstep(4.0, 22.0, up)), upright);
        c = c + (dot(base, vec3<f32>(0.3333)) + 0.006) * wash * 5.5 * exp(-up * 0.2) * upright;
        let glassy = sky(reflect(-v, n)) * 0.55 + g.rim.rgb * 0.03;
        let dark_pane = glassy * mix(0.6, 1.0, recess) * bars;
        let seen_pane = mix(dark_pane, lamp * inside * in.mat.w, on);
        c = mix(c, seen_pane, pane * front * near);
        // Too far off to tell the windows: what they come to together.
        c = c + lamp * front * (1.0 - near) * in.color.a * 0.26 * in.mat.w * (0.4 + 0.6 * r);
        return vec4<f32>(fogged(c, in.world), depth_of(in.world));
    } else if (kind == 8) {
        // Two colours in stripes along the body.
        let s = in.uv.x * in.fx.z - in.uv.y * in.fx.z * 0.5;
        let px = (abs(uv_x.x - uv_x.y * 0.5) + abs(uv_y.x - uv_y.y * 0.5)) * abs(in.fx.z);
        let k = smoothstep(0.5 - px, 0.5 + px, abs(fract(s) - 0.5) * 2.0);
        base = mix(in.color.rgb, in.side.rgb, k);
    } else if (kind == 9) {
        // A checkerboard on every side.
        let q = in.uv.xy * in.fx.z;
        let s = sin(q.x * 3.14159) * sin(q.y * 3.14159);
        base = mix(in.color.rgb, in.side.rgb, smoothstep(-0.02, 0.02, s));
    }

    if (kind == 10 || kind == 11) {
        // Paper pasted to a wall. A photograph on it is dots of ink, dense where it is dark;
        // too far off to tell the dots, their mean.
        if (kind == 11) {
            let l = sat((sqrt(dot(art, vec3<f32>(0.3, 0.59, 0.11))) - 0.08) * 1.12);
            let q = vec2<f32>(in.local.x * 0.72 - in.local.y, in.local.x * 0.72 + in.local.y) * in.fx.y;
            let f = length(fract(q) - 0.5);
            let run = abs(vec4<f32>(local_x.x, local_x.x, local_y.x, local_y.x) * 0.72 + vec4<f32>(-local_x.y, local_x.y, -local_y.y, local_y.y));
            let px = (run.x + run.y + run.z + run.w) * abs(in.fx.y);
            let dots = 1.0 - smoothstep(-0.6 * px, 0.6 * px, f - sqrt(1.0 - l) * 0.74);
            let ink = mix(dots, 1.0 - l, smoothstep(0.35, 0.9, px));
            base = mix(in.color.rgb, in.side.rgb, ink);
        }
        let q = in.world.xy + in.fx.w * 13.0;
        let soft = noise2(q * 0.55) * 0.6 + noise2(q * 2.1) * 0.4;
        let fold = abs(noise2(q * vec2<f32>(1.1, 0.45)) - 0.5);
        let run = abs(noise2(q * vec2<f32>(0.4, 1.5) + 7.0) - 0.5);
        let crease = smoothstep(0.035, 0.0, fold) - 0.7 * smoothstep(0.04, 0.0, run);
        base = base * (0.76 + 0.44 * soft) * (1.0 + 0.16 * crease);
        n = normalize(n + vec3<f32>(noise2(q * 1.7) - 0.5, noise2(q * 1.7 + 9.0) - 0.5, 0.0) * 0.38);
    } else if (kind == 12) {
        // Bricks, painted once: some of it has come off, none of them quite the same.
        let q = in.world.xy * in.fx.z;
        let row = floor(q.y * 2.6);
        let at = vec2<f32>(q.x * 0.92 + 0.5 * (row - 2.0 * floor(row * 0.5)), q.y * 2.6);
        let id = floor(at);
        let f = fract(at);
        let px = wide.xy * vec2<f32>(0.92, 2.6) * abs(in.fx.z) + 1e-4;
        let e = min(f, 1.0 - f);
        let wear = noise2(q * 5.0) * 0.05;
        let joint = min(smoothstep(0.03 + wear * 0.6 - px.x, 0.05 + wear * 0.6 + px.x, e.x), smoothstep(0.07 + wear - px.y, 0.12 + wear + px.y, e.y));
        let r = hash2(id);
        let chip = smoothstep(0.62, 0.68, noise2(q * 1.3 + 3.0) * 0.7 + noise2(q * 6.0) * 0.3);
        let bare = mix(vec3<f32>(0.2, 0.085, 0.06), vec3<f32>(0.11, 0.06, 0.05), r);
        base = mix(in.color.rgb * (0.72 + 0.5 * r), bare * (0.4 + 1.2 * dot(in.color.rgb, vec3<f32>(0.33))) + in.color.rgb * 0.25, chip * 0.75);
        base = base * (0.7 + 0.5 * noise2(q * 9.0)) * mix(0.9, 1.1, noise2(q * 0.35));
        base = mix(in.side.rgb * (0.7 + 0.5 * noise2(q * 14.0)), base, joint);
        // Its edges catch the light on one side and lose it on the other.
        let bend = vec2<f32>(smoothstep(0.12, 0.03, f.x) - smoothstep(0.12, 0.03, 1.0 - f.x), smoothstep(0.24, 0.07, f.y) - smoothstep(0.24, 0.07, 1.0 - f.y));
        let fine = 1.0 - smoothstep(0.15, 0.6, max(px.x, px.y));
        n = normalize(n + vec3<f32>(-bend * 0.75 * joint * fine + (vec2<f32>(noise2(q * 7.0), noise2(q * 7.0 + 5.0)) - 0.5) * 0.5 * fine, 0.0));
    }

    if (kind == 13) {
        // A record. Outward along its face comes from how the radius changes over the picture;
        // the grooves run across that, and each throws the light back in a fan.
        let r = length(in.local.xy) * 2.0;
        let run = vec2<f32>(dot(in.local.xy, local_x.xy), dot(in.local.xy, local_y.xy)) * 4.0 / max(r, 1e-3);
        let px = abs(run.x) + abs(run.y) + 1e-4;
        let ax = cross(world_y, n);
        let ay = cross(n, world_x);
        let turned = select(-1.0, 1.0, dot(world_x, ax) >= 0.0);
        let outward = normalize((ax * run.x + ay * run.y) * turned + n * 1e-5);
        let along = cross(n, outward);
        let h = normalize(g.light.xyz + v);
        let across = dot(along, h);
        let round = atan2(in.local.y, in.local.x);
        // No groove is quite like the next: the fans shimmer as it turns.
        let own = 0.72 + 0.4 * noise2(vec2<f32>(round * 5.0, r * 34.0)) + 0.16 * noise2(vec2<f32>(round * 22.0 + 9.0, r * 90.0));
        let fan = pow(max(1.0 - across * across, 0.0), 26.0) * own + 0.22 * pow(max(1.0 - across * across, 0.0), 4.0);
        let fine = 1.0 - smoothstep(0.25, 0.7, px * 60.0);
        let groove = 1.0 - 0.35 * fine * (0.5 + 0.5 * sin(r * 380.0));
        // Between the songs, at the rim and round the label it is smooth.
        var bare = max(smoothstep(0.965 - px, 0.965 + px, r), 1.0 - smoothstep(0.4 - px, 0.4 + px, r));
        bare = max(bare, line(r - 0.53, 0.006, px));
        bare = max(bare, line(r - 0.655, 0.006, px));
        bare = max(bare, line(r - 0.71, 0.006, px));
        bare = max(bare, line(r - 0.86, 0.006, px));
        let facing = max(dot(n, g.light.xyz), 0.0);
        let lit = shadow(in.world, n, pix) * step(0.0001, facing);
        let shine = pow(max(dot(n, h), 0.0), 90.0);
        var c = in.color.rgb * (0.35 + 0.65 * lit);
        c = c + mix(vec3<f32>(1.0), in.side.rgb, 0.35) * (fan * groove * 0.34 * (1.0 - bare) + bare * shine * 0.7) * (0.12 + 0.88 * lit) * on_face(part);
        c = c + in.side.rgb * pow(1.0 - sat(dot(n, v)), 5.0) * 0.25;
        return vec4<f32>(fogged(c, in.world), depth_of(in.world));
    }
    if (kind == 2) {
        // Metal: nothing of its own but its tint, the rest is the room in it.
        let r = reflect(-v, n);
        let edge_on = pow(sat(1.0 - dot(n, v)), 4.0);
        let seen = room(r);
        let lit = shadow(in.world, n, pix) * gobo(in.world);
        var c = seen * mix(base, vec3<f32>(1.0), edge_on * 0.7) * (0.55 + 0.45 * lit);
        c = mix(c, base * (0.35 + 0.65 * lit), keep * 0.55);
        c = c * mix(1.0, 0.45, deep) + base * glow;
        if (in.mat.y > 1.5) {
            // A flat letter would show one spot of the room, and be grey. It is polished as if
            // it were round, so all of it runs over its height, and slides as the eye moves.
            let s = in.local.y * 1.4 - 0.46 + r.y * 0.55 + sin(in.world.x * 0.9 + r.x * 4.0) * 0.07;
            c = mix(c, polish(s) * mix(base, vec3<f32>(1.0), 0.12) * (0.66 + 0.34 * lit), on_face(part));
        }
        return vec4<f32>(fogged(c, in.world), depth_of(in.world));
    }
    if (kind == 3) {
        // A lit tube or a lit face: `keep` is how far a tube goes to white in the middle.
        let facing = sat(dot(n, v));
        let core = mix(base, vec3<f32>(1.0), in.mat.z * pow(facing, 3.0));
        let dim = mix(1.0, 0.55, sat(part) * deep);
        let c = core * glow * dim + base * 0.06;
        return vec4<f32>(fogged(c, in.world), depth_of(in.world));
    }
    var c = shade(base, n, v, in.world, pix, gloss, keep, deep);
    c = c + base * glow;
    // What burns away glows at its edge.
    c = c + in.side.rgb * edge * 3.0 + vec3<f32>(1.0, 0.5, 0.15) * edge * edge * 2.0 * step(0.5, in.side.a);
    return vec4<f32>(fogged(c, in.world), depth_of(in.world));
}

fn on_face(part: f32) -> f32 { return 1.0 - sat(part * 2.0); }

// Yellow paint goes toward orange where it is dark; with only less light on it, it would be olive.
fn shaded(c: vec3<f32>, dark: f32) -> vec3<f32> {
    let yellow = sat((c.g - c.b) / max(c.r, 1e-4)) * sat((c.r / max(c.g, 1e-4) - 0.85) * 4.0);
    return vec3<f32>(c.r, c.g * (1.0 - 0.7 * yellow * dark), c.b);
}

fn shade(base: vec3<f32>, n: vec3<f32>, v: vec3<f32>, world: vec3<f32>, pix: vec2<f32>, gloss: f32, keep: f32, deep: f32) -> vec3<f32> {
    let facing = max(dot(n, g.light.xyz), 0.0);
    var lit = 0.0;
    // What is read is hardly crossed by the pattern in the light.
    if (facing > 0.0) { lit = shadow(world, n, pix) * mix(gobo(world), 1.0, sat(keep * 1.45)); }
    let light = mix(g.low.rgb, g.high.rgb, n.y * 0.5 + 0.5) + g.key.rgb * facing * lit;
    var c = shaded(base, 1.0 - sat(dot(light, vec3<f32>(0.3333)))) * light;
    // A face that is read keeps its own colour, only shaded by what falls across it. Round
    // things turn away from the light little by little.
    c = mix(c, base * (0.5 + 0.5 * mix(0.35, lit, smoothstep(0.0, 0.18, facing))), keep);
    c = c * mix(1.0, 0.42, deep * deep);
    if (gloss > 0.0) {
        let h = normalize(g.light.xyz + v);
        let shine = pow(max(dot(n, h), 0.0), mix(18.0, 160.0, gloss)) * mix(0.25, 1.6, gloss) * lit;
        let fresnel = 0.04 + 0.96 * pow(1.0 - sat(dot(n, v)), 5.0);
        c = c + g.key.rgb * shine + room(reflect(-v, n)) * fresnel * gloss * 0.7;
    }
    // A gloss below 0 is something so large and flat that an edge of light would run all over it.
    let rim = pow(1.0 - sat(dot(n, v)), 3.0) * sat(0.6 - dot(n, g.light.xyz) * 0.6 + n.y * 0.3) * step(0.0, gloss);
    return c + g.rim.rgb * rim * g.rim.w;
}

// ------------------------------------------------------------------------- a street at night

// Which of its two pictures a wall of lamps shows: they change with the bar.
fn turned() -> f32 { return step(g.cues[2].z + 0.01, g.cues[2].w); }

// A wall of lamps, each a dot of its own, or a letter on one: `fx.w` of them across it and
// `mat.z` up it, or `fx.w` to an em of a letter. `side.a` says what it shows in one bar and, times
// eight, what in the next.
fn lamps(in: VOut, wide: vec2<f32>) -> vec3<f32> {
    let letter = in.mat.z < 0.5;
    let many = vec2<f32>(in.fx.w, select(in.mat.z, in.fx.w, letter));
    let odd = turned();
    let shows = i32(select(in.side.a - 8.0 * floor(in.side.a / 8.0), floor(in.side.a / 8.0), odd > 0.5) + 0.5);
    if (letter && shows == 0) { discard; }
    let q = (in.local.xy + 0.5) * many;
    let id = floor(q);
    let px = max(wide.x * many.x, wide.y * many.y);
    // Too far off to tell the lamps, what they come to together.
    let spot = mix(1.65 * smoothstep(0.47 + 0.5 * px, 0.36 - 0.5 * px, length(fract(q) - 0.5)), 1.0, smoothstep(0.3, 0.85, px));
    if (letter) { return in.color.rgb * (spot * in.mat.w * 0.95 + 0.02); }
    let aspect = many.x / many.y;
    let c = (id + 0.5) / many - 0.5;
    let at = vec2<f32>(c.x * aspect, c.y);
    let beat = g.beat.y * step(0.01, g.song.z);
    var shown = vec3<f32>(0.0);
    if (shows == 1) {
        // The song's cover in two of its colours, white where it is brightest.
        let art = textureSampleGrad(pictures, smp, in.uv.xy, i32(max(in.fx.z, 0.0) + 0.5), vec2<f32>(1.0 / many.x, 0.0), vec2<f32>(0.0, 1.0 / many.y)).rgb;
        let l = smoothstep(0.1, 0.95, sqrt(dot(art, vec3<f32>(0.3, 0.59, 0.11))));
        shown = mix(in.side.rgb * 0.16, in.color.rgb, smoothstep(0.0, 0.62, l)) * (0.25 + 0.9 * l) + vec3<f32>(0.42) * smoothstep(0.7, 1.0, l);
    } else if (shows == 2) {
        // The voice as a wave, the same to both sides of its middle.
        let k = abs(id.x + 0.5 - many.x * 0.5);
        let high = level(floor(k * 0.5) + 3.0) * (1.0 - 0.75 * smoothstep(0.1, 0.52, k / many.x)) * 1.35;
        let y = abs(c.y) * 2.0;
        shown = mix(in.color.rgb, in.side.rgb, smoothstep(0.1, 0.8, y)) * step(y, high + 0.04) + in.side.rgb * 0.05;
    } else if (shows == 3) {
        // Rings running out from its middle, one with every beat.
        let r = length(at) * 2.1 - beat * 0.5;
        let w = fract(r);
        let ring = smoothstep(0.0, 0.06, w) * smoothstep(0.5, 0.44, w);
        shown = mix(in.color.rgb, in.side.rgb, step(0.5, fract(r * 0.5 + 0.01))) * ring * (1.15 - 0.6 * length(at)) + in.side.rgb * 0.04;
    } else if (shows == 4) {
        // Arrows on their way across it.
        let w = fract((at.x + abs(at.y) * 0.8) * 1.3 - beat * 0.5);
        shown = mix(in.color.rgb, in.side.rgb, step(0.5, fract((at.x + abs(at.y) * 0.8) * 0.65 - beat * 0.25))) * smoothstep(0.0, 0.05, w) * smoothstep(0.46, 0.4, w) + in.side.rgb * 0.04;
    } else {
        // Nothing but its own colour, darker toward the middle: for letters to stand on.
        let e = max(abs(c.x), abs(c.y)) * 2.0;
        shown = in.side.rgb * (0.03 + 0.14 * smoothstep(0.55, 1.0, e)) + in.color.rgb * 0.9 * step(0.97, e);
    }
    return shown * spot * in.mat.w + in.side.rgb * 0.012 + vec3<f32>(0.003);
}

// What words stand on in a street: a pane of dark glass with a thin line of light round it and
// fine lines of lamps behind, `px` metres of it to a pixel.
fn panel(in: VOut, n: vec3<f32>, v: vec3<f32>, pix: vec2<f32>, px: f32) -> vec3<f32> {
    let size = vec3<f32>(in.fx.z, in.fx.w, in.uv.x);
    let p = in.local;
    let left = size - abs(p);
    // The nearest of its six sides is the one that is looked at; the next one on is its edge.
    let near = min(left.x, min(left.y, left.z));
    var edge = left.x + left.y + left.z - near - max(left.x, max(left.y, left.z));
    if (in.uv.y < 0.56) { edge = left.y; }
    let upright = step(abs(n.y), 0.6);
    let k = clamp(min(size.y, max(size.x, size.z)) * 0.5, 0.35, 1.0);
    let frame = line(edge - 0.13 * k, 0.026 * k, px * 0.6) * upright;
    let halo = exp(-abs(edge - 0.13 * k) * 7.0 / k) * upright;
    let fine = (0.5 + 0.5 * cos(p.y * TAU / 0.085)) * (1.0 - smoothstep(0.02, 0.05, px));
    let up = p.y / max(size.y, 0.01) * 0.5 + 0.5;
    var c = shade(in.side.rgb, n, v, in.world, pix, 0.7, 0.0, 0.0);
    // A line of light runs up it with every bar.
    let run = fract(g.beat.y * 0.25) * 1.5;
    let bar = exp(-abs(up - run) * 26.0) * step(0.01, g.song.z);
    c = c + in.color.rgb * upright * ((0.035 + 0.075 * (1.0 - up) * (1.0 - up)) * (0.7 + 0.6 * fine) + 0.10 * bar * (0.4 + fine));
    return c + in.color.rgb * in.mat.w * (frame + 0.11 * halo);
}

// Where one ends up who looks into a room `size` wide, high and deep through the point `at` of
// its open side, the way `d`; and on what: its back 0, a side 1, its ceiling 2, its floor 3.
fn inside(at: vec2<f32>, size: vec3<f32>, d: vec3<f32>) -> vec4<f32> {
    let back = size.z / max(d.z, 1e-3);
    let side = select(at.x, size.x - at.x, d.x > 0.0) / max(abs(d.x), 1e-4);
    let over = select(at.y, size.y - at.y, d.y > 0.0) / max(abs(d.y), 1e-4);
    let s = min(back, min(side, over));
    var on = 0.0;
    if (s < back) { on = select(select(3.0, 2.0, d.y > 0.0), 1.0, side <= over); }
    return vec4<f32>(vec3<f32>(at, 0.0) + d * s, on);
}

// Somebody standing at `x`, `high` tall: how much of the point is in their shadow.
fn somebody(p: vec2<f32>, high: f32, soft: f32) -> f32 {
    let y = p.y / high;
    let head = smoothstep(0.075 + soft, 0.075 - soft, length(vec2<f32>(p.x / high, y - 0.92)));
    let wide = mix(0.12, 0.065, smoothstep(0.5, 0.0, y)) * smoothstep(0.87, 0.8, y);
    return max(head, smoothstep(wide + soft, wide - soft, abs(p.x) / high) * step(y, 0.87));
}

// The front of a house: shops at its foot, windows above them, and rooms behind the glass that one
// sees into. `mat.y` is how high the shops are, `mat.z` how wide a window is with the wall beside
// it; `color` is the light in it, `color.a` how many of its windows are lit, `side` its wall and
// `side.a` a number of its own.
fn front(in: VOut, n: vec3<f32>, v: vec3<f32>, pix: vec2<f32>, world_x: vec3<f32>, world_y: vec3<f32>) -> vec3<f32> {
    let size = vec3<f32>(in.fx.z, in.fx.w, in.uv.x);
    let p = in.local;
    let own = in.side.a;
    let grime = noise2(vec2<f32>(p.x + p.z, p.y * 0.4) * 0.35 + own * 50.0);
    if (abs(n.y) > 0.5) { return shade(in.side.rgb * (0.6 + 0.5 * grime), n, v, in.world, pix, 0.0, 0.0, 0.0); }
    // How far along the side that is looked at, and how far up it.
    let end = size.x - abs(p.x) < size.z - abs(p.z);
    let half = select(size.x, size.z, end);
    let along = select(p.x * sign(p.z), -p.z * sign(p.x), end) + half;
    let up = p.y + size.y;
    let across = vec3<f32>(n.z, 0.0, -n.x);
    let px = vec2<f32>(abs(dot(world_x, across)) + abs(dot(world_y, across)), abs(world_x.y) + abs(world_y.y)) + 1e-4;
    let d = vec3<f32>(-dot(v, across), -v.y, max(dot(v, n), 0.04));
    let tone = in.color.rgb;
    let pale = mix(tone, vec3<f32>(dot(tone, vec3<f32>(0.33)) + 0.12), 0.45);
    let shop = in.mat.y;
    let glass = heavens(normalize(reflect(-v, n) + vec3<f32>(0.0, 0.12, 0.0))) * (0.25 + 0.75 * pow(1.0 - d.z, 3.0)) + g.rim.rgb * 0.004;
    var wall = in.side.rgb * (0.65 + 0.7 * grime);
    var seen = vec3<f32>(0.0);
    var pane = 0.0;

    if (up < shop) {
        // Shops: a broad pane each, a board over it for the name, and between them the wall.
        let many = max(round(half * 2.0 / (in.mat.z * 2.2)), 1.0);
        let w = half * 2.0 / many;
        let id = floor(along / w);
        let r = hash2(vec2<f32>(id + 3.0, own * 91.0));
        let q = vec2<f32>(along - id * w, up);
        let high = shop * 0.74;
        let foot = shop * 0.07;
        let e = min(min(q.x - w * 0.05, w * 0.95 - q.x), min(q.y - foot, high - q.y));
        pane = smoothstep(-px.x, px.x, e);
        wall = wall * mix(1.0, 0.5, smoothstep(high, high + 0.02 * shop, q.y) * smoothstep(shop * 0.97, shop * 0.95, q.y));
        if (r > 0.8) {
            // One that is shut: a shutter down, with the light of the street along its ribs.
            let ribs = 0.5 + 0.5 * cos(q.y * TAU / (shop * 0.035));
            seen = wall * (0.6 + 0.9 * ribs * (1.0 - smoothstep(0.01, 0.03, px.y / shop))) + tone * 0.012 * ribs;
        } else {
            let room = vec3<f32>(w * 0.9, high - foot, shop * mix(0.8, 1.5, fract(r * 13.0)));
            let at = vec2<f32>(q.x - w * 0.05, q.y - foot);
            let there = inside(at, room, d);
            let deep = there.z / room.z;
            // Tubes along its ceiling light it, the walls a little less the farther in.
            let tubes = smoothstep(0.1, 0.05, abs(fract(there.x / room.x * 3.0) - 0.5));
            var lit = pale * mix(0.62, 0.34, deep) * mix(0.55, 1.0, there.y / room.y);
            if (there.w > 1.5 && there.w < 2.5) { lit = pale * (0.3 + 1.9 * tubes * smoothstep(0.02, 0.08, deep)); }
            if (there.w > 2.5) { lit = pale * 0.16 * (1.0 + deep); }
            if (there.w < 1.5) {
                // Shelves with things on them, or pictures.
                let run = select(there.x, there.z, there.w > 0.5);
                let row = there.y / (room.y * 0.19);
                let line_ = floor(row);
                let step_ = shop * mix(0.05, 0.13, hash2(vec2<f32>(line_, id + r)));
                let thing = floor(run / step_);
                let h = hash3(vec3<f32>(thing, line_ + there.w * 7.0, id + own * 31.0));
                let f = vec2<f32>(fract(run / step_), fract(row));
                let is = step(f.y, 0.25 + 0.5 * h) * step(0.12, f.x) * step(f.x, 0.55 + 0.4 * fract(h * 9.0)) * step(0.28, fract(h * 23.0)) * step(line_, 4.0);
                let board = step(0.9, f.y);
                let paint = mix(mix(tone * 1.1, vec3<f32>(0.55), step(0.55, fract(h * 5.0))), g.rim.rgb * 0.6, step(0.8, fract(h * 7.0)));
                let near = 1.0 - smoothstep(0.2, 0.7, max(px.x / step_, px.y / (room.y * 0.19)));
                lit = mix(lit, paint * mix(0.5, 0.2, h) * (0.5 + there.y / room.y), is * near);
                lit = lit * (1.0 - 0.6 * board * near);
            }
            // Whoever is in there, and what stands in the window.
            let s = shop * 0.32 / d.z;
            let who = at + d.xy * s - vec2<f32>(room.x * (0.18 + 0.64 * fract(r * 37.0)), 0.0);
            var shade_ = somebody(who, shop * 0.5, 0.004 + px.x / shop) * step(0.35, fract(r * 53.0));
            let s2 = shop * 0.1 / d.z;
            let low = at + d.xy * s2;
            let spot = floor(low.x / (shop * 0.2));
            let tall = shop * (0.06 + 0.2 * hash2(vec2<f32>(spot, r * 77.0)));
            let g2 = abs(fract(low.x / (shop * 0.2)) - 0.5);
            shade_ = max(shade_, step(low.y, tall) * step(g2, 0.16 + 0.12 * fract(r * 71.0 + spot * 0.37)) * step(0.45, hash2(vec2<f32>(spot + 9.0, r))));
            lit = mix(lit, tone * 0.012, shade_ * 0.94);
            // The bars of the window, and the street in the glass.
            let bars = max(line(fract(q.x / (w * 0.3)) - 0.5, 0.012, px.x / (w * 0.3)), line(q.y - high * 0.8, shop * 0.008, px.y));
            seen = (lit * in.mat.w + glass * 0.4) * (1.0 - 0.9 * bars);
        }
    } else {
        // Windows, each floor of the house like the next.
        let many = max(round(half * 2.0 / in.mat.z), 1.0);
        let w = half * 2.0 / many;
        let floors = max(round((size.y * 2.0 - shop) / (in.mat.z * 0.95)), 1.0);
        let h = (size.y * 2.0 - shop) / floors;
        let cell = vec2<f32>(along / w, (up - shop) / h);
        let id = floor(cell);
        let f = fract(cell);
        let kind = fract(own * 7.3);
        // Narrow ones with piers between them, broad ones, or whole bands of glass.
        let m = select(select(0.035, 0.12, kind < 0.72), 0.23, kind < 0.38);
        let q = vec2<f32>((f.x - m) / (1.0 - 2.0 * m), (f.y - 0.2) / 0.62);
        let qx = px / vec2<f32>(w * (1.0 - 2.0 * m), h * 0.62);
        pane = smoothstep(-qx.x, qx.x, min(q.x, 1.0 - q.x)) * smoothstep(-qx.y, qx.y, min(q.y, 1.0 - q.y));
        let r = hash3(vec3<f32>(id, own * 60.0));
        // More of them are lit where the song is loud, and some of those with the beat.
        let share = in.color.a * (0.62 + 0.75 * g.cues[1].y);
        let on = smoothstep(share + 0.015, share - 0.015, r) * (0.55 + 0.6 * fract(r * 91.0) + 0.7 * step(0.86, fract(r * 47.0)) * g.beat.z);
        let near = 1.0 - smoothstep(0.35, 0.95, max(px.x / w, px.y / h) * 1.6);
        let there = inside(vec2<f32>(f.x * w, f.y * h), vec3<f32>(w, h, w * 1.1), d);
        let to = (there.xyz - vec3<f32>(w * 0.5, h * 0.95, w * 0.5)) / w;
        var lit = mix(tone, pale, step(0.5, fract(r * 11.0))) * (0.3 + 1.15 / (1.0 + 7.0 * dot(to, to))) * select(1.0, 0.6, there.w > 0.5);
        // A blind let down some of the way, a curtain drawn, or somebody at the window.
        let e = fract(r * 17.0);
        let slats = 0.42 + 0.5 * smoothstep(0.3, 0.6, abs(fract(q.y * 13.0) - 0.5) * 2.0) * (1.0 - smoothstep(0.02, 0.06, qx.y));
        lit = lit * mix(1.0, slats, step(1.0 - 0.9 * fract(r * 29.0), q.y) * step(e, 0.42));
        let fold = 0.45 + 0.2 * sin(q.x * 70.0) * (1.0 - smoothstep(0.02, 0.05, qx.x));
        lit = lit * mix(1.0, fold, step(0.6, e) * step(min(q.x, 1.0 - q.x), 0.12 + 0.3 * fract(r * 31.0)));
        lit = lit * (1.0 - 0.9 * step(abs(e - 0.51), 0.045) * somebody(vec2<f32>((q.x - 0.4) * w, q.y * h * 0.62 + h * 0.18), h * 0.62, 0.01 + qx.x));
        let bars = max(line(q.x - 0.5, 0.012, qx.x), line(q.y - 0.7, 0.014, qx.y) * step(0.38, kind));
        seen = mix(glass * 0.55, lit * in.mat.w * 0.62, sat(on)) * (1.0 - 0.85 * bars);
        // A ledge under each with its shadow, and the joints of the wall.
        let ledge = line(f.y - 0.165, 0.022, px.y / h);
        let under = smoothstep(0.14, 0.12, f.y) * smoothstep(0.0, 0.12, f.y);
        let pier = line(f.x, 0.03, px.x / w) + line(f.x - 1.0, 0.03, px.x / w);
        wall = wall * (1.0 + near * (1.1 * ledge - 0.45 * under + 0.5 * pier));
        pane = pane * near;
        // Too far off to tell the windows: what they come to together.
        wall = wall + tone * in.mat.w * 0.07 * share * (1.0 - near) * (0.4 + 0.6 * r);
    }
    // The street lights its foot: what comes out of the shops, and the signs.
    var c = shade(wall, n, v, in.world, pix, 0.0, 0.0, 0.0);
    c = c + (dot(in.side.rgb, vec3<f32>(0.33)) + 0.004) * tone * 2.2 * exp(-max(up - shop * 0.6, 0.0) / shop) * in.mat.w;
    return mix(c, seen, pane);
}

// ------------------------------------------------------------------------------------- sky

struct Full {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> Full {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: Full;
    out.clip = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(p.x, 1.0 - p.y);
    return out;
}

fn cloud(p: vec2<f32>) -> f32 {
    return noise2(p) * 0.5 + noise2(p * 2.1 + 7.0) * 0.27 + noise2(p * 4.3 + 19.0) * 0.15 + noise2(p * 8.7 + 3.0) * 0.08;
}

// Everything behind the set, looking along `d`.
fn heavens(d: vec3<f32>) -> vec3<f32> {
    let kind = g.sky_high.w;
    var c = sky(d);
    let toward = dot(d, g.sun.xyz);
    if (g.sun.w > 0.0) {
        // The disc, and the light round it.
        let disc = smoothstep(cos(g.sun.w), cos(g.sun.w * 0.97), toward);
        let halo = pow(max(toward, 0.0), g.sun_col.w);
        var face = g.sun_col.rgb;
        var whole = 1.0;
        if (kind > 4.5 && kind < 5.5) {
            // Cut into bars, wider toward its foot, one colour running into another.
            let up = (d.y - g.sun.y) / max(sin(g.sun.w), 1e-3);
            let run = 9.0 * length(g.up.xyz) * g.screen.w / max(sin(g.sun.w), 1e-3) + 1e-4;
            let gap = sat(0.34 - up * 0.72);
            let f = abs(fract(up * 4.5 - g.beat.x * 0.05) - 0.5) * 2.0;
            whole = 1.0 - smoothstep(-run * 2.0, run * 2.0, gap * 0.86 - f) * step(0.01, gap);
            face = mix(face, g.ground_b.rgb, sat(0.42 - up * 0.62));
        }
        c = mix(c, face, disc * whole) + g.sun_col.rgb * halo * select(0.35, 0.1, kind > 5.5) * (1.0 - disc * whole);
    }
    if (kind > 0.5 && kind < 1.5) {
        // Stars.
        let q = d / max(abs(d.x) + abs(d.y) + abs(d.z), 1e-4) * 46.0;
        let id = floor(q);
        let r = hash3(id);
        let at = fract(q) - 0.5 - (vec3<f32>(hash3(id + 1.0), hash3(id + 2.0), hash3(id + 3.0)) - 0.5) * 0.5;
        let twinkle = 0.6 + 0.4 * sin(g.beat.x * (1.0 + r * 3.0) + r * 40.0);
        c = c + vec3<f32>(1.0, 0.97, 0.92) * step(0.86, r) * smoothstep(0.13, 0.0, length(at)) * twinkle * 1.1 * smoothstep(-0.02, 0.2, d.y);
    } else if (kind > 1.5 && kind < 2.5) {
        // Rays fanning out from the sun.
        let side = normalize(cross(g.sun.xyz, vec3<f32>(0.0, 1.0, 0.0)));
        let up = cross(side, g.sun.xyz);
        let at = vec2<f32>(dot(d, side), dot(d, up));
        let q = fract((atan2(at.y, at.x) / TAU + g.beat.x * 0.006 * g.song.z) * 18.0);
        // How much of a ray one pixel spans.
        let w = 7.2 * length(g.right.xyz) * g.screen.z / max(length(at), 1e-3);
        let ray = smoothstep(0.5 - w, 0.5 + w, abs(q - 0.5) * 2.0);
        c = mix(c, g.sky_high.rgb, ray * smoothstep(0.999, 0.94, toward) * step(0.0, toward));
    } else if (kind > 2.5 && kind < 3.5) {
        // Clouds, lit from the sun's side.
        let q = d.xz / max(d.y + 0.18, 0.05) * 0.9 + vec2<f32>(g.beat.x * 0.012, 0.0);
        let n = cloud(q);
        let m = cloud(q + g.light.xz * 0.12);
        let k = smoothstep(0.46, 0.74, n) * smoothstep(-0.02, 0.22, d.y);
        c = mix(c, mix(g.sun_col.rgb, g.sky_low.rgb, sat(0.5 + (m - n) * 3.0)), k * 0.85);
    } else if (kind > 3.5 && kind < 4.5) {
        // Smoke hanging in the dark, moving slowly.
        let q = vec2<f32>(atan2(d.x, -d.z) * 2.2, d.y * 3.0);
        let w = g.beat.x * 0.03;
        let n = cloud(q + vec2<f32>(w, cloud(q * 0.7 - w) * 1.3));
        c = mix(c, g.sun_col.rgb, smoothstep(0.35, 0.85, n) * 0.55);
    }
    return c;
}

@fragment
fn fs_sky(in: Full) -> @location(0) vec4<f32> {
    let q = in.uv * 2.0 - 1.0;
    let d = normalize(g.fwd.xyz + g.right.xyz * q.x - g.up.xyz * q.y);
    return vec4<f32>(heavens(d), 400.0);
}

// ----------------------------------------------------------------------------------- floor

struct FloorOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
};

@vertex
fn vs_floor(@builtin(vertex_index) i: u32) -> FloorOut {
    let k = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    let p = k[i] * 260.0;
    var out: FloorOut;
    // A stage has a front edge.
    let z = g.eye.z + p.y;
    out.world = vec3<f32>(g.eye.x + p.x, g.ground.x, select(z, min(z, g.low.w), g.low.w != 0.0));
    out.clip = g.vp * vec4<f32>(out.world, 1.0);
    return out;
}

// Rings running out over the floor from where something landed.
fn landed(p: vec2<f32>) -> vec3<f32> {
    var slope = vec2<f32>(0.0);
    var height = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        let w = g.waves[i];
        let age = g.beat.x - w.z;
        if (w.w > 0.0 && age > 0.0 && age < 3.5) {
            let to = p - w.xy;
            let r = max(length(to), 0.001);
            let front = r - age * 3.6;
            let env = exp(-front * front * 0.55) * exp(-age * 1.1) * w.w;
            slope = slope + to / r * cos(front * 5.0) * env;
            height = height + env;
        }
    }
    return vec3<f32>(slope, height);
}

// Rain on standing water: little rings, each cell of the ground in its own time.
fn drops(p: vec2<f32>) -> vec2<f32> {
    var s = vec2<f32>(0.0);
    for (var i = 0; i < 2; i = i + 1) {
        let k = f32(i);
        let q = p * (1.2 + k * 0.7) + k * 17.3;
        let id = floor(q);
        let h = hash2(id + k * 3.0);
        let age = fract(g.beat.x * (0.9 + 0.5 * h) + h * 7.0);
        let at = fract(q) - 0.5 - (vec2<f32>(hash2(id + 5.0), hash2(id + 9.0)) - 0.5) * 0.35;
        let r = length(at);
        let d = r - age * 0.4;
        s = s + at / max(r, 0.01) * sin(d * 60.0) * smoothstep(0.07, 0.0, abs(d)) * (1.0 - age);
    }
    return s;
}

@fragment
fn fs_floor(in: FloorOut) -> @location(0) vec4<f32> {
    let pix = in.clip.xy;
    let to = in.world - g.eye.xyz;
    let far = length(to);
    let v = -to / max(far, 1e-4);
    let kind = i32(g.ground.z + 0.5);
    let p = in.world.xz;
    let q = p / max(g.ground.w, 0.01);
    let p_x = dpdx(p);
    let p_y = dpdy(p);
    let wide = abs(p_x) + abs(p_y);
    let px = max(wide.x, wide.y) / max(g.ground.w, 0.01);
    var base = g.ground_a.rgb;
    var n = vec3<f32>(0.0, 1.0, 0.0);
    var rough = 0.35;
    var mirror = g.ground.y;
    var glow = vec3<f32>(0.0);
    let hit = landed(p);
    let fade = 1.0 - smoothstep(0.25, 0.8, px);
    if (kind == 1) {
        // A grid of fine lines.
        let f = abs(fract(q) - 0.5);
        let k = max(line(0.5 - f.x, 0.012, px), line(0.5 - f.y, 0.012, px)) * fade;
        base = mix(base, g.ground_b.rgb, k * (1.0 - sat(g.ground_b.w)));
        glow = g.ground_b.rgb * k * g.ground_b.w * (0.55 + 0.45 * g.beat.w);
    } else if (kind == 2) {
        // A checkerboard, polished.
        let s = sin(q.x * 3.14159) * sin(q.y * 3.14159);
        base = mix(base, g.ground_b.rgb, mix(0.5, smoothstep(-px * 2.0, px * 2.0, s), fade));
        rough = 0.15;
    } else if (kind == 3) {
        // Wet tarmac: rough where it is dry, a mirror where water stands.
        let n1 = noise2(p * 0.42 + 3.0) * 0.6 + noise2(p * 1.3) * 0.4;
        let wet = smoothstep(0.42, 0.62, n1);
        let grit = noise2(p * 14.0) * 0.6 + noise2(p * 31.0) * 0.4;
        base = base * (0.65 + 0.5 * grit) * mix(1.0, 0.45, wet);
        mirror = mirror * mix(0.55, 1.0, wet);
        rough = mix(0.9, 0.12, wet);
        // Lane marks, worn.
        let lane = line(p.x, 0.09, wide.x) * step(0.45, fract(p.y * 0.16)) ;
        let kerb = line(abs(p.x) - g.ground.w, 0.07, wide.x);
        base = mix(base, g.ground_b.rgb, max(lane, kerb) * 0.75 * (0.4 + 0.6 * grit));
        // It is never quite flat, and rain rings on it.
        n = vec3<f32>((n1 - 0.5) * 0.12, 1.0, (noise2(p * 0.9 + 40.0) - 0.5) * 0.12);
        if (g.dust.x > 3.5 && g.dust.x < 4.5 && far < 26.0) {
            let d = drops(p) * wet * smoothstep(26.0, 8.0, far);
            n = n + vec3<f32>(d.x, 0.0, d.y) * 1.6;
        }
    } else if (kind == 4) {
        // Water.
        let t = g.beat.x;
        let a = noise2(p * 0.9 + vec2<f32>(t * 0.35, t * 0.21)) - noise2(p * 0.9 + vec2<f32>(0.18 + t * 0.35, t * 0.21));
        let b = noise2(p * 0.9 + vec2<f32>(4.0 - t * 0.17, t * 0.31)) - noise2(p * 0.9 + vec2<f32>(4.0 - t * 0.17, 0.18 + t * 0.31));
        let c = noise2(p * 3.1 + vec2<f32>(t * 0.8, -t * 0.5)) - noise2(p * 3.1 + vec2<f32>(0.2 + t * 0.8, -t * 0.5));
        n = vec3<f32>(a * 0.9 + c * 0.35, 1.0, b * 0.9 + c * 0.25);
        rough = 0.05;
    } else if (kind == 5) {
        // Worn concrete.
        let m = noise2(p * 0.7) * 0.5 + noise2(p * 2.9) * 0.3 + noise2(p * 11.0) * 0.2;
        base = base * (0.7 + 0.55 * m);
        let f = abs(fract(q) - 0.5);
        base = base * (1.0 - 0.5 * max(line(0.5 - f.x, 0.01, px), line(0.5 - f.y, 0.01, px)) * fade);
        mirror = mirror * (0.5 + 0.8 * noise2(p * 0.5 + 9.0));
        rough = 0.6;
    } else if (kind == 6) {
        // Rings about the light, one following another out.
        let out = p - g.pool.xy;
        let r = length(out);
        let s = r / max(g.ground.w, 0.01) - g.beat.x * 0.25 * g.song.z;
        let w = (abs(dot(out, p_x)) + abs(dot(out, p_y))) / max(r * g.ground.w, 1e-3);
        let k = smoothstep(0.5 - w, 0.5 + w, abs(fract(s) - 0.5) * 2.0);
        base = mix(base, g.ground_b.rgb, k);
    } else if (kind == 7) {
        // Boards.
        let b = floor(q.x);
        let f = abs(fract(q.x) - 0.5);
        let grain = noise2(vec2<f32>(p.x * 9.0 + b * 3.0, p.y * 0.7 + hash1(b) * 40.0));
        base = base * (0.72 + 0.35 * grain + 0.2 * hash1(b + 3.0));
        base = base * (1.0 - 0.75 * line(0.5 - f, 0.012, px) * fade);
        rough = 0.5;
    } else if (kind == 9) {
        // The lanes of a roll, the dark ones where a keyboard has black keys, and a line across
        // for each beat. The beat runs over them, away from whoever watches.
        let lane = floor(q.x);
        let key = lane - 12.0 * floor(lane / 12.0);
        let black = max(step(abs(abs(key - 2.0) - 1.0), 0.5), step(abs(abs(abs(key - 8.0) - 1.0) - 1.0), 0.5) * step(5.5, key) * step(key, 10.5));
        base = base * (1.0 - 0.62 * black * fade);
        let f = abs(fract(q.x) - 0.5);
        let beats = p.y * 0.25;
        let across = line(0.5 - abs(fract(beats) - 0.5), 0.008, wide.y * 0.25) * (1.0 - smoothstep(0.1, 0.5, wide.y * 0.25));
        let since = fract((beats + g.beat.y) * 0.125) * 8.0;
        let run = max(exp(-since * 2.4), 1.0 - smoothstep(0.0, 0.05, 8.0 - since)) * min(g.song.z, 1.0);
        glow = g.ground_b.rgb * g.ground_b.w * (line(0.5 - f, 0.018, px) * fade * 0.22 + across * 0.35 + run * 0.32);
        rough = 0.22;
    } else if (kind == 8) {
        // A road through open land, lines on it; past them the land, or a grid of light.
        let x = abs(p.x);
        let on = 1.0 - smoothstep(g.ground.w - wide.x, g.ground.w + wide.x, x);
        let w = min(wide.y * 0.25, 0.9);
        let dash = smoothstep(0.5 - w, 0.5 + w, abs(fract(p.y * 0.125) - 0.5) * 2.0);
        let marks = max(line(p.x, 0.1, wide.x) * dash, line(x - g.ground.w + 0.4, 0.09, wide.x)) * on;
        let f = abs(fract(p * 0.4) - 0.5);
        let run = wide * 0.4;
        let grid = max(line(0.5 - f.x, 0.014, run.x), line(0.5 - f.y, 0.014, run.y)) * (1.0 - smoothstep(0.3, 1.1, max(run.x, run.y)));
        let lit = sat(g.ground_b.w);
        let grit = 0.8 + 0.4 * noise2(p * 5.0) * (1.0 - smoothstep(0.02, 0.2, max(wide.x, wide.y)));
        base = mix(base, mix(base * 0.42, vec3<f32>(0.012), 0.45) * grit, on);
        base = mix(base, g.ground_b.rgb, marks * (1.0 - lit) * 0.92);
        glow = g.ground_b.rgb * lit * (marks * 0.85 + grid * (1.0 - on) * (0.55 + 0.45 * g.beat.w));
        mirror = mirror * on;
        rough = 0.3;
    }
    n = normalize(n * vec3<f32>(g.ground_a.w, 1.0, g.ground_a.w) + vec3<f32>(hit.x, 0.0, hit.y) * 0.35 * g.ground_a.w);

    let lit = shadow(in.world, vec3<f32>(0.0, 1.0, 0.0), pix) * gobo(in.world);
    let facing = max(dot(n, g.light.xyz), 0.0);
    let pool = exp(-dot(p - g.pool.xy, p - g.pool.xy) / max(g.pool.z * g.pool.z, 0.01)) * g.pool.w;
    var c = base * (g.high.rgb + g.key.rgb * facing * lit) * (1.0 + pool);

    // What stands on it, upside down in it.
    let fresnel = mix(select(0.25, 0.42, kind == 3), 1.0, pow(sat(1.0 - dot(n, v)), 3.0));
    let share = sat(mirror * fresnel);
    if (share > 0.004) {
        let bend = n.xz * vec2<f32>(0.10, 0.22);
        let suv = clamp(pix * g.screen.zw + bend, vec2<f32>(0.002), vec2<f32>(0.998));
        var seen = textureSampleLevel(mirror_sharp, smp, suv, 0.0);
        if (rough > 0.06) {
            // Rough ground draws what it mirrors out toward the eye.
            var soft = vec4<f32>(0.0);
            for (var i = 0; i < 5; i = i + 1) {
                let o = vec2<f32>(0.0, (f32(i) - 1.6) * 0.045 * rough);
                soft = soft + textureSampleLevel(mirror_soft, smp, clamp(suv + o, vec2<f32>(0.002), vec2<f32>(0.998)), 0.0);
            }
            seen = mix(seen, soft * 0.2, smoothstep(0.05, 0.4, rough));
        }
        // Light in the air is in it wherever it is; the sky only where nothing stands before it.
        var there = seen.rgb;
        if (seen.a < 0.996) {
            let r = reflect(-v, n);
            there = there + heavens(normalize(vec3<f32>(r.x, max(r.y, 0.01), r.z))) * (1.0 - sat(seen.a));
        }
        c = mix(c, there, share);
    }
    if (kind == 4) {
        let h = normalize(g.light.xyz + v);
        c = c + g.key.rgb * pow(max(dot(n, h), 0.0), 380.0) * 2.0 * lit;
    }
    c = c + glow + g.ground_b.rgb * hit.z * 0.25 * f32(g.ground_b.w > 0.0);

    // The floor runs into the horizon.
    let f = (1.0 - exp(-max(far - g.fog.y, 0.0) * g.fog.x)) * max(g.fog.z, smoothstep(90.0, 200.0, far));
    c = mix(c, sky(vec3<f32>(0.0, 0.0, -1.0)), f);
    return vec4<f32>(c, depth_of(in.world));
}

// ------------------------------------------------------------------------- light and shapes

// Drawn over what is there: `mat.y` 0 covers it, 1 adds light to it.
@fragment
fn fs_clear(in: VOut) -> @location(0) vec4<f32> {
    let kind = i32(in.mat.x + 0.5);
    let q = in.uv.xy * 2.0 - 1.0;
    let uv_x = dpdx(in.uv.xy);
    let uv_y = dpdy(in.uv.xy);
    let far = length(in.world - g.eye.xyz);
    var a = in.color.a;
    var c = in.color.rgb;
    if (kind == 0) {
        // A soft glow.
        let r = dot(q, q);
        a = a * exp(-r * 3.2) * smoothstep(1.0, 0.7, r);
        // One that reaches the floor fades into it rather than being cut off there.
        if (in.fx.z > 0.0) { a = a * smoothstep(0.0, in.fx.z, in.world.y - g.ground.x); }
    } else if (kind == 1) {
        // A beam from a lamp: bright at its root, spreading and thinning.
        let w = abs(q.x);
        let y = in.uv.y;
        a = a * exp(-w * w * 4.5) * pow(sat(1.0 - y), 1.4) * smoothstep(0.0, 0.03, y) * smoothstep(1.0, 0.75, w);
        a = a * (0.72 + 0.5 * noise2(vec2<f32>(in.world.x * 0.8 + g.beat.x * 0.2, in.world.y * 0.5 - g.beat.x * 0.12)));
    } else if (kind == 2) {
        // A ring.
        let r = length(q);
        let w = (abs(dot(q, uv_x)) + abs(dot(q, uv_y))) * 2.0 / max(r, 1e-3);
        a = a * smoothstep(in.fx.z - w, in.fx.z + w, r) * smoothstep(1.0, 1.0 - w * 2.0 - 0.01, r);
    } else if (kind == 3) {
        // A streak: sharp at its head, gone at its tail.
        a = a * exp(-q.y * q.y * 5.0) * in.uv.x * in.uv.x * smoothstep(1.0, 0.94, in.uv.x);
    } else if (kind == 4) {
        // A puff of smoke.
        let r = dot(q, q);
        let n = cloud(q * 1.3 + in.fx.w * 11.0 + vec2<f32>(g.beat.x * 0.05, 0.0));
        a = a * smoothstep(1.0, 0.1, r) * smoothstep(0.25, 0.75, n);
    } else if (kind == 6) {
        // A glint: four thin points.
        let s = exp(-abs(q.x) * 26.0) * exp(-q.y * q.y * 5.0) + exp(-abs(q.y) * 26.0) * exp(-q.x * q.x * 5.0);
        a = a * (s + exp(-dot(q, q) * 26.0)) * smoothstep(1.0, 0.6, max(abs(q.x), abs(q.y)));
    } else if (kind == 7) {
        // A picture.
        let art = textureSampleGrad(pictures, smp, in.uv.xy, i32(max(in.fx.z, 0.0) + 0.5), uv_x, uv_y).rgb;
        c = mix(art, mix(in.side.rgb, in.color.rgb, dot(art, vec3<f32>(0.3, 0.59, 0.11))), in.fx.y);
    } else if (kind == 8) {
        // A pane of glass.
        let n = normalize(in.normal);
        let v = normalize(g.eye.xyz - in.world);
        let f = pow(1.0 - abs(dot(n, v)), 3.0);
        c = mix(c, room(reflect(-v, n)), 0.5) ;
        a = a * mix(0.18, 1.0, f);
    } else if (kind == 21) {
        // Paint on wet ground: worn off here and there, thin where water stands on it, and lit as
        // the ground is.
        let p = in.world.xz;
        let wet = smoothstep(0.42, 0.62, noise2(p * 0.42 + 3.0) * 0.6 + noise2(p * 1.3) * 0.4);
        let grit = noise2(p * 14.0) * 0.6 + noise2(p * 31.0) * 0.4;
        let worn = smoothstep(0.2, 0.42, noise2(p * 1.9 + 20.0) * 0.55 + grit * 0.45);
        let run = (abs(uv_x) + abs(uv_y)) * 2.0;
        a = a * smoothstep(1.0, 1.0 - run.x - 0.004, abs(q.x)) * smoothstep(1.0, 1.0 - run.y - 0.004, abs(q.y));
        a = a * mix(1.0, 0.5, wet) * mix(0.35, 1.0, worn);
        let lit = shadow(in.world, vec3<f32>(0.0, 1.0, 0.0), in.clip.xy);
        let pool = exp(-dot(p - g.pool.xy, p - g.pool.xy) / max(g.pool.z * g.pool.z, 0.01)) * g.pool.w;
        c = c * (g.high.rgb + g.key.rgb * max(g.light.y, 0.0) * lit) * (0.8 + 0.3 * grit) * (1.0 + pool);
    } else if (kind == 22) {
        // The trail that lights leave which went by, the beat running along it.
        let x = in.uv.x;
        let run = exp(-fract(g.beat.y * step(0.01, g.song.z) + in.fx.w - x * in.fx.z) * 4.0);
        a = a * exp(-q.y * q.y * 6.0) * smoothstep(0.0, 0.08, x) * smoothstep(1.0, 0.92, x) * (0.28 + 1.5 * run);
    }
    a = a * smoothstep(g.eye.w * 0.6, g.eye.w * 1.8, far);
    // The air dims lights as it does bodies.
    a = a * exp(-max(far - g.fog.y, 0.0) * g.fog.x * g.fog.z * mix(0.4, 0.75, in.mat.y));
    return vec4<f32>(c * a * (1.0 + in.mat.w), a * (1.0 - in.mat.y));
}

// ------------------------------------------------------------------------------------ dust

struct DustOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) q: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) shape: vec2<f32>,
};

// What drifts in the air: each fleck finds its own way from its number and the time, and
// comes round again in a box that goes with the camera.
@vertex
fn vs_dust(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> DustOut {
    let corner = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    let q = corner[vi];
    let id = f32(ii);
    let r = vec4<f32>(hash1(id), hash1(id + 0.37), hash1(id + 0.71), hash1(id + 0.93));
    let t = g.beat.x * g.dust.z * mix(0.35, 1.0, g.song.z);
    let kind = i32(g.dust.x + 0.5);
    let box = g.dust.w;
    var fall = vec3<f32>(0.0);
    var size = g.dust.y * mix(0.35, 1.0, r.w * r.w);
    var stretch = vec2<f32>(1.0, 1.0);
    var spin = 0.0;
    var bright = 0.5 + 0.5 * sin(g.beat.x * (0.6 + r.x) + r.y * 40.0);
    if (kind == 1) {
        // Dust: hangs.
        fall = vec3<f32>(sin(t * 0.4 + r.x * 50.0), cos(t * 0.31 + r.y * 50.0), sin(t * 0.27 + r.z * 50.0)) * 0.7;
    } else if (kind == 2) {
        // Embers: rise, wander, flicker.
        fall = vec3<f32>(sin(t * 0.9 + r.x * 40.0) * 0.8, t * (0.6 + r.y), cos(t * 0.8 + r.z * 40.0) * 0.8);
        bright = 0.4 + 0.6 * hash2(vec2<f32>(id, floor(g.beat.x * 11.0)));
    } else if (kind == 3) {
        // Snow or ash: falls, rocking.
        fall = vec3<f32>(sin(t * 0.7 + r.x * 40.0) * 0.7, -t * (0.5 + 0.6 * r.y), cos(t * 0.6 + r.z * 40.0) * 0.5);
        bright = 0.9;
    } else if (kind == 4) {
        // Rain.
        fall = vec3<f32>(-t * 0.8, -t * (9.0 + 4.0 * r.y), 0.0);
        stretch = vec2<f32>(0.05, 2.4);
        spin = 0.09;
        bright = 0.6;
    } else if (kind == 5) {
        // Paper: falls, turning over.
        fall = vec3<f32>(sin(t * 1.1 + r.x * 40.0) * 1.1, -t * (0.8 + 0.7 * r.y), cos(t * 0.9 + r.z * 40.0) * 0.9);
        spin = t * (1.0 + 2.0 * r.x) + r.y * 6.0;
        stretch = vec2<f32>(1.0, abs(cos(t * (2.0 + 2.5 * r.z) + r.x * 6.0)) * 0.6 + 0.05);
        bright = 1.0;
    } else if (kind == 6) {
        // Lights out of focus, far off.
        fall = vec3<f32>(t * 0.05 * (r.x - 0.5), sin(t * 0.2 + r.y * 20.0) * 0.3, 0.0);
        size = size * mix(1.0, 2.2, r.z);
    }
    let home = (r.xyz - 0.5) * 2.0 * box;
    // Wrapped about the camera, so it is everywhere the camera goes.
    let around = g.eye.xyz + g.fwd.xyz * box * 0.75;
    let p0 = home + fall - around;
    let world = around + (fract(p0 / (2.0 * box) + 0.5) - 0.5) * 2.0 * box;
    let off = world - around;
    let edge = 1.0 - smoothstep(0.7, 1.0, max(max(abs(off.x), abs(off.y)), abs(off.z)) / box);
    let far = dot(world - g.eye.xyz, g.fwd.xyz);
    let c = cos(spin);
    let s = sin(spin);
    let e = vec2<f32>(q.x * stretch.x, q.y * stretch.y);
    let k = vec2<f32>(e.x * c - e.y * s, e.x * s + e.y * c) * size;
    let right = normalize(g.right.xyz);
    let up = normalize(g.up.xyz);
    var out: DustOut;
    out.clip = g.vp * vec4<f32>(world + right * k.x + up * k.y, 1.0);
    let above = f32(world.y > g.ground.x || g.ground.x < -90.0);
    let near = smoothstep(0.5, 1.6, far);
    var tint = g.dust_col.rgb;
    if (kind == 5) {
        // Paper comes in the scheme's colours.
        tint = mix(mix(g.dust_col.rgb, g.ground_b.rgb, step(0.4, r.x)), g.key.rgb, step(0.75, r.x));
    }
    out.color = vec4<f32>(tint, g.dust_col.a * bright * edge * above * near);
    out.q = q;
    out.shape = vec2<f32>(f32(kind), r.x);
    return out;
}

@fragment
fn fs_dust(in: DustOut) -> @location(0) vec4<f32> {
    let kind = i32(in.shape.x + 0.5);
    var a = in.color.a;
    var add = 1.0;
    let r = length(in.q);
    if (kind == 5) {
        add = 0.0;
        a = a * step(max(abs(in.q.x), abs(in.q.y)), 0.96);
    } else if (kind == 3) {
        add = 0.35;
        a = a * smoothstep(1.0, 0.35, r);
    } else if (kind == 6) {
        // Out of focus: a disc a little brighter at its rim.
        a = a * smoothstep(1.0, 0.93, r) * mix(0.55, 1.0, smoothstep(0.55, 0.95, r));
    } else {
        a = a * exp(-r * r * 4.0) * smoothstep(1.0, 0.6, r);
    }
    return vec4<f32>(in.color.rgb * a, a * (1.0 - add));
}

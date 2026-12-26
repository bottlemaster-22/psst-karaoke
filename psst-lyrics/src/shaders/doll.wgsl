// Figures that bend and are drawn the way a cartoon is: flat colour, a hard edge between light
// and shade, a line round everything, and a face that is drawn rather than modelled. This goes
// after space.wgsl and uses what is said there.

struct Doll {
    bones: array<vec4<f32>, 192>, // three rows a bone
    // Four an ink: its colour and what sort of thing it is; its shade and how much it glows; a
    // second colour and from where on along the piece it is that; gloss, line, pattern, scale.
    inks: array<vec4<f32>, 64>,
    // 0 how far gone, how much the stage's light tints it, its rim, how large it is drawn
    // 1 the eyes' upper colour, 2 their lower, 3 lashes and brows, and how red the cheeks are
    // 4 where it looks (across, up), how open the left and the right eye are
    // 5 the mouth: how open, how wide, how round, how much it smiles
    // 6 the brows: up on the left, on the right, how cross; the lower lids up
    // 7 where the eyes are: outward, up, half as wide, half as high as wide
    // 8 where the mouth is, the nose; what mark is on the cheek; how far the eyes slant
    // 9 the mark's colour, and how much it glows
    // 10 the cheeks' colour; how low the hair's shadow comes
    // 11 the middle of what turns behind the head; how far its bars go out
    face: array<vec4<f32>, 12>,
};

@group(3) @binding(0) var<uniform> doll: Doll;

const CLOTH: i32 = 0;
const SKIN: i32 = 1;
const HAIR: i32 = 2;
const FACE: i32 = 3;
const SHINY: i32 = 4;
const LAMP: i32 = 5;
const METER: i32 = 6;

struct DIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec4<f32>,
    @location(2) uv: vec2<f32>,
};

struct DOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) local: vec3<f32>,
    // How far along its piece, how deep in a fold.
    @location(3) own: vec2<f32>,
    @location(4) @interpolate(flat) ink: u32,
};

struct Bent {
    world: vec3<f32>,
    normal: vec3<f32>,
    own: vec2<f32>,
    ink: u32,
};

fn bent(in: DIn) -> Bent {
    // Whole numbers up to 2^24, which is as far as they go exactly: nothing may be added.
    let a = u32(in.uv.x);
    let b = u32(in.uv.y);
    let bones = vec3<u32>(a & 63u, (a >> 6u) & 63u, (a >> 12u) & 63u) * 3u;
    let first = f32(b & 127u) / 127.0;
    let second = f32((b >> 7u) & 127u) / 127.0;
    let much = vec3<f32>(first, second, 1.0 - first - second);
    let r0 = doll.bones[bones.x] * much.x + doll.bones[bones.y] * much.y + doll.bones[bones.z] * much.z;
    let r1 = doll.bones[bones.x + 1u] * much.x + doll.bones[bones.y + 1u] * much.y + doll.bones[bones.z + 1u] * much.z;
    let r2 = doll.bones[bones.x + 2u] * much.x + doll.bones[bones.y + 2u] * much.y + doll.bones[bones.z + 2u] * much.z;
    var out: Bent;
    out.ink = u32(in.nrm.w * 127.0 + 0.5);
    out.own = vec2<f32>(f32(b >> 14u) / 1023.0, f32(a >> 18u) / 63.0);
    var pos = in.pos;
    if (i32(doll.inks[out.ink * 4u].w + 0.5) == METER) {
        // One bar of many in a ring: its outer end goes out with its part of the sound.
        let id = floor(out.own.x * 32.0 + 0.5);
        let from_ = pos.xy - doll.face[11].xy;
        let go = (0.15 + level(id * 1.7 + 3.0)) * g.song.z * doll.face[11].w * out.own.y;
        pos = pos + vec3<f32>(normalize(from_) * go, 0.0);
        out.own.y = 0.0;
    }
    let p = vec4<f32>(pos, 1.0);
    out.world = vec3<f32>(dot(r0, p), dot(r1, p), dot(r2, p));
    let n = in.nrm.xyz;
    out.normal = normalize(vec3<f32>(dot(r0.xyz, n), dot(r1.xyz, n), dot(r2.xyz, n)) + vec3<f32>(0.0, 0.0, 1e-6));
    return out;
}

@vertex
fn vs_doll(in: DIn) -> DOut {
    let at = bent(in);
    var out: DOut;
    out.clip = g.vp * vec4<f32>(at.world, 1.0);
    out.world = at.world;
    out.normal = at.normal;
    out.local = in.pos;
    out.own = at.own;
    out.ink = at.ink;
    return out;
}

@vertex
fn vs_doll_dark(in: DIn) -> @builtin(position) vec4<f32> {
    return g.light_vp * vec4<f32>(bent(in).world, 1.0);
}

// The same a little larger and inside out: what shows of it is a line round the figure.
@vertex
fn vs_line(in: DIn) -> DOut {
    let at = bent(in);
    var out: DOut;
    var clip = g.vp * vec4<f32>(at.world, 1.0);
    // Pixels to a metre there: a line is as wide as a pen makes it on a figure that size.
    let fine = g.screen.y * 0.5 / (length(g.up.xyz) * max(clip.w, 0.01));
    let wide = clamp(fine * 0.0032 * doll.face[0].w, 0.7, 2.6 * g.screen.y / 1080.0) * doll.inks[at.ink * 4u + 3u].y;
    let way = (g.vp * vec4<f32>(at.normal, 0.0)).xy * g.screen.xy;
    let off = way / max(length(way), 1e-4) * wide * 2.0 * g.screen.zw;
    clip = vec4<f32>(clip.xy + off * clip.w, clip.z * 0.9992, clip.w);
    out.clip = clip;
    out.world = at.world;
    out.normal = at.normal;
    out.local = in.pos;
    out.own = at.own;
    out.ink = at.ink;
    return out;
}

// It is made of light: it comes and goes in lines, from its feet up. Below 0 where nothing is;
// above, how near the edge of what is.
fn there(in: DOut) -> f32 {
    let gone = doll.face[0].x;
    if (gone <= 0.0) { return 1.0; }
    let row = floor(in.local.y * 90.0);
    let up = in.local.y / 1.8 + (hash1(row) - 0.5) * 0.3 + (grainy(in.clip.xy) - 0.5) * 0.08;
    return (1.0 - gone) * 1.5 - 0.22 - up;
}

@fragment
fn fs_line(in: DOut) -> @location(0) vec4<f32> {
    let far = length(g.eye.xyz - in.world);
    if (far < min(g.eye.w, 0.3) * (0.55 + 0.9 * grainy(in.clip.xy))) { discard; }
    let at = there(in);
    if (at < 0.0) { discard; }
    let k = in.ink * 4u;
    let c = doll.inks[k + 1u].rgb * 0.22 + doll.inks[k].rgb * 0.03;
    return vec4<f32>(fogged(c, in.world), depth_of(in.world));
}

// A stroke from `a` to `b`, `r` wide at one end and at the other.
fn stroke(q: vec2<f32>, a: vec2<f32>, b: vec2<f32>, r: vec2<f32>, px: f32) -> f32 {
    let ab = b - a;
    let k = sat(dot(q - a, ab) / max(dot(ab, ab), 1e-6));
    let d = length(q - a - ab * k) - mix(r.x, r.y, k);
    return 1.0 - smoothstep(-px, px, d);
}

struct Lids {
    top: f32,
    low: f32,
};

// Where the lids are across an eye that is `open`: -1 its inner corner, 1 its outer.
fn lids(x: f32, open: f32, up: f32) -> Lids {
    let slant = doll.face[8].w * x;
    let high = doll.face[7].w;
    let u = min(abs(x + 0.06) / 1.03, 1.0);
    let w = min(abs(x), 1.0);
    let low = -0.62 * high * pow(1.0 - w * w * w, 0.7) + slant + up * 0.36 * high * (1.0 - w * w);
    let top = high * pow(1.0 - pow(u, 2.5), 0.62) + slant;
    return Lids(mix(low * 0.86 - 0.02, top, open), low);
}

// The face: `q` across and up in metres, `px` how much of that a pixel is.
fn drawn(skin: vec3<f32>, shade_: vec3<f32>, q: vec2<f32>, px: f32) -> vec4<f32> {
    let f = doll.face;
    var c = skin;
    var glow = 0.0;
    let side = select(-1.0, 1.0, q.x >= 0.0);
    let ink = f[3].rgb;
    // Cheeks.
    let red = (vec2<f32>(abs(q.x) - 0.045, q.y - f[7].y + 0.031)) / vec2<f32>(0.02, 0.0115);
    c = mix(c, c * f[10].rgb, f[3].w * (1.0 - smoothstep(0.1, 1.0, length(red))));
    // The nose: hardly more than a touch of shade.
    c = mix(c, shade_ * 0.92, 0.85 * stroke(q, vec2<f32>(0.0022, f[8].y + 0.0012), vec2<f32>(0.0004, f[8].y - 0.0022), vec2<f32>(0.0004, 0.0011), px));

    // The eye on this side, in half widths of an eye from its middle; outward is +x.
    let w = f[7].z;
    let e = vec2<f32>(abs(q.x) - f[7].x, q.y - f[7].y) / w;
    let p = px / w;
    if (abs(e.x) < 1.7 && abs(e.y) < 2.4) {
        let open = select(f[4].w, f[4].z, side > 0.0);
        let up = f[6].w;
        let l = lids(e.x, open, up);
        let across = 1.0 - smoothstep(1.0 - p, 1.0 + p, abs(e.x));
        let inside = smoothstep(-p, p, l.top - e.y) * smoothstep(-p, p, e.y - l.low) * across;
        // A crease above the lid.
        let fold = l.top + 0.3 + 0.05 * (1.0 - open);
        c = mix(c, shade_ * 0.8, 0.75 * line(e.y - fold, 0.016, p) * smoothstep(-0.75, -0.3, e.x) * (1.0 - smoothstep(0.55, 0.95, e.x)));
        var eye = mix(vec3<f32>(0.93, 0.93, 0.96), vec3<f32>(0.52, 0.54, 0.7), smoothstep(-0.34, -0.12, e.y - l.top));
        // The iris, lit from below as if it had a lamp in it.
        let at = vec2<f32>(f[4].x * side * 0.3 - 0.03, f[4].y * 0.24 + 0.04);
        let r = vec2<f32>(0.53, 0.66);
        let i = (e - at) / r;
        let d = length(i);
        let ip = p / r.x;
        let k = i.y * 0.5 + 0.5;
        var iris = mix(f[2].rgb, f[1].rgb, smoothstep(0.12, 0.8, k));
        iris = iris + f[2].rgb * 0.55 * (1.0 - smoothstep(0.15, 0.62, length((i - vec2<f32>(0.0, -0.52)) / vec2<f32>(1.15, 0.75))));
        iris = mix(iris, f[2].rgb * 1.5, 0.85 * line(d - 0.6, 0.035, ip) * smoothstep(0.75, 0.2, k));
        iris = mix(iris, f[1].rgb * 0.22, smoothstep(0.84 - ip, 0.9 + ip, d));
        let pupil = length(i / vec2<f32>(0.36, 0.42));
        iris = mix(iris, f[1].rgb * 0.1, 1.0 - smoothstep(1.0 - ip * 2.6, 1.0 + ip * 2.6, pupil));
        eye = mix(eye, iris, 1.0 - smoothstep(1.0 - ip, 1.0 + ip, d));
        // The light in it, on the same side of both.
        let s1 = length((e - at - vec2<f32>(-0.19 * side, 0.27)) / vec2<f32>(0.16, 0.19));
        let s2 = length((e - at - vec2<f32>(0.2 * side, -0.3)) / vec2<f32>(0.085, 0.09));
        let spark = max(1.0 - smoothstep(1.0 - p * 6.0, 1.0 + p * 6.0, s1), 0.85 * (1.0 - smoothstep(1.0 - p * 10.0, 1.0 + p * 10.0, s2)));
        eye = mix(eye, vec3<f32>(1.15), spark);
        c = mix(c, eye, inside);
        // Lashes: heavy above and heavier outward, with a flick; hardly any below.
        let thick = mix(0.075, 0.17, smoothstep(-0.7, 0.75, e.x)) * mix(0.75, 1.0, open);
        let ends = 1.0 - smoothstep(1.0 - p, 1.05 + p, abs(e.x));
        let upper = smoothstep(-p, p, e.y - l.top + 0.045) * smoothstep(-p, p, l.top + thick - e.y) * ends;
        let tip = lids(0.93, open, up).top;
        let flick = stroke(e, vec2<f32>(0.8, tip + 0.13), vec2<f32>(1.34, tip + mix(-0.1, 0.24, open)), vec2<f32>(0.1, 0.005), p);
        let small = stroke(e, vec2<f32>(0.88, tip - 0.02), vec2<f32>(1.2, tip + mix(-0.2, -0.02, open)), vec2<f32>(0.05, 0.004), p);
        let lower = line(e.y - l.low + 0.01, 0.022, p) * smoothstep(-0.15, 0.6, e.x) * (1.0 - smoothstep(0.94, 1.0, e.x));
        c = mix(c, ink, max(max(upper, flick), max(small, lower * 0.8)));
        // Brows, as light or as cross as it feels.
        let raise = select(f[6].y, f[6].x, side > 0.0);
        let arch = 1.42 + raise * 0.34 + 0.14 * (1.0 - e.x * e.x) + f[6].z * 0.3 * e.x;
        let brow = 0.085 * smoothstep(1.12, -0.5, e.x) + 0.012;
        c = mix(c, ink, 0.92 * smoothstep(-p, p, brow - abs(e.y - arch)) * smoothstep(-0.86 - p, -0.82 + p, e.x) * (1.0 - smoothstep(1.04 - p, 1.1 + p, e.x)));
    }

    // The mouth.
    let m = vec2<f32>(q.x, q.y - f[8].x);
    let half = mix(0.0085, 0.0225, f[5].y) * mix(1.0, 0.62, f[5].z);
    let u = m.x / half;
    let v = min(abs(u), 1.0);
    let smile = f[5].w;
    let bow = smile * 0.0042 * (v * v - 0.55);
    let gape = f[5].x * mix(0.021, 0.0235, f[5].z);
    if (abs(m.x) < 0.04 && abs(m.y) < 0.04) {
        let round = mix(pow(1.0 - v * v, 0.5), pow(1.0 - v * v * v, 0.62), 1.0 - f[5].z);
        let top = bow + gape * mix(0.12, 0.42, f[5].z) * round;
        let low = bow - gape * mix(0.92, 0.62, f[5].z) * round;
        let within = 1.0 - smoothstep(half - px, half + px, abs(m.x));
        let hole = smoothstep(-px, px, top - m.y) * smoothstep(-px, px, m.y - low) * within * smoothstep(0.0006, 0.002, gape);
        var inner = vec3<f32>(0.2, 0.018, 0.035);
        let tongue = length((m - vec2<f32>(0.0, low + gape * 0.02)) / vec2<f32>(half * 0.68, gape * 0.42 + 1e-4));
        inner = mix(inner, vec3<f32>(0.68, 0.17, 0.19), 1.0 - smoothstep(0.92, 1.05, tongue));
        // Teeth, where it is open enough to show any.
        let teeth = smoothstep(-px, px, m.y - (top - gape * 0.24)) * (1.0 - smoothstep(0.8, 0.86, v)) * smoothstep(0.007, 0.011, gape) * (1.0 - f[5].z);
        inner = mix(inner, vec3<f32>(0.9, 0.88, 0.88), teeth);
        c = mix(c, inner, hole);
        let edge = max(line(m.y - top, 0.00062, px), line(m.y - low, 0.00062, px)) * within;
        let shut = line(m.y - bow, 0.00085 * (1.0 - 0.6 * v), px) * within * (1.0 - smoothstep(0.0006, 0.002, gape));
        let corner = 1.0 - smoothstep(-px, px, length(vec2<f32>(abs(m.x) - half, m.y - smile * 0.0042 * 0.45)) - 0.0008);
        c = mix(c, ink * 0.6 + vec3<f32>(0.1, 0.01, 0.015), max(max(edge, shut), corner));
        // The lip below.
        c = mix(c, shade_ * 0.95, 0.5 * line(m.y - low + 0.0052, 0.0007, px) * (1.0 - smoothstep(0.3, 0.55, abs(m.x) / 0.0125)));
    }

    // What is painted on a cheek.
    let kind = f[8].z;
    if (kind > 0.5) {
        let b = q - vec2<f32>(0.0405, f[7].y - 0.037);
        var on = 0.0;
        if (kind < 1.5) {
            // Three small bars of a meter.
            on = stroke(b, vec2<f32>(-0.0078, -0.0026), vec2<f32>(-0.0078, 0.0004), vec2<f32>(0.0014), px);
            on = max(on, stroke(b, vec2<f32>(0.0, -0.0026), vec2<f32>(0.0, 0.0052), vec2<f32>(0.0014), px));
            on = max(on, stroke(b, vec2<f32>(0.0078, -0.0026), vec2<f32>(0.0078, 0.0024), vec2<f32>(0.0014), px));
        } else {
            // A spark's crooked path under each eye.
            let z = vec2<f32>(abs(q.x) - 0.0415, b.y);
            on = stroke(z, vec2<f32>(-0.007, 0.0028), vec2<f32>(0.0008, 0.0012), vec2<f32>(0.0006, 0.0013), px);
            on = max(on, stroke(z, vec2<f32>(0.0008, 0.0012), vec2<f32>(-0.0008, -0.0022), vec2<f32>(0.0013), px));
            on = max(on, stroke(z, vec2<f32>(-0.0008, -0.0022), vec2<f32>(0.0085, -0.0042), vec2<f32>(0.0013, 0.0004), px));
        }
        c = mix(c, f[9].rgb, on);
        glow = on * f[9].w;
    }
    return vec4<f32>(c, glow);
}

@fragment
fn fs_doll(in: DOut) -> @location(0) vec4<f32> {
    let pix = in.clip.xy;
    let to_eye = g.eye.xyz - in.world;
    let far = length(to_eye);
    let v = to_eye / max(far, 1e-4);
    let local_x = dpdx(in.local);
    let local_y = dpdy(in.local);
    let along = abs(dpdx(in.own.x)) + abs(dpdy(in.own.x));
    if (far < min(g.eye.w, 0.3) * (0.55 + 0.9 * grainy(pix))) { discard; }
    let at = there(in);
    if (at < 0.0) { discard; }
    let k = in.ink * 4u;
    let paint = doll.inks[k];
    let dark = doll.inks[k + 1u];
    let tip = doll.inks[k + 2u];
    let how = doll.inks[k + 3u];
    let sort = i32(paint.w + 0.5);
    let t = in.own.x;
    let deep = in.own.y;
    var n = normalize(in.normal);
    if (dot(n, v) < 0.0) { n = -n; }

    // Its two colours, how far along it is.
    var turn = 0.0;
    if (how.z < 0.5) {
        turn = smoothstep(tip.w, tip.w + max(how.w, 0.004), t);
    } else if (how.z < 1.5) {
        // Bars across it, wider toward its end.
        let s = t * how.w;
        let wide = 0.16 + 0.3 * sat((t - tip.w) / max(1.0 - tip.w, 0.01));
        let px = along * how.w;
        turn = step(tip.w, t) * (1.0 - smoothstep(wide - px, wide + px, abs(fract(s) - 0.5)));
    }
    var base = mix(paint.rgb, tip.rgb, turn);
    var low = mix(dark.rgb, tip.rgb * dark.rgb / max(paint.rgb, vec3<f32>(0.02)), turn);
    // A line where one lock or fold goes under the next, to be seen in the shade as well.
    low = low * (1.0 - 0.34 * smoothstep(0.34, 0.5, deep));
    var glow = dark.w * select(turn, 1.0, sort == LAMP || sort == METER);

    // Seen as the stage lights it, but never from behind the one who is looked at.
    let l = normalize(g.light.xyz + v * 0.6 + vec3<f32>(0.0, 0.3, 0.0));
    let facing = dot(n, l);
    var line_ = 0.12;
    if (sort == FACE) { line_ = 0.0; }
    let lit = smoothstep(line_ - 0.035, line_ + 0.035, facing - deep * 0.95);
    if (sort == FACE && in.local.z > 0.0) {
        let q = in.local.xy;
        let px = max(length(vec2<f32>(local_x.x, local_y.x)), length(vec2<f32>(local_x.y, local_y.y))) * 0.6 + 1e-6;
        let seen = drawn(base, low, q, px);
        // What is drawn on it keeps most of its colour in the shade.
        let own = dot(abs(seen.rgb - base), vec3<f32>(1.0));
        // Hair over the brow throws its shadow.
        let brow = doll.face[10].w + 0.004 * sin(q.x * 190.0) - 0.0026 * sin(q.x * 73.0 + 1.0);
        let under = smoothstep(brow - 0.0012, brow + 0.0012, q.y);
        let keep = sat(own * 4.0);
        low = mix(low, seen.rgb * mix(vec3<f32>(1.0), low / max(base, vec3<f32>(0.02)), 0.6), keep);
        base = mix(seen.rgb, low, under * (1.0 - keep * 0.4));
        glow = seen.w;
        base = mix(base, doll.face[9].rgb, sat(seen.w));
    }
    var c = mix(low, base, lit);
    // The stage's colours in it: the key light's where it is lit, the room's where it is not.
    let key = g.key.rgb / max(dot(g.key.rgb, vec3<f32>(0.3, 0.5, 0.2)), 0.02);
    let room_ = (g.high.rgb + g.low.rgb + g.rim.rgb * 0.3);
    let air = room_ / max(dot(room_, vec3<f32>(0.3, 0.5, 0.2)), 0.02);
    let tint = doll.face[0].y;
    c = c * mix(vec3<f32>(1.0), mix(min(air, vec3<f32>(2.0)), min(key, vec3<f32>(1.6)), lit), tint * mix(0.75, 0.4, lit));
    let nv = sat(dot(n, v));
    if (sort == HAIR) {
        // A band of light round the crown, broken by the locks.
        let h = normalize(v + vec3<f32>(0.0, 0.62, 0.0) + l * 0.25);
        let band = smoothstep(0.955, 0.972, dot(n, h)) * smoothstep(0.02, 0.1, t) * (1.0 - smoothstep(0.62, 0.8, t));
        c = c + (vec3<f32>(1.0) - c) * band * how.x * (0.35 + 0.65 * lit);
    } else if (how.x > 0.0) {
        let h = normalize(l + v);
        let shine = smoothstep(0.965, 0.982, dot(n, h)) + 0.3 * smoothstep(0.5, 0.56, dot(reflect(-v, n), normalize(vec3<f32>(-l.x, 0.6, l.z))));
        c = c + (vec3<f32>(1.0) - min(c, vec3<f32>(1.0))) * min(shine, 1.0) * how.x;
    }
    if (sort != LAMP && sort != METER) {
        // The light behind it catches its edge on one side.
        let back = normalize(vec3<f32>(-l.x, 0.28, -l.z));
        let edge = smoothstep(0.52, 0.62, (1.0 - nv) * (0.62 + 0.55 * dot(n, back)) * select(1.0, 0.82, sort == FACE));
        c = c + g.rim.rgb / max(max(g.rim.r, max(g.rim.g, g.rim.b)), 0.05) * edge * doll.face[0].z * (0.35 + 0.65 * base);
    }
    c = c + base * glow * (1.0 + 0.35 * (g.beat.z - 0.35) * g.song.z);
    // What is just coming to be is still all light.
    c = mix(c, doll.face[9].rgb * 3.2, (1.0 - smoothstep(0.0, 0.09, at)) * step(0.0001, doll.face[0].x));
    return vec4<f32>(fogged(c, in.world), depth_of(in.world));
}

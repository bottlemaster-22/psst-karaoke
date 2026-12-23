// From the 3D stage's picture to the screen: light spilling over, a lens that focuses, the
// smear of a fast camera, and the film it is shot on.

struct Post {
    prev: mat4x4<f32>,    // the view a shutter's time ago
    eye: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    fwd: vec4<f32>,
    size: vec4<f32>,      // the picture's size, the screen's size
    bloom: vec4<f32>,     // from how bright on light spills, how much, how warm, a punch outward
    lens: vec4<f32>,      // where it is in focus, how wide it is open, the most it blurs, the smear
    grade: vec4<f32>,     // exposure, contrast, saturation, how dark the corners go
    shade: vec4<f32>,     // the corners' colour, and the grain
    flash: vec4<f32>,     // a colour over everything, and how much of it
    broken: vec4<f32>,    // colours coming apart, the picture torn, bars top and bottom, grain size
    wipe: vec4<f32>,      // a wipe across: kind, how far, its angle, a number of its own
    wipe_a: vec4<f32>,
    wipe_b: vec4<f32>,
    misc: vec4<f32>,      // the time, whether the screen encodes sRGB by itself, how far one still has taken over
    stock: vec4<f32>,     // how open the blacks stay, a screen of dots, the lines of a tape, how warm
};

@group(0) @binding(0) var<uniform> o: Post;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var src: texture_2d<f32>;
@group(0) @binding(3) var glow_tex: texture_2d<f32>;
@group(0) @binding(4) var lens_tex: texture_2d<f32>;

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

fn sat(x: f32) -> f32 { return clamp(x, 0.0, 1.0); }

fn hash2(p: vec2<f32>) -> f32 {
    let q = fract(vec3<f32>(p.xyx) * 0.1031);
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}

fn grainy(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(p), vec2<f32>(0.06711056, 0.00583715))));
}

// The golden angle: a direction turned by it again and again never comes back.
const GOLDEN: vec2<f32> = vec2<f32>(-0.7373688, 0.6754903);
fn onward(d: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(d.x * GOLDEN.x - d.y * GOLDEN.y, d.x * GOLDEN.y + d.y * GOLDEN.x);
}

// The mirror picture, spread out for floors that are not quite smooth.
@fragment
fn fs_soft(in: Full) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(src));
    var c = vec4<f32>(0.0);
    var d = vec2<f32>(9.0, 0.0);
    for (var i = 0; i < 13; i = i + 1) {
        c = c + textureSampleLevel(src, smp, in.uv + d * vec2<f32>(1.0, 1.6) * sqrt((f32(i) + 0.5) / 13.0) * px, 0.0);
        d = onward(d);
    }
    return c / 13.0;
}

// The first step down for the glow: only what is brighter than white, or nearly.
@fragment
fn fs_bright(in: Full) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(src));
    var c = vec3<f32>(0.0);
    var w = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        let off = vec2<f32>(f32(i & 1) * 2.0 - 1.0, f32(i >> 1u) * 2.0 - 1.0);
        let s = textureSampleLevel(src, smp, in.uv + off * px, 0.0).rgb;
        // A single wild pixel must not flicker as a whole blot.
        let k = 1.0 / (1.0 + max(s.r, max(s.g, s.b)));
        c = c + s * k;
        w = w + k;
    }
    c = c / w;
    let top = max(c.r, max(c.g, c.b));
    let over = max(top - o.bloom.x, 0.0);
    return vec4<f32>(min(c * over / max(top, 1e-4), vec3<f32>(12.0)), 1.0);
}

@fragment
fn fs_down(in: Full) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(src));
    var c = textureSampleLevel(src, smp, in.uv, 0.0).rgb * 4.0;
    c = c + textureSampleLevel(src, smp, in.uv + vec2<f32>(-px.x, -px.y), 0.0).rgb;
    c = c + textureSampleLevel(src, smp, in.uv + vec2<f32>(px.x, -px.y), 0.0).rgb;
    c = c + textureSampleLevel(src, smp, in.uv + vec2<f32>(-px.x, px.y), 0.0).rgb;
    c = c + textureSampleLevel(src, smp, in.uv + vec2<f32>(px.x, px.y), 0.0).rgb;
    return vec4<f32>(c / 8.0, 1.0);
}

@fragment
fn fs_up(in: Full) -> @location(0) vec4<f32> {
    let px = 0.5 / vec2<f32>(textureDimensions(src));
    var c = textureSampleLevel(src, smp, in.uv + vec2<f32>(-px.x * 2.0, 0.0), 0.0).rgb;
    c = c + textureSampleLevel(src, smp, in.uv + vec2<f32>(px.x * 2.0, 0.0), 0.0).rgb;
    c = c + textureSampleLevel(src, smp, in.uv + vec2<f32>(0.0, -px.y * 2.0), 0.0).rgb;
    c = c + textureSampleLevel(src, smp, in.uv + vec2<f32>(0.0, px.y * 2.0), 0.0).rgb;
    c = c + textureSampleLevel(src, smp, in.uv + vec2<f32>(-px.x, px.y), 0.0).rgb * 2.0;
    c = c + textureSampleLevel(src, smp, in.uv + vec2<f32>(px.x, px.y), 0.0).rgb * 2.0;
    c = c + textureSampleLevel(src, smp, in.uv + vec2<f32>(px.x, -px.y), 0.0).rgb * 2.0;
    c = c + textureSampleLevel(src, smp, in.uv + vec2<f32>(-px.x, -px.y), 0.0).rgb * 2.0;
    return vec4<f32>(c / 12.0, 1.0);
}

// How far out of focus something `depth` away is, 0..1 of the most the lens blurs.
// Farther off than anything is: not in the scene but printed on the picture, whatever the
// lens and the camera do. It holds for the edge of a letter as well, where samples are mixed.
const PRINT: f32 = 450.0;

fn blur_of(depth: f32) -> f32 {
    if (depth > PRINT) { return 0.0; }
    return sat(abs(1.0 / o.lens.x - 1.0 / max(depth, 0.05)) * o.lens.y);
}

@fragment
fn fs_lens(in: Full) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(src));
    let mid = textureSampleLevel(src, smp, in.uv, 0.0);
    let own = blur_of(mid.a);
    let turn = grainy(in.clip.xy) * 6.2831853;
    var d = vec2<f32>(cos(turn), sin(turn)) * o.lens.z;
    var c = mid.rgb;
    var n = 1.0;
    var spread = own;
    for (var i = 0; i < 26; i = i + 1) {
        let k = sqrt((f32(i) + 0.5) / 26.0);
        let s = textureSampleLevel(src, smp, in.uv + d * k * px, 0.0);
        d = onward(d);
        var b = blur_of(s.a);
        // What lies behind does not spill over what is sharp in front of it.
        if (s.a > mid.a) { b = min(b, own * 2.0); }
        let m = smoothstep(k - 0.08, k + 0.08, b);
        c = c + mix(c / n, min(s.rgb, vec3<f32>(8.0)), m);
        n = n + 1.0;
        spread = max(spread, b * m);
    }
    return vec4<f32>(c / n, spread);
}

// Bright light rolls off toward white instead of clipping; everything below stays as it was.
fn film(c: vec3<f32>) -> vec3<f32> {
    let knee = 0.78;
    let m = max(c.r, max(c.g, c.b));
    if (m <= knee) {
        return c;
    }
    // All of it comes down together, so that a red light stays red; only what is far beyond
    // the screen goes pale.
    let top = knee + (1.0 - knee) * (1.0 - exp(-(m - knee) / (1.0 - knee)));
    return mix(c * (top / m), vec3<f32>(top), clamp((m - 2.2) / 9.0, 0.0, 0.55));
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(1.055 * pow(x, vec3<f32>(1.0 / 2.4)) - 0.055, x * 12.92, x <= vec3<f32>(0.0031308));
}

fn decode(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(pow((x + 0.055) / 1.055, vec3<f32>(2.4)), x / 12.92, x <= vec3<f32>(0.04045));
}

@fragment
fn fs_final(in: Full) -> @location(0) vec4<f32> {
    var uv = in.uv;
    let pix = in.clip.xy;
    let t = o.misc.x;
    // Torn into bands that jump sideways.
    if (o.broken.y > 0.001) {
        let tick = floor(t * 30.0);
        let band = floor(uv.y * mix(7.0, 26.0, hash2(vec2<f32>(tick, 3.0))));
        let h = hash2(vec2<f32>(band, tick));
        uv.x = uv.x + (h - 0.5) * step(0.55, hash2(vec2<f32>(band + 9.0, tick))) * o.broken.y * 0.22;
    }
    let first = textureSampleLevel(src, smp, uv, 0.0);
    var c = first.rgb;
    // Where this pixel was a shutter's time ago: a fast camera smears.
    var way = vec2<f32>(0.0);
    if (o.lens.w > 0.0) {
        let q = uv * 2.0 - 1.0;
        let ray = o.fwd.xyz + o.right.xyz * q.x - o.up.xyz * q.y;
        let was = o.prev * vec4<f32>(o.eye.xyz + ray * min(first.a, 400.0), 1.0);
        let before = was.xy / max(was.w, 0.05) * vec2<f32>(0.5, -0.5) + 0.5;
        way = (uv - before) * o.lens.w;
    }
    way = (way + (uv - 0.5) * o.bloom.w) * step(first.a, PRINT);
    let aspect = o.size.x / max(o.size.y, 1.0);
    let len = length(way * vec2<f32>(aspect, 1.0));
    way = way * min(1.0, 0.16 / max(len, 1e-5));
    let smeared = len > 1.5 / max(o.size.y, 1.0);
    if (smeared) {
        let j = grainy(pix) - 0.5;
        var all = vec4<f32>(0.0);
        for (var i = 0; i < 9; i = i + 1) {
            let k = (f32(i) + 0.5 + j) / 9.0 - 0.5;
            let s = textureSampleLevel(src, smp, uv + way * k, 0.0);
            all = all + vec4<f32>(s.rgb, 1.0) * step(s.a, PRINT);
        }
        c = select(first.rgb, all.rgb / max(all.a, 1.0), all.a > 0.5);
    }
    if (o.broken.x > 0.0 && !smeared) {
        // Colours part toward the corners.
        let d = (uv - 0.5) * o.broken.x;
        c = vec3<f32>(
            mix(c.r, textureSampleLevel(src, smp, uv + d, 0.0).r, 1.0),
            c.g,
            mix(c.b, textureSampleLevel(src, smp, uv - d, 0.0).b, 1.0));
    }
    if (!smeared && o.size.x < o.size.z * 0.97) {
        // Drawn smaller than the screen: edges get back some of what scaling up takes.
        let px = 1.0 / o.size.xy;
        let a = textureSampleLevel(src, smp, uv + vec2<f32>(px.x, 0.0), 0.0).rgb;
        let b = textureSampleLevel(src, smp, uv - vec2<f32>(px.x, 0.0), 0.0).rgb;
        let d = textureSampleLevel(src, smp, uv + vec2<f32>(0.0, px.y), 0.0).rgb;
        let e = textureSampleLevel(src, smp, uv - vec2<f32>(0.0, px.y), 0.0).rgb;
        let k = sat((o.size.z / o.size.x - 1.0) * 1.6) * 0.9;
        let low = min(c, min(min(a, b), min(d, e)));
        let high = max(c, max(max(a, b), max(d, e)));
        c = clamp(c + (c - (a + b + d + e) * 0.25) * k, low, high);
    }
    if (o.lens.y > 0.0 && !smeared) {
        let soft = textureSampleLevel(lens_tex, smp, uv, 0.0);
        c = mix(c, soft.rgb, smoothstep(0.06, 0.22, max(blur_of(first.a), soft.a)));
    }
    let glow = textureSampleLevel(glow_tex, smp, uv, 0.0).rgb;
    c = c + glow * o.bloom.y * mix(vec3<f32>(1.0), vec3<f32>(1.25, 0.95, 0.75), o.bloom.z);

    c = c * o.grade.x;
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = max(mix(vec3<f32>(l), c, o.grade.z), vec3<f32>(0.0));
    c = film(c);
    // The corners fall away.
    let e = (in.uv - 0.5) * vec2<f32>(mix(1.0, aspect, 0.35), 1.0);
    c = mix(c, c * o.shade.rgb, sat(smoothstep(0.24, 0.95, length(e) * 1.35) * o.grade.w));
    // From here on as the eye sees it.
    var s = encode(c);
    s = sat3((s - 0.5) * o.grade.y + 0.5);
    s = stocked(s, pix, in.uv, t);
    s = mix(s, o.flash.rgb, o.flash.a);
    s = wiped(s, in.uv, aspect);
    // Bars.
    let bar = o.broken.z;
    if (bar > 0.0) {
        let edge = min(in.uv.y, 1.0 - in.uv.y);
        s = s * smoothstep(bar - 0.0006, bar + 0.0006, edge);
    }
    let cell = floor(pix / max(o.broken.w, 1.0));
    let g = hash2(cell + fract(floor(t * 24.0) * 0.618) * 311.0) + hash2(cell + fract(floor(t * 24.0) * 0.381) * 173.0 + 57.0) - 1.0;
    let sl = dot(s, vec3<f32>(0.3, 0.59, 0.11));
    s = s + g * o.shade.w * mix(0.55, 1.0, 4.0 * sl * (1.0 - sl)) + (grainy(pix) - 0.5) / 255.0;
    s = sat3(s);
    if (o.misc.y > 0.5) { return vec4<f32>(decode(s), 1.0); }
    return vec4<f32>(s, 1.0);
}

fn sat3(c: vec3<f32>) -> vec3<f32> { return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)); }

// One finished picture giving way to the next.
@fragment
fn fs_over(in: Full) -> @location(0) vec4<f32> {
    let now = textureSampleLevel(src, smp, in.uv, 0.0).rgb;
    let before = textureSampleLevel(glow_tex, smp, in.uv, 0.0).rgb;
    return vec4<f32>(mix(before, now, o.misc.z), 1.0);
}

// What the picture is printed on: film that has faded, a cheap print's dots, a tape's lines.
fn stocked(c: vec3<f32>, pix: vec2<f32>, uv: vec2<f32>, t: f32) -> vec3<f32> {
    let k = o.stock;
    var s = c * (vec3<f32>(1.0) + k.w * vec3<f32>(0.06, 0.008, -0.1));
    // Dots a few pixels apart whatever the screen, in the tones between light and dark.
    let pitch = 4.4429 / max(o.size.w / 210.0, 3.6);
    let screen = 0.5 + 0.25 * (cos((pix.x + pix.y) * pitch) + cos((pix.x - pix.y) * pitch));
    let l = dot(s, vec3<f32>(0.3, 0.59, 0.11));
    let paper = 1.0 - smoothstep(-0.2, 0.2, screen - l);
    s = s + s * (paper - l) * k.y;
    // Lines, and a paler band that wanders up.
    let row = 0.5 + 0.5 * cos(pix.y * 6.28319 / max(o.size.w / 270.0, 3.0));
    let roll = fract(uv.y * 0.8 + t * 0.06);
    s = s * (1.0 - k.z * row * 0.2) + k.z * 0.05 * smoothstep(0.0, 0.05, roll) * (1.0 - smoothstep(0.05, 0.14, roll));
    return s * (1.0 - k.x) + k.x * vec3<f32>(1.0 + 0.25 * k.w, 0.96, 1.0 - 0.35 * k.w);
}

// Flat colour crossing the picture: it covers it at 0.5 and has left it again at 1.
fn wiped(c: vec3<f32>, uv: vec2<f32>, aspect: f32) -> vec3<f32> {
    let kind = i32(o.wipe.x + 0.5);
    if (kind == 0) { return c; }
    let k = o.wipe.y;
    let q = (uv - 0.5) * vec2<f32>(aspect, 1.0);
    let dir = vec2<f32>(cos(o.wipe.z), sin(o.wipe.z));
    let reach = 0.5 * (abs(dir.x) * aspect + abs(dir.y));
    let along = dot(q, dir) / reach * 0.5 + 0.5;
    let across = dot(q, vec2<f32>(-dir.y, dir.x));
    var out = c;
    if (kind == 1) {
        // Two sheets of colour, one chasing the other.
        let a = step(along, k * 2.6) * step(k * 2.6 - 1.3, along);
        let b = step(along, k * 2.6 - 0.16) * step(k * 2.6 - 1.14, along);
        out = mix(out, o.wipe_a.rgb, a);
        out = mix(out, o.wipe_b.rgb, b);
    } else if (kind == 2) {
        // Slats, each a moment after the last.
        let n = floor((across / reach * 0.5 + 0.5) * 7.0);
        let late = hash2(vec2<f32>(n, o.wipe.w)) * 0.28;
        let head = (k - late * 0.5) * 2.7;
        let a = step(along, head) * step(head - 1.3, along);
        out = mix(out, mix(o.wipe_a.rgb, o.wipe_b.rgb, step(0.5, fract(n * 0.5))), a);
    } else if (kind == 3) {
        // An iris closing to a point and opening on what is next.
        let r = length(q) / (0.5 * length(vec2<f32>(aspect, 1.0)));
        let open = pow(abs(k * 2.0 - 1.0), 1.5) * 1.08;
        out = mix(out, o.wipe_a.rgb, step(open, r));
        out = mix(out, o.wipe_b.rgb, step(open, r) * step(r, open + 0.03 * sin(k * 3.14159)));
    } else {
        // Blocks of colour filling up and clearing.
        let cell = floor(vec2<f32>(uv.x * 9.0 * aspect / 1.7, uv.y * 9.0));
        let h = hash2(cell + o.wipe.w) * 0.55 + along * 0.4;
        let up = step(h, k * 2.1) * step(k * 2.1 - 1.05, h);
        out = mix(out, mix(o.wipe_a.rgb, o.wipe_b.rgb, step(0.62, hash2(cell + 7.0))), up);
    }
    return out;
}

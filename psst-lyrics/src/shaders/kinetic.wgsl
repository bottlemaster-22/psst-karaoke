// Dynamic Lyrics: every visible thing is one instanced quad. The kind picks what the quad
// draws: a rounded rect, a glyph from the distance-field atlas, the cover with duotone or
// halftone, a starburst, a ring, grain, a vignette or a gradient.

struct Globals {
    // width, height, 1/width, 1/height
    screen: vec4<f32>,
    // time, sRGB target, atlas size, unused
    misc: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var cover: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;

struct Inst {
    @location(0) center: vec2<f32>,
    @location(1) size: vec2<f32>,
    // rotation (radians), skew x, kind, pixels per atlas texel
    @location(2) xform: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) color2: vec4<f32>,
    @location(5) uv: vec4<f32>,
    @location(6) params: vec4<f32>,
};

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) kind: f32,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) color2: vec4<f32>,
    @location(5) @interpolate(flat) params: vec4<f32>,
    @location(6) @interpolate(flat) size: vec2<f32>,
    @location(7) @interpolate(flat) texel: f32,
};

const RECT: f32 = 0.0;
const GLYPH: f32 = 1.0;
const COVER: f32 = 2.0;
const STAR: f32 = 3.0;
const RING: f32 = 4.0;
const GRAIN: f32 = 5.0;
const VIGNETTE: f32 = 6.0;
const GRADIENT: f32 = 7.0;

@vertex
fn vs(@builtin(vertex_index) vi: u32, inst: Inst) -> VOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, -0.5), vec2<f32>(-0.5, 0.5),
        vec2<f32>(0.5, -0.5), vec2<f32>(0.5, 0.5), vec2<f32>(-0.5, 0.5),
    );
    let c = corners[vi];
    var p = c * inst.size;
    p.x = p.x + p.y * inst.xform.y;
    let r = inst.xform.x;
    let cs = cos(r);
    let sn = sin(r);
    let q = vec2<f32>(p.x * cs - p.y * sn, p.x * sn + p.y * cs) + inst.center;
    var out: VOut;
    out.pos = vec4<f32>(q.x * g.screen.z * 2.0 - 1.0, 1.0 - q.y * g.screen.w * 2.0, 0.0, 1.0);
    out.local = c * inst.size;
    out.uv = mix(inst.uv.xy, inst.uv.zw, c + vec2<f32>(0.5, 0.5));
    out.kind = inst.xform.z;
    out.color = inst.color;
    out.color2 = inst.color2;
    out.params = inst.params;
    out.size = inst.size;
    out.texel = inst.xform.w;
    return out;
}

fn sd_round_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn hash(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453);
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

// Premultiplied output, in the target's encoding.
fn finish(rgb: vec3<f32>, a: f32) -> vec4<f32> {
    var c = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    if (g.misc.y > 0.5) {
        c = pow(c, vec3<f32>(2.2));
    }
    let alpha = clamp(a, 0.0, 1.0);
    return vec4<f32>(c * alpha, alpha);
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    let kind = in.kind;
    if (kind == RECT) {
        let half = in.size * 0.5;
        let d = sd_round_box(in.local, half, min(in.params.x, min(half.x, half.y)));
        var a: f32;
        if (in.params.y > 0.0) {
            a = 1.0 - smoothstep(in.params.y * 0.5 - 0.5, in.params.y * 0.5 + 0.5, abs(d + in.params.y * 0.5));
        } else {
            a = clamp(0.5 - d, 0.0, 1.0);
        }
        return finish(in.color.rgb, in.color.a * a);
    }
    if (kind == GLYPH) {
        let s = textureSampleLevel(atlas, samp, in.uv, 0.0);
        // Distance to the outline in screen pixels: positive inside.
        let d = (s.g - 0.5) * 2.0 * in.params.x * in.texel;
        let soft = 0.5 + in.params.w;
        let fill = smoothstep(-soft, soft, d);
        var rgb = in.color.rgb;
        var a = fill * in.color.a;
        if (in.params.y > 0.0) {
            // Hollow: a stroke of params.y pixels on the outline.
            let w = in.params.y * 0.5;
            a = (1.0 - smoothstep(w - 0.6, w + 0.6, abs(d + w * 0.4))) * in.color.a;
        }
        if (in.params.z > 0.0) {
            let halo = clamp(s.b * in.params.z, 0.0, 1.0) * in.color2.a;
            let total = a + halo * (1.0 - a);
            rgb = (rgb * a + in.color2.rgb * halo * (1.0 - a)) / max(total, 1e-4);
            a = total;
        }
        return finish(rgb, a);
    }
    if (kind == COVER) {
        var c = textureSampleLevel(cover, samp, in.uv, in.params.w).rgb;
        let l = luma(c);
        let duo = mix(in.color.rgb, in.color2.rgb, smoothstep(0.05, 0.95, l));
        c = mix(c, duo, in.params.x);
        if (in.params.y > 0.0) {
            // Halftone: dots on a rotated grid, bigger where darker.
            let cell = max(in.params.z, 2.0);
            let ang = 0.785398;
            let p = in.pos.xy;
            let rp = vec2<f32>(p.x * cos(ang) - p.y * sin(ang), p.x * sin(ang) + p.y * cos(ang));
            let f = fract(rp / cell) - vec2<f32>(0.5, 0.5);
            let radius = sqrt(clamp(1.0 - l, 0.0, 1.0)) * 0.62;
            let dist = length(f) - radius;
            let dot_a = clamp(0.5 - dist * cell, 0.0, 1.0);
            let ht = mix(in.color2.rgb, in.color.rgb, dot_a);
            c = mix(c, ht, in.params.y);
        }
        return finish(c * in.color.a, in.color2.a);
    }
    if (kind == STAR) {
        let p = in.local;
        let r = length(p);
        let n = max(in.params.x, 3.0);
        let ang = atan2(p.y, p.x);
        let k = fract(ang * n / 6.2831853);
        let tri = abs(k - 0.5) * 2.0;
        let outer = in.size.x * 0.5;
        let edge = mix(outer * in.params.y, outer, tri);
        let d = r - edge;
        var a = clamp(0.5 - d * 0.75, 0.0, 1.0);
        var rgb = in.color.rgb;
        if (in.params.z > 0.0) {
            let stroke = 1.0 - smoothstep(in.params.z - 0.7, in.params.z + 0.7, abs(d + in.params.z));
            rgb = mix(rgb, in.color2.rgb, stroke * in.color2.a);
        }
        return finish(rgb, a * in.color.a);
    }
    if (kind == RING) {
        let d = length(in.local) - in.size.x * 0.5;
        var a: f32;
        if (in.params.x > 0.0) {
            a = 1.0 - smoothstep(in.params.x * 0.5 - 0.6, in.params.x * 0.5 + 0.6, abs(d + in.params.x * 0.5));
        } else {
            a = clamp(0.5 - d, 0.0, 1.0);
        }
        return finish(in.color.rgb, a * in.color.a);
    }
    if (kind == GRAIN) {
        let cell = floor(in.pos.xy / max(in.params.y, 1.0));
        let n = hash(cell + vec2<f32>(fract(g.misc.x * 7.13) * 91.0, fract(g.misc.x * 3.7) * 57.0)) - 0.5;
        let rgb = select(vec3<f32>(0.0), vec3<f32>(1.0), n > 0.0);
        return finish(rgb, abs(n) * in.params.x);
    }
    if (kind == VIGNETTE) {
        let uv = in.local / in.size;
        let d = length(uv * vec2<f32>(1.0, in.size.y / in.size.x)) * 1.6;
        let a = smoothstep(in.params.y, 1.15, d) * in.params.x;
        return finish(in.color.rgb, a);
    }
    if (kind == GRADIENT) {
        let t = clamp(in.local.y / in.size.y + 0.5, 0.0, 1.0);
        let c = mix(in.color, in.color2, t);
        return finish(c.rgb, c.a);
    }
    return vec4<f32>(0.0);
}

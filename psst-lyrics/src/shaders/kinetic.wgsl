// Dynamic Lyrics: every visible thing is one instanced quad, and its paint picks what it draws.
// Backdrops, patterns and effects are worked out here from a few numbers, so a frame costs the
// CPU only the list of quads.

struct Globals {
    // width, height, 1/width, 1/height
    screen: vec4<f32>,
    // time, sRGB target, atlas size, unused
    misc: vec4<f32>,
    // The grade over everything: the vignette's colour and strength...
    vignette: vec4<f32>,
    // ...and grain strength, grain cell, where the vignette starts, unused.
    grain: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var pictures: texture_2d_array<f32>;
@group(0) @binding(3) var samp: sampler;

struct Inst {
    @location(0) center: vec2<f32>,
    @location(1) size: vec2<f32>,
    // rotation (radians), skew x, paint, pixels per atlas texel
    @location(2) xform: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) color2: vec4<f32>,
    @location(5) uv: vec4<f32>,
    @location(6) params: vec4<f32>,
    @location(7) fx: vec4<f32>,
};

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) paint: u32,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) color2: vec4<f32>,
    @location(5) @interpolate(flat) params: vec4<f32>,
    @location(6) @interpolate(flat) size: vec2<f32>,
    @location(7) @interpolate(flat) texel: f32,
    @location(8) @interpolate(flat) fx: vec4<f32>,
    @location(9) @interpolate(flat) rect: vec4<f32>,
};

const TAU: f32 = 6.2831853;
// The reach of the fine distance in the atlas's alpha channel, in texels (sdf::FINE).
const FINE: f32 = 4.0;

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
    out.paint = u32(inst.xform.z + 0.5);
    out.color = inst.color;
    out.color2 = inst.color2;
    out.params = inst.params;
    out.size = inst.size;
    out.texel = inst.xform.w;
    out.fx = inst.fx;
    out.rect = inst.uv;
    return out;
}

fn sd_round_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn hash(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 = p3 + dot(p3, p3.yzx + vec3<f32>(33.33));
    return fract((p3.x + p3.y) * p3.z);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let a = hash(i);
    let b = hash(i + vec2<f32>(1.0, 0.0));
    let c = hash(i + vec2<f32>(0.0, 1.0));
    let d = hash(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p: vec2<f32>) -> f32 {
    var v = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 3; i = i + 1) {
        v = v + a * vnoise(q);
        q = q * 2.03 + vec2<f32>(17.0, 9.0);
        a = a * 0.5;
    }
    return v / 0.875;
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

fn rot(p: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(p.x * c - p.y * s, p.x * s + p.y * c);
}

// Coverage of a band [0, duty) on a repeating 0..1 coordinate, softened over `soft` units.
fn band(k: f32, duty: f32, soft: f32) -> f32 {
    let s = max(soft, 1e-4);
    let inside = min(clamp((duty - k) / s + 0.5, 0.0, 1.0), clamp(k / s + 0.5, 0.0, 1.0));
    return clamp(inside + clamp((k - 1.0) / s + 0.5, 0.0, 1.0), 0.0, 1.0);
}

// The chrome of an 80s title: sky, a hard horizon, then the ground catching the light.
fn chrome(t: f32, ground: vec3<f32>, sky: vec3<f32>) -> vec3<f32> {
    if (t < 0.5) {
        return mix(sky * 0.45, vec3<f32>(1.0), pow(t / 0.5, 1.8));
    }
    let u = (t - 0.5) / 0.5;
    return mix(ground * 0.25, ground, pow(u, 0.7)) + vec3<f32>(0.35) * smoothstep(0.8, 1.0, u);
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

/// How much a vignette of `strength` darkens at `local` in a quad of `size`, from `start` of
/// the way out.
fn vignette(local: vec2<f32>, size: vec2<f32>, strength: f32, start: f32) -> f32 {
    let uv = local / size;
    let d = length(uv * vec2<f32>(1.0, size.y / size.x)) * 1.6;
    return smoothstep(start, 1.15, d) * strength;
}

fn picture(uv: vec2<f32>, layer: i32, lod: f32) -> vec3<f32> {
    return textureSampleLevel(pictures, samp, uv, layer, lod).rgb;
}

// Film grain, then the vignette, over everything. Each quad takes them in over its own
// coverage, which blends to the very picture laying them over the finished frame would,
// without a pass of their own over the whole screen.
fn grade(c: vec4<f32>, pos: vec2<f32>) -> vec4<f32> {
    if (c.a <= 0.0) {
        return c;
    }
    var rgb = c.rgb;
    if (g.grain.x > 0.0) {
        let cell = floor(pos / max(g.grain.y, 1.0));
        let n = hash(cell + vec2<f32>(fract(g.misc.x * 7.13) * 91.0, fract(g.misc.x * 3.7) * 57.0)) - 0.5;
        let s = finish(select(vec3<f32>(0.0), vec3<f32>(1.0), n > 0.0), abs(n) * g.grain.x);
        rgb = s.rgb * c.a + rgb * (1.0 - s.a);
    }
    if (g.vignette.w > 0.0) {
        let v = vignette(pos - g.screen.xy * 0.5, g.screen.xy, g.vignette.w, g.grain.z);
        let s = finish(g.vignette.rgb, v);
        rgb = s.rgb * c.a + rgb * (1.0 - s.a);
    }
    return vec4<f32>(rgb, c.a);
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    return grade(paint(in), in.pos.xy);
}

fn paint(in: VOut) -> vec4<f32> {
    switch in.paint {
        // RECT: rounded box or its outline. params: radius, stroke. fx: torn edge (px), seed,
        // vertical gradient into color2.
        case 0u: {
            let half = in.size * 0.5;
            var d = sd_round_box(in.local, half, min(in.params.x, min(half.x, half.y)));
            if (in.fx.x > 0.0) {
                let s = vec2<f32>(in.fx.y * 13.1, in.fx.y * 7.7);
                let n = vnoise(in.local * 0.08 + s) * 0.75 + hash(floor(in.local * 0.7) + s) * 0.25;
                d = d + (n - 0.5) * in.fx.x * 2.0;
            }
            var a: f32;
            if (in.params.y > 0.0) {
                a = 1.0 - smoothstep(in.params.y * 0.5 - 0.5, in.params.y * 0.5 + 0.5, abs(d + in.params.y * 0.5));
            } else {
                a = clamp(0.5 - d, 0.0, 1.0);
            }
            var c = in.color;
            if (in.fx.z > 0.0) {
                c = mix(in.color, in.color2, clamp(in.local.y / in.size.y + 0.5, 0.0, 1.0));
            }
            return finish(c.rgb, c.a * a);
        }
        // GLYPH: a letter from the distance-field atlas. params: range, stroke, halo, softness.
        // fx.x picks the fill: 0 flat, 2 chrome down the word, 3 the picture.
        case 1u: {
            let s = textureSampleLevel(atlas, samp, in.uv, 0.0);
            // Close to the outline the alpha channel holds the distance more finely, so
            // magnified words keep clean edges.
            let fine = (s.a - 0.5) * 2.0 * FINE;
            let coarse = (s.g - 0.5) * 2.0 * in.params.x;
            let d = select(coarse, fine, abs(fine) < FINE - 0.75) * in.texel;
            let soft = 0.5 + in.params.w;
            let fill = smoothstep(-soft, soft, d);
            var rgb = in.color.rgb;
            let mode = u32(in.fx.x + 0.5);
            if (mode == 2u) {
                let t = clamp((in.pos.y - in.fx.y) / max(in.fx.z - in.fx.y, 1.0), 0.0, 1.0);
                rgb = chrome(t, in.color.rgb, in.color2.rgb);
            } else if (mode == 3u) {
                // color2 holds where the screen falls on the picture.
                let suv = mix(in.color2.xy, in.color2.zw, in.pos.xy * g.screen.zw);
                rgb = mix(picture(suv, i32(in.fx.y + 0.5), in.fx.z), in.color.rgb, in.fx.w);
            }
            var a = fill * in.color.a;
            if (in.params.y > 0.0) {
                let w = in.params.y * 0.5;
                a = (1.0 - smoothstep(w - 0.6, w + 0.6, abs(d + w * 0.4))) * in.color.a;
            }
            if (in.params.z > 0.0 && mode == 0u) {
                let halo = clamp(s.b * in.params.z, 0.0, 1.0) * in.color2.a;
                let total = a + halo * (1.0 - a);
                rgb = (rgb * a + in.color2.rgb * halo * (1.0 - a)) / max(total, 1e-4);
                a = total;
            }
            return finish(rgb, a);
        }
        // IMAGE: a picture. color/color2: the dark and light of its tones, color.a its
        // brightness, color2.a its opacity. params: duotone, halftone, halftone cell, mip.
        // fx: layer, photocopy, posterize steps, pixel cell.
        case 2u: {
            let layer = i32(in.fx.x + 0.5);
            let lod = in.params.w;
            var lp = in.local;
            if (in.fx.w > 1.0) {
                lp = (floor(lp / in.fx.w) + vec2<f32>(0.5)) * in.fx.w;
            }
            let uv = mix(in.rect.xy, in.rect.zw, lp / in.size + vec2<f32>(0.5));
            var c = picture(uv, layer, lod);
            let l = luma(c);
            let dark = in.color.rgb;
            let light = in.color2.rgb;
            if (in.params.x > 0.0) {
                c = mix(c, mix(dark, light, smoothstep(0.04, 0.96, l)), in.params.x);
            }
            if (in.fx.z > 1.0) {
                let q = clamp(floor(l * in.fx.z) / max(in.fx.z - 1.0, 1.0), 0.0, 1.0);
                c = mix(dark, light, q);
            }
            if (in.fx.y > 0.0) {
                // Toner boils a few times a second, like copied frames.
                let boil = floor(g.misc.x * 8.0);
                let n = hash(floor(in.local * 0.5) + vec2<f32>(boil * 3.7, boil * 1.3));
                let th = smoothstep(0.43, 0.5, l + (n - 0.5) * 0.16);
                c = mix(c, mix(dark, light, th), in.fx.y);
            }
            if (in.params.y > 0.0) {
                // Dots on a 45 degree grid, bigger where the picture is darker.
                let cell = max(in.params.z, 3.0);
                let rp = rot(in.local, 0.785398);
                let cc = (floor(rp / cell) + vec2<f32>(0.5)) * cell;
                let back = rot(cc, -0.785398);
                let cuv = mix(in.rect.xy, in.rect.zw, back / in.size + vec2<f32>(0.5));
                let cl = luma(picture(cuv, layer, lod + 1.5));
                let radius = sqrt(clamp(1.0 - cl, 0.0, 1.0)) * 0.72 * cell;
                let dot_a = clamp(radius - length(rp - cc) + 0.5, 0.0, 1.0);
                c = mix(c, mix(light, dark, dot_a), in.params.y);
            }
            return finish(c * in.color.a, in.color2.a);
        }
        // STAR: a burst of params.x points; params.y inner radius, params.z outline in color2.
        case 3u: {
            let p = in.local;
            let r = length(p);
            let n = max(in.params.x, 3.0);
            let ang = atan2(p.y, p.x);
            let k = fract(ang * n / TAU);
            let tri = abs(k - 0.5) * 2.0;
            let outer = in.size.x * 0.5;
            let edge = mix(outer * in.params.y, outer, tri);
            let d = r - edge;
            let a = clamp(0.5 - d * 0.75, 0.0, 1.0);
            var rgb = in.color.rgb;
            if (in.params.z > 0.0) {
                let stroke = 1.0 - smoothstep(in.params.z - 0.7, in.params.z + 0.7, abs(d + in.params.z));
                rgb = mix(rgb, in.color2.rgb, stroke * in.color2.a);
            }
            return finish(rgb, a * in.color.a);
        }
        // RING: a disc, or a ring params.x wide; params.y softens its edge. fx.z: shade from
        // color at the top to color2 at the bottom.
        case 4u: {
            let d = length(in.local) - in.size.x * 0.5;
            let soft = 0.6 + in.params.y;
            var a: f32;
            if (in.params.x > 0.0) {
                a = 1.0 - smoothstep(in.params.x * 0.5 - soft, in.params.x * 0.5 + soft, abs(d + in.params.x * 0.5));
            } else {
                a = clamp(0.5 - d / soft, 0.0, 1.0);
            }
            var c = in.color;
            if (in.fx.z > 0.0) {
                c = mix(in.color, in.color2, clamp(in.local.y / in.size.y + 0.5, 0.0, 1.0));
            }
            return finish(c.rgb, a * c.a);
        }
        // GRAIN: scanlines, film grain over them, then a vignette of colour over it all, in one
        // pass. params: grain strength, grain cell, vignette strength, vignette start.
        // fx: scanline period and strength, in color2.
        case 5u: {
            let cell = floor(in.pos.xy / max(in.params.y, 1.0));
            let n = hash(cell + vec2<f32>(fract(g.misc.x * 7.13) * 91.0, fract(g.misc.x * 3.7) * 57.0)) - 0.5;
            let rgb = select(vec3<f32>(0.0), vec3<f32>(1.0), n > 0.0);
            let grain = finish(rgb, abs(n) * in.params.x);
            let dark = finish(in.color.rgb, vignette(in.local, in.size, in.params.z, in.params.w));
            let top = dark + grain * (1.0 - dark.a);
            if (in.fx.y <= 0.0) {
                return top;
            }
            let wave = 0.5 + 0.5 * cos(in.pos.y * TAU / max(in.fx.x, 1.0));
            let scan = finish(in.color2.rgb, wave * wave * in.fx.y);
            return top + scan * (1.0 - top.a);
        }
        // STAGE: the ground in color, lit round fx.xy (half-size fx.zw) in color2 at color2.a,
        // falling off at the rate params.x. Opaque, under everything.
        case 17u: {
            let r = length((in.pos.xy - in.fx.xy) / max(in.fx.zw, vec2<f32>(1.0)));
            let light = finish(in.color2.rgb, pow(clamp(1.0 - r, 0.0, 1.0), max(in.params.x, 0.1)) * in.color2.a);
            return light + finish(in.color.rgb, 1.0) * (1.0 - light.a);
        }
        // GRADIENT from color to color2. fx: angle (0 runs downward), radial.
        case 6u: {
            var t: f32;
            if (in.fx.y > 0.5) {
                t = clamp(length(in.local / (in.size * 0.5)), 0.0, 1.0);
            } else {
                let dir = vec2<f32>(-sin(in.fx.x), cos(in.fx.x));
                let ext = abs(dir.x) * in.size.x * 0.5 + abs(dir.y) * in.size.y * 0.5;
                t = clamp(dot(in.local, dir) / max(ext, 1.0) * 0.5 + 0.5, 0.0, 1.0);
            }
            let c = mix(in.color, in.color2, t);
            return finish(c.rgb, c.a);
        }
        // RAYS: a sunburst around fx.xy. params: count, turn, width of a ray, clear radius.
        case 7u: {
            let p = in.local - in.fx.xy;
            let r = length(p);
            let n = max(in.params.x, 2.0);
            let k = fract((atan2(p.y, p.x) + in.params.y) * n / TAU);
            let soft = n / (TAU * max(r, 1.0));
            let a = band(k, in.params.z, soft) * smoothstep(in.params.w, in.params.w * 1.6 + 1.0, r);
            let c = mix(in.color2, in.color, a);
            return finish(c.rgb, c.a);
        }
        // BLOB: soft light falling off from the middle. params.x: falloff power.
        case 8u: {
            let r = length(in.local / (in.size * 0.5));
            let a = pow(clamp(1.0 - r, 0.0, 1.0), max(in.params.x, 0.1));
            return finish(in.color.rgb, in.color.a * a);
        }
        // AURA: three slow lights in color, color2 and the colour in uv.
        // params: speed, seed, tightness, strength.
        case 9u: {
            let t = g.misc.x * in.params.x + in.params.y;
            let asp = in.size.x / max(in.size.y, 1.0);
            let q = vec2<f32>(in.local.x / in.size.x * asp, in.local.y / in.size.y);
            let p1 = vec2<f32>(sin(t * 0.31) * 0.38 * asp, cos(t * 0.23) * 0.28);
            let p2 = vec2<f32>(cos(t * 0.27 + 2.0) * 0.42 * asp, sin(t * 0.19 + 1.0) * 0.3);
            let p3 = vec2<f32>(sin(t * 0.21 + 4.0) * 0.32 * asp, cos(t * 0.33 + 3.0) * 0.34);
            let k = max(in.params.z, 0.5);
            let w1 = exp(-dot(q - p1, q - p1) * k) * in.color.a;
            let w2 = exp(-dot(q - p2, q - p2) * k) * in.color2.a;
            let w3 = exp(-dot(q - p3, q - p3) * k) * in.rect.w;
            let sum = w1 + w2 + w3;
            let rgb = (in.color.rgb * w1 + in.color2.rgb * w2 + in.rect.xyz * w3) / max(sum, 1e-4);
            return finish(rgb, clamp(sum, 0.0, 1.0) * in.params.w);
        }
        // STRIPES in color over color2. params: period, angle, duty, scroll.
        // fx.x: 0 stripes, 1 checks, 2 dots.
        case 10u: {
            let period = max(in.params.x, 2.0);
            let mode = u32(in.fx.x + 0.5);
            var a: f32;
            if (mode == 0u) {
                let dir = vec2<f32>(cos(in.params.y), sin(in.params.y));
                let k = fract(dot(in.local, dir) / period + in.params.w);
                a = band(k, in.params.z, 1.0 / period);
            } else if (mode == 1u) {
                let r = rot(in.local, -in.params.y) / period + vec2<f32>(in.params.w, 0.0);
                let c = floor(r);
                let m = fract((c.x + c.y) * 0.5);
                a = step(0.25, m);
            } else {
                let rp = rot(in.local, in.params.y) / period + vec2<f32>(in.params.w, 0.0);
                let f = fract(rp) - vec2<f32>(0.5);
                a = clamp((in.params.z * 0.7 - length(f)) * period + 0.5, 0.0, 1.0);
            }
            let c = mix(in.color2, in.color, a);
            return finish(c.rgb, c.a);
        }
        // GRID lines. params: cell, thickness, glow, scroll. fx.x: 0 flat, 1 a floor running
        // to a horizon fx.y pixels from the top.
        case 11u: {
            let th = max(in.params.y, 0.5);
            var a: f32;
            if (in.fx.x < 0.5) {
                let p = in.local + in.size * 0.5 + vec2<f32>(0.0, in.params.w);
                let f = abs(fract(p / in.params.x + vec2<f32>(0.5)) - vec2<f32>(0.5)) * in.params.x;
                let dl = min(f.x, f.y);
                a = 1.0 - smoothstep(th * 0.5 - 0.5, th * 0.5 + 0.5, dl);
                a = max(a, exp(-dl / (th * 4.0)) * in.params.z);
            } else {
                let yy = in.local.y + in.size.y * 0.5 - in.fx.y;
                if (yy <= 0.0) {
                    return vec4<f32>(0.0);
                }
                let h = in.params.x;
                let depth = h / yy;
                let x = in.local.x * depth / h;
                let fx_ = abs(fract(x + 0.5) - 0.5);
                let fz = abs(fract(depth + in.params.w + 0.5) - 0.5);
                let wx = th * depth / h;
                let wz = th * depth * depth / h;
                a = max(1.0 - smoothstep(0.0, wx, fx_), 1.0 - smoothstep(0.0, wz, fz));
                a = max(a, exp(-fx_ / (wx * 4.0)) * in.params.z * 0.5);
                a = a * smoothstep(0.0, 60.0, yy);
            }
            return finish(in.color.rgb, a * in.color.a);
        }
        // NOISE. fx.x: 0 smoke, 1 paper, 2 stars, 3 static. params: scale, drift, threshold, strength.
        case 12u: {
            let mode = u32(in.fx.x + 0.5);
            let t = g.misc.x;
            let p = in.local + in.size * 0.5;
            if (mode == 0u) {
                let q = p / max(in.params.x, 1.0) + vec2<f32>(t * in.params.y, t * in.params.y * 0.35);
                let n = fbm(q + vec2<f32>(fbm(q * 0.5 - vec2<f32>(t * 0.05, 0.0)) * 1.5, 0.0));
                let a = smoothstep(in.params.z, 1.0, n) * in.params.w;
                return finish(in.color.rgb, a * in.color.a);
            } else if (mode == 1u) {
                let fine = vnoise(p * 0.9);
                let fibre = vnoise(vec2<f32>(p.x * 0.05, p.y * 0.9));
                let blot = vnoise(p / max(in.params.x, 1.0));
                let n = clamp(fine * 0.35 + fibre * 0.25 + blot * 0.4, 0.0, 1.0);
                return finish(mix(vec3<f32>(1.0), in.color.rgb, n), in.params.w);
            } else if (mode == 2u) {
                let cell = max(in.params.x, 8.0);
                let id = floor(p / cell);
                let h = hash(id);
                let at = (vec2<f32>(hash(id + vec2<f32>(3.1, 1.7)), hash(id + vec2<f32>(5.3, 9.1))) * 0.8 + vec2<f32>(0.1)) * cell;
                let d = length(p - id * cell - at);
                let size = mix(0.6, 2.2, h * h);
                let tw = 0.55 + 0.45 * sin(t * (1.0 + h * 3.0) + h * 40.0);
                let a = clamp(size - d + 0.5, 0.0, 1.0) * step(in.params.z, h) * tw;
                return finish(in.color.rgb, a * in.params.w);
            } else {
                let n = hash(floor(p / max(in.params.x, 1.0)) + vec2<f32>(fract(t * 13.7) * 97.0, fract(t * 7.1) * 61.0));
                return finish(vec3<f32>(n), in.params.w);
            }
        }
        // TUNNEL: bands rushing out from fx.xy. params: density, speed, duty, phase.
        // fx.z: 0 rings, 1 squares.
        case 13u: {
            let half = min(in.size.x, in.size.y) * 0.5;
            let p = (in.local - in.fx.xy) / half;
            var r: f32;
            if (in.fx.z > 0.5) {
                r = max(abs(p.x), abs(p.y));
            } else {
                r = length(p);
            }
            let s = log(max(r, 1e-3)) * in.params.x - g.misc.x * in.params.y + in.params.w;
            let soft = in.params.x / (max(r, 1e-3) * half);
            let a = band(fract(s), in.params.z, soft) * smoothstep(0.0, 0.18, r);
            let c = mix(in.color2, in.color, a);
            return finish(c.rgb, c.a);
        }
        // IRIS: everything outside a circle of params.x around fx.xy; params.y softens it.
        case 15u: {
            let d = length(in.local - in.fx.xy) - in.params.x;
            let a = clamp(d / (1.0 + in.params.y) + 0.5, 0.0, 1.0);
            return finish(in.color.rgb, a * in.color.a);
        }
        // DOTS: halftone dots that grow across the screen as params.w runs 0 to 1.
        // params: cell, -, -, progress. fx.xy: the direction they grow along; fx.z: spread.
        case 16u: {
            let cell = max(in.params.x, 4.0);
            let rp = rot(in.local, 0.785398);
            let cc = (floor(rp / cell) + vec2<f32>(0.5)) * cell;
            let back = rot(cc, -0.785398) / in.size;
            let dir = normalize(in.fx.xy + vec2<f32>(1e-4, 0.0));
            let along = clamp(dot(back, dir) + 0.5, 0.0, 1.0);
            let k = clamp(in.params.w * (1.0 + in.fx.z) - along * in.fx.z, 0.0, 1.0);
            let radius = k * cell * 0.75;
            let a = clamp(radius - length(rp - cc) + 0.5, 0.0, 1.0);
            return finish(in.color.rgb, a * in.color.a);
        }
        default: {
            return vec4<f32>(0.0);
        }
    }
}

// Cover, shadows, buttons, the progress bar and the interlude dots, all as distance fields.

@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var cover_now: texture_2d<f32>;
@group(0) @binding(3) var cover_before: texture_2d<f32>;

struct ShapeIn {
    @location(0) rect: vec4<f32>,
    @location(1) color: vec4<f32>,
    @location(2) params: vec4<f32>,
    // kind, corner radius, padding, unused
    @location(3) kind: vec4<f32>,
};

struct ShapeOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) half_size: vec2<f32>,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) params: vec4<f32>,
    @location(5) @interpolate(flat) kind: vec4<f32>,
};

@vertex
fn vs_shape(@builtin(vertex_index) vi: u32, s: ShapeIn) -> ShapeOut {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    let pad = s.kind.z;
    let origin = s.rect.xy - vec2<f32>(pad);
    let size = s.rect.zw + vec2<f32>(2.0 * pad);
    let p = origin + corner * size;
    var out: ShapeOut;
    out.pos = to_clip(p);
    out.local = p - (s.rect.xy + s.rect.zw * 0.5);
    out.uv = (p - s.rect.xy) / max(s.rect.zw, vec2<f32>(1.0));
    out.half_size = s.rect.zw * 0.5;
    out.color = s.color;
    out.params = s.params;
    out.kind = s.kind;
    return out;
}

fn sd_round_box(p: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn sd_triangle(p: vec2<f32>, p0: vec2<f32>, p1: vec2<f32>, p2: vec2<f32>) -> f32 {
    let e0 = p1 - p0;
    let e1 = p2 - p1;
    let e2 = p0 - p2;
    let v0 = p - p0;
    let v1 = p - p1;
    let v2 = p - p2;
    let pq0 = v0 - e0 * clamp(dot(v0, e0) / dot(e0, e0), 0.0, 1.0);
    let pq1 = v1 - e1 * clamp(dot(v1, e1) / dot(e1, e1), 0.0, 1.0);
    let pq2 = v2 - e2 * clamp(dot(v2, e2) / dot(e2, e2), 0.0, 1.0);
    let s = sign(e0.x * e2.y - e0.y * e2.x);
    let d = min(
        min(
            vec2<f32>(dot(pq0, pq0), s * (v0.x * e0.y - v0.y * e0.x)),
            vec2<f32>(dot(pq1, pq1), s * (v1.x * e1.y - v1.y * e1.x)),
        ),
        vec2<f32>(dot(pq2, pq2), s * (v2.x * e2.y - v2.y * e2.x)),
    );
    return -sqrt(d.x) * sign(d.y);
}

fn fill_of(d: f32) -> f32 {
    return 1.0 - smoothstep(-0.75, 0.75, d);
}

@fragment
fn fs_shape(in: ShapeOut) -> @location(0) vec4<f32> {
    // Sampled up front: texture lookups need uniform control flow.
    let art = mix(textureSample(cover_before, smp, in.uv), textureSample(cover_now, smp, in.uv), in.params.x);
    let kind = i32(in.kind.x + 0.5);
    let r = in.kind.y;
    let half = in.half_size;
    let white = vec4<f32>(in.color.rgb, 1.0);
    var col = vec4<f32>(0.0);
    if (kind == 0) {
        // Rounded rectangle.
        col = white * in.color.a * fill_of(sd_round_box(in.local, half, r));
    } else if (kind == 1) {
        // Cover art.
        col = vec4<f32>(art.rgb, 1.0) * in.color.a * fill_of(sd_round_box(in.local, half, r));
    } else if (kind == 2) {
        // Soft shadow.
        let d = sd_round_box(in.local, half, r);
        let blur = max(in.params.y, 1.0);
        let a = 1.0 - smoothstep(-blur * 0.5, blur, d);
        col = white * in.color.a * a * a;
    } else if (kind == 3) {
        // Interlude dot k of 3: params = start, end, k, alpha.
        let t = g.time.y;
        let start = in.params.x;
        let end = in.params.y;
        let k = in.params.z;
        let p = clamp((t - start) / max(end - start, 0.01), 0.0, 1.0);
        let lit = clamp(p * 3.0 - k, 0.0, 1.0);
        let breathe = 1.0 + 0.14 * sin(t * 2.2 - k * 0.7);
        let present = smoothstep(start, start + 0.45, t) * (1.0 - smoothstep(end - 0.45, end - 0.05, t));
        let radius = half.x * breathe * mix(0.35, 1.0, present);
        let a = fill_of(length(in.local) - radius) * mix(0.3, 1.0, lit) * present * in.params.w;
        col = white * a;
    } else if (kind >= 4 && kind <= 7) {
        // Transport icons in a -1..1 box.
        let u = in.local / half.y;
        var d = 1.0e5;
        if (kind == 4) {
            d = sd_triangle(u, vec2<f32>(-0.55, -0.78), vec2<f32>(-0.55, 0.78), vec2<f32>(0.82, 0.0)) - 0.07;
        } else if (kind == 5) {
            d = min(
                sd_round_box(u - vec2<f32>(-0.36, 0.0), vec2<f32>(0.16, 0.74), 0.08),
                sd_round_box(u - vec2<f32>(0.36, 0.0), vec2<f32>(0.16, 0.74), 0.08),
            );
        } else {
            var v = u;
            if (kind == 7) {
                v.x = -v.x;
            }
            d = min(
                sd_triangle(v, vec2<f32>(-0.72, -0.66), vec2<f32>(-0.72, 0.66), vec2<f32>(0.34, 0.0)) - 0.06,
                sd_round_box(v - vec2<f32>(0.58, 0.0), vec2<f32>(0.1, 0.66), 0.05),
            );
        }
        col = white * in.color.a * fill_of(d * half.y);
    } else if (kind == 8) {
        // Progress bar: params = duration, played alpha, rest alpha, knob radius.
        let bar = fill_of(sd_round_box(in.local, half, r));
        let f = clamp(g.time.y / max(in.params.x, 0.001), 0.0, 1.0);
        let x = in.local.x + half.x;
        let played = 1.0 - smoothstep(-0.75, 0.75, x - f * half.x * 2.0);
        col = white * in.color.a * mix(in.params.z, in.params.y, played) * bar;
        if (in.params.w > 0.0) {
            let knob = fill_of(length(in.local - vec2<f32>(f * half.x * 2.0 - half.x, 0.0)) - in.params.w);
            col = max(col, white * in.color.a * knob);
        }
    } else if (kind == 9) {
        // Filled circle.
        col = white * in.color.a * fill_of(length(in.local) - half.x);
    }
    return output(col);
}

// The moving backdrop: the cover art, softened and stirred by slow rotations and a domain warp.
// Drawn at a fraction of the window size; it is smooth enough that nobody can tell.

@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var art_now: texture_2d<f32>;
@group(0) @binding(3) var art_before: texture_2d<f32>;

fn rot(p: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(c * p.x - s * p.y, s * p.x + c * p.y);
}

fn flow(tex: texture_2d<f32>, uv: vec2<f32>, t: f32) -> vec3<f32> {
    let aspect = g.screen.x * g.screen.w;
    var p = (uv - vec2<f32>(0.5)) * vec2<f32>(aspect, 1.0);
    p = p + vec2<f32>(sin(p.y * 2.3 + t * 0.23), cos(p.x * 1.9 - t * 0.19)) * 0.08;
    p = p + vec2<f32>(sin((p.x + p.y) * 3.1 - t * 0.31), cos((p.x - p.y) * 2.7 + t * 0.27)) * 0.04;
    let a = textureSample(tex, smp, rot(p, t * 0.045) * 0.5 + vec2<f32>(0.5)).rgb;
    let b = textureSample(tex, smp, rot(p + vec2<f32>(0.25, -0.18), 1.7 - t * 0.06) * 0.8 + vec2<f32>(0.5)).rgb;
    let c = textureSample(tex, smp, rot(p - vec2<f32>(0.3, 0.22), 3.1 + t * 0.08) * 1.2 + vec2<f32>(0.5)).rgb;
    let base = a * 0.5 + b * 0.3 + c * 0.2;
    // Where layers overlap they light each other, like tinted glass.
    return vec3<f32>(1.0) - (vec3<f32>(1.0) - base) * (vec3<f32>(1.0) - c * 0.25);
}

@fragment
fn fs_backdrop(in: FullOut) -> @location(0) vec4<f32> {
    let t = g.time.x * g.bg.w;
    var col = flow(art_now, in.uv, t);
    if (g.time.z < 0.999) {
        col = mix(flow(art_before, in.uv, t), col, g.time.z);
    }
    let l = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    col = mix(vec3<f32>(l), col, g.bg.y);
    col = col * (1.0 - g.bg.x);
    return vec4<f32>(col, 1.0);
}

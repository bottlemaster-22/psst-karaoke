// Shared by every pass. Colours are worked out in sRGB space, the way the web does it.

struct Globals {
    // width, height, 1/width, 1/height
    screen: vec4<f32>,
    // backdrop motion seconds, song seconds, cover crossfade 0..1, DPI scale
    time: vec4<f32>,
    // sung text rgb, brightness of not-yet-sung words on the current line
    fill: vec4<f32>,
    // glow rgb, glow strength
    glow: vec4<f32>,
    // darken, saturation, vignette, motion speed
    bg: vec4<f32>,
    // top fade from/to, bottom fade from/to (y in pixels)
    fade: vec4<f32>,
    // word lift px, fill edge softness px, sRGB output flag, unused
    text: vec4<f32>,
    // unused
    misc: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;

fn to_clip(p: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(p.x * g.screen.z * 2.0 - 1.0, 1.0 - p.y * g.screen.w * 2.0, 0.0, 1.0);
}

// Premultiplied colour out. An sRGB swapchain wants linear values.
fn output(c: vec4<f32>) -> vec4<f32> {
    if (g.text.z > 0.5) {
        let a = max(c.a, 0.00001);
        return vec4<f32>(pow(max(c.rgb / a, vec3<f32>(0.0)), vec3<f32>(2.2)) * c.a, c.a);
    }
    return c;
}

struct FullOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// One triangle that covers the screen.
@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> FullOut {
    let x = f32((vi << 1u) & 2u);
    let y = f32(vi & 2u);
    var out: FullOut;
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

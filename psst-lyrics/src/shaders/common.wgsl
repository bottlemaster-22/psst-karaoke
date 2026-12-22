// Shared by every pass. Colours are worked out in sRGB space, the way the web does it.

struct Globals {
    // width, height, 1/width, 1/height
    screen: vec4<f32>,
    // seconds the light has moved, song seconds, -, DPI scale
    time: vec4<f32>,
    // sung text rgb, brightness of not-yet-sung words on the current line
    fill: vec4<f32>,
    // the light's own colour rgb, glow strength
    glow: vec4<f32>,
    // vignette, unused
    bg: vec4<f32>,
    // top fade from/to, bottom fade from/to (y in pixels)
    fade: vec4<f32>,
    // how far a letter rises px, fill edge softness px, sRGB output flag, how much heavier a sung letter is px
    text: vec4<f32>,
    // the wall the words stand on: its upright middle x, the height it faces the eye at, its turn, how far off it curves about (px)
    wall: vec4<f32>,
    // the eye: x, y, 1 / its distance (px); where in a line it scales from, x (px)
    eye: vec4<f32>,
    // the night: lightness at the top and at the foot, its colour (a, b)
    night: vec4<f32>,
    // the lamp that follows the voice: x, y (0..1), strength, 1 / size
    voice: vec4<f32>,
    // each lamp in three: place (0..1), 1 / size; strength, lightness, colour where half its light is left (a, b); colour in full (a, b), how much it breaks into shafts, unused
    lamps: array<vec4<f32>, 12>,
};

@group(0) @binding(0) var<uniform> g: Globals;

fn to_clip(p: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(p.x * g.screen.z * 2.0 - 1.0, 1.0 - p.y * g.screen.w * 2.0, 0.0, 1.0);
}

// The same for something `w` times as far from the eye as the glass is, so that what is drawn
// on it is seen in perspective.
fn to_clip_far(p: vec2<f32>, w: f32) -> vec4<f32> {
    let flat_on = to_clip(p);
    return vec4<f32>(flat_on.xy * w, 0.0, w);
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

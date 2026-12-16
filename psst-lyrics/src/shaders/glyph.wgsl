// Lyrics and labels. Every glyph knows its word's start and end, so the karaoke fill, the lift,
// the glow on held notes and the blur of distant lines are all worked out here, per frame, from
// the song time alone.

struct Line {
    // x, y, scale, opacity
    a: vec4<f32>,
    // blur px, active 0..1, height, exempt from the edge fade
    b: vec4<f32>,
};

struct Lines {
    items: array<Line, 512>,
};

@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var atlas: texture_2d<f32>;
@group(0) @binding(3) var<uniform> lines: Lines;

struct GlyphIn {
    // x, y, width, height relative to the line's origin
    @location(0) rect: vec4<f32>,
    @location(1) uv: vec4<f32>,
    // word start s, word end s, distance into the word at the quad's left and right edges
    @location(2) word: vec4<f32>,
    // word width, word centre x, distance-field reach, pivot y
    @location(3) extra: vec4<f32>,
    // line slot, flags (1 colour glyph, 2 static label)
    @location(4) info: vec4<u32>,
};

struct GlyphOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) wx: f32,
    @location(2) screen_y: f32,
    // start, end, word width, glow
    @location(3) @interpolate(flat) word: vec4<f32>,
    // opacity, active, blur, reach in screen px
    @location(4) @interpolate(flat) look: vec4<f32>,
    @location(5) @interpolate(flat) flags: u32,
    @location(6) @interpolate(flat) fade_exempt: f32,
};

fn ease_out(x: f32) -> f32 {
    let y = 1.0 - x;
    return 1.0 - y * y * y;
}

@vertex
fn vs_glyph(@builtin(vertex_index) vi: u32, inst: GlyphIn) -> GlyphOut {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    let line = lines.items[inst.info.x];
    let flags = inst.info.y;
    let t = g.time.y;
    let current = line.b.y;
    var lift = 0.0;
    var glow = 0.0;
    var grow = 1.0;
    if ((flags & 2u) == 0u) {
        let start = inst.word.x;
        let end = inst.word.y;
        let dur = max(end - start, 0.001);
        lift = g.text.x * ease_out(clamp((t - start) / max(dur, 0.22), 0.0, 1.0)) * current;
        // Held notes swell and glow while they ring.
        let hold = smoothstep(0.7, 1.8, dur);
        let ringing = smoothstep(start, start + min(dur * 0.4, 0.6), t) * (1.0 - smoothstep(end, end + 0.6, t));
        glow = hold * ringing * current;
        grow = 1.0 + 0.045 * glow;
    }
    var local = inst.rect.xy + corner * inst.rect.zw;
    let word_pivot = vec2<f32>(inst.extra.y, inst.extra.w);
    local = word_pivot + (local - word_pivot) * grow;
    let line_pivot = vec2<f32>(0.0, line.b.z * 0.5);
    local = line_pivot + (local - line_pivot) * line.a.z;
    let p = line.a.xy + local - vec2<f32>(0.0, lift);

    var out: GlyphOut;
    out.pos = to_clip(p);
    out.uv = mix(inst.uv.xy, inst.uv.zw, corner);
    out.wx = mix(inst.word.z, inst.word.w, corner.x);
    out.screen_y = p.y;
    out.word = vec4<f32>(inst.word.x, inst.word.y, inst.extra.x, glow);
    out.look = vec4<f32>(line.a.w, current, line.b.x, inst.extra.z * line.a.z * grow);
    out.flags = flags;
    out.fade_exempt = line.b.w;
    return out;
}

@fragment
fn fs_glyph(in: GlyphOut) -> @location(0) vec4<f32> {
    let s = textureSample(atlas, smp, in.uv);
    // Signed distance to the outline in screen pixels, positive inside.
    let dist = (s.g - 0.5) * 2.0 * in.look.w;
    let aa = max(fwidth(dist), 0.0001) * 0.7;

    var fade = 1.0;
    if (in.fade_exempt < 0.5) {
        fade = smoothstep(g.fade.x, g.fade.y, in.screen_y) * (1.0 - smoothstep(g.fade.z, g.fade.w, in.screen_y));
    }
    let opacity = in.look.x * fade;
    if ((in.flags & 1u) != 0u) {
        return output(s * opacity);
    }

    // Plain coverage is crispest; the distance field takes over as the line blurs.
    let blur = in.look.z;
    let soft = max(aa, blur);
    let field = smoothstep(-soft, soft, dist);
    let coverage = mix(s.r, field, clamp(blur, 0.0, 1.0));

    var rgb = vec3<f32>(1.0);
    var level = 1.0;
    var glow = 0.0;
    if ((in.flags & 2u) == 0u) {
        let t = g.time.y;
        let dur = max(in.word.y - in.word.x, 0.001);
        let p = clamp((t - in.word.x) / dur, 0.0, 1.0);
        let softness = g.text.y;
        // The fill edge sweeps from before the word's start to past its end.
        let edge = p * (in.word.z + 2.0 * softness) - softness;
        let sung = 1.0 - smoothstep(edge - softness, edge + softness, in.wx);
        level = mix(1.0, mix(g.fill.w, 1.0, sung), in.look.y);
        rgb = mix(vec3<f32>(1.0), g.fill.rgb, in.look.y * sung);
        // Held notes glow fully; every sung word of the current line a little.
        glow = (in.word.w + 0.2 * sung * in.look.y) * g.glow.w;
    }
    let a = coverage * level * opacity;
    var out = vec4<f32>(rgb * a, a);
    // Glow adds light without darkening what is behind it.
    out = out + vec4<f32>(g.glow.rgb * s.b * glow * opacity, 0.0);
    return output(out);
}

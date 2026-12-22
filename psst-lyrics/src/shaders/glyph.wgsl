// Lyrics and labels. Every glyph knows its word's start and end and where in the word it
// stands, so all that the voice does to it is worked out here, per frame, from the song time
// alone: the letter rises as the voice reaches it, takes on weight and the light's own colour,
// and cools to white. The lines stand on a wall that curves away above and below the line being
// sung and is turned a little to the eye.

struct Line {
    // x, y, scale, opacity
    a: vec4<f32>,
    // blur px, active 0..1, height, a label: flat on the glass and exempt from the edge fade
    b: vec4<f32>,
};

struct Lines {
    items: array<Line, 512>,
};

// How many pixels the fine distance in the atlas reaches, as in sdf.rs.
const FINE: f32 = 4.0;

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
    // line slot, flags (1 colour glyph, 2 static label, 4 a backing voice)
    @location(4) info: vec4<u32>,
};

struct GlyphOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) wx: f32,
    // start, end, word width, how much it rings on a held note
    @location(2) @interpolate(flat) word: vec4<f32>,
    // opacity, active, blur, how large it is seen
    @location(3) @interpolate(flat) look: vec4<f32>,
    // distance-field reach in screen px, exempt from the edge fade
    @location(4) @interpolate(flat) more: vec2<f32>,
    @location(5) @interpolate(flat) flags: u32,
};

@vertex
fn vs_glyph(@builtin(vertex_index) vi: u32, inst: GlyphIn) -> GlyphOut {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    let line = lines.items[inst.info.x];
    let flags = inst.info.y;
    let t = g.time.y;
    let current = line.b.y;
    var lift = 0.0;
    var ring = 0.0;
    var grow = 1.0;
    if ((flags & 2u) == 0u) {
        let start = inst.word.x;
        let end = inst.word.y;
        let dur = max(end - start, 0.001);
        // When the voice comes to this letter, and what that does to it: up a little ahead of
        // it, a bounce, and to rest above the words still to come.
        let across = clamp((inst.word.z + inst.word.w) * 0.5 / max(inst.extra.x, 1.0), 0.0, 1.0);
        let since = t - (start + dur * across);
        let after = max(since - 0.04, 0.0);
        let up = smoothstep(-0.11, 0.04, since);
        lift = up * (0.4 + 0.6 * exp(-after * 6.5) * cos(after * 12.0));
        // Held notes swell and ring: a wave runs through their letters.
        let hold = smoothstep(0.7, 1.6, dur);
        let sounding = smoothstep(start, start + min(dur * 0.35, 0.5), t) * (1.0 - smoothstep(end, end + 0.7, t));
        ring = hold * sounding * current;
        lift = lift + ring * 0.5 * sin(t * 5.2 - across * 5.0);
        lift = lift * g.text.x * current;
        let struck = (t - start - 0.05) / 0.11;
        grow = 1.0 + current * (0.05 * ring + 0.035 * exp(-struck * struck));
    }
    var local = inst.rect.xy + corner * inst.rect.zw;
    let word_pivot = vec2<f32>(inst.extra.y, inst.extra.w);
    local = word_pivot + (local - word_pivot) * grow - vec2<f32>(0.0, lift);

    var out: GlyphOut;
    var scale = line.a.z * grow;
    if (line.b.w < 0.5) {
        let line_pivot = vec2<f32>(g.eye.w, 0.0);
        let p = line.a.xy + line_pivot + (local - line_pivot) * line.a.z;
        // On the wall: turned about its upright middle, and rolled away from the eye above and
        // below the line being sung.
        let far = g.wall.w;
        let roll = clamp((p.y - g.wall.y) / far, -1.35, 1.35);
        let x = p.x - g.wall.x;
        let z = far * (1.0 - cos(roll)) + x * sin(g.wall.z);
        let w = max(1.0 + z * g.eye.z, 0.2);
        let on = vec2<f32>(g.wall.x + x * cos(g.wall.z), g.wall.y + far * sin(roll));
        out.pos = to_clip_far(g.eye.xy + (on - g.eye.xy) / w, w);
        scale = scale / w;
    } else {
        out.pos = to_clip(line.a.xy + local * line.a.z);
    }
    out.uv = mix(inst.uv.xy, inst.uv.zw, corner);
    out.wx = mix(inst.word.z, inst.word.w, corner.x);
    out.word = vec4<f32>(inst.word.x, inst.word.y, inst.extra.x, ring);
    out.look = vec4<f32>(line.a.w, current, line.b.x, scale);
    out.more = vec2<f32>(inst.extra.z * scale, line.b.w);
    out.flags = flags;
    return out;
}

@fragment
fn fs_glyph(in: GlyphOut) -> @location(0) vec4<f32> {
    let s = textureSample(atlas, smp, in.uv);
    var fade = 1.0;
    if (in.more.y < 0.5) {
        fade = smoothstep(g.fade.x, g.fade.y, in.pos.y) * (1.0 - smoothstep(g.fade.z, g.fade.w, in.pos.y));
    }
    let opacity = in.look.x * fade;
    if ((in.flags & 1u) != 0u) {
        return output(s * opacity);
    }
    if (in.more.y > 0.5) {
        // A label, pixel for pixel.
        let a = s.r * opacity;
        return output(vec4<f32>(a, a, a, a));
    }

    var rgb = vec3<f32>(1.0);
    var level = 1.0;
    var glow = 0.0;
    var heavier = 0.0;
    if ((in.flags & 2u) == 0u) {
        let t = g.time.y;
        let lit = in.look.y;
        let dur = max(in.word.y - in.word.x, 0.001);
        let width = max(in.word.z, 1.0);
        // The fill sweeps from before the word's start to past its end.
        let softness = g.text.y;
        let edge = clamp((t - in.word.x) / dur, 0.0, 1.0) * (width + 2.0 * softness) - softness;
        let sung = 1.0 - smoothstep(edge - softness, edge + softness, in.wx);
        // What was just sung has the light's own colour, and cools to white.
        let since = t - in.word.x - dur * clamp(in.wx / width, 0.0, 1.0);
        let heat = max(sung * exp(-max(since, 0.0) * 2.6), in.word.w * 0.6 * sung);
        level = mix(1.0, mix(g.fill.w, 1.0, sung), lit);
        rgb = mix(vec3<f32>(1.0), mix(g.fill.rgb, g.glow.rgb, heat * 0.85), lit * sung);
        glow = lit * (heat * 0.95 + in.word.w * 0.6 + sung * 0.12) * g.glow.w;
        heavier = lit * g.text.w * (sung + heat);
        if ((in.flags & 4u) != 0u) {
            level = level * 0.8;
        }
    }

    // Signed distances to the outline in screen pixels, positive inside: a fine one near it,
    // and one that reaches far enough for the blur of distant lines.
    let near = (s.a - 0.5) * 2.0 * FINE * in.look.w;
    let wide = (s.g - 0.5) * 2.0 * in.more.x;
    let dist = select(wide, near, abs(s.a - 0.5) < 0.49);
    let crisp = clamp(dist + heavier + 0.5, 0.0, 1.0);
    let blur = in.look.z;
    let soft = smoothstep(-max(blur, 0.7), max(blur, 0.7), wide);
    let coverage = mix(crisp, soft, clamp(blur, 0.0, 1.0));

    let a = coverage * level * opacity;
    var out = vec4<f32>(rgb * a, a);
    // Glow adds light without darkening what is behind it.
    out = out + vec4<f32>(g.glow.rgb * s.b * glow * opacity, 0.0);
    return output(out);
}

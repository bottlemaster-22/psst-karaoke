// The light in the room, alive: a night in the artwork's shadow colour, with lamps outside the
// window in its two colours that drift and swell, and one more that goes where the voice is.
// Worked out in OKLab, so that light keeps its colour as it falls off. Drawn at a fraction of
// the window's size; it is smooth enough that nobody can tell.

fn to_linear(lab: vec3<f32>) -> vec3<f32> {
    let l = lab.x + 0.39633778 * lab.y + 0.21580376 * lab.z;
    let m = lab.x - 0.10556135 * lab.y - 0.06385417 * lab.z;
    let s = lab.x - 0.08948418 * lab.y - 1.2914855 * lab.z;
    let c = vec3<f32>(l * l * l, m * m * m, s * s * s);
    return vec3<f32>(
        dot(c, vec3<f32>(4.0767417, -3.3077116, 0.23096994)),
        dot(c, vec3<f32>(-1.268438, 2.6097574, -0.34131938)),
        dot(c, vec3<f32>(-0.0041960863, -0.7034186, 1.7076147)),
    );
}

fn encode(x: vec3<f32>) -> vec3<f32> {
    let c = clamp(x, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_backdrop(in: FullOut) -> @location(0) vec4<f32> {
    let t = g.time.x;
    let uv = in.uv;
    let aspect = g.screen.x * g.screen.w;
    // Slow swells, so the light is not made of circles.
    let q = uv + vec2<f32>(
        0.050 * sin(uv.y * 5.3 + t * 0.13) + 0.022 * sin(uv.y * 11.0 + uv.x * 5.0 - t * 0.19),
        0.055 * sin(uv.x * 4.4 - t * 0.11) + 0.022 * cos(uv.x * 9.0 - uv.y * 4.0 + t * 0.16),
    );
    let night = mix(g.night.x, g.night.y, smoothstep(0.0, 0.8, uv.y));
    var light = night;
    // Of two lamps the stronger keeps its colour: an even mix is mud.
    var ab = g.night.zw * 0.012;
    var sum = 0.012;
    for (var i = 0; i < 4; i = i + 1) {
        let place = g.lamps[i * 3];
        let power = g.lamps[i * 3 + 1];
        let color = g.lamps[i * 3 + 2];
        let d = (q - place.xy) * place.zw;
        var lit = power.x * exp(-dot(d, d));
        // It breaks into shafts that turn slowly, wider apart the further they reach.
        let way = (uv - place.xy) * vec2<f32>(aspect, 1.0);
        let turn = atan2(way.x, way.y + 0.0001);
        let slow = t * 0.05 + f32(i) * 2.1;
        let shaft = 0.6 * sin(turn * 9.0 + 1.6 * sin(turn * 4.0 - slow) + slow)
            + 0.4 * sin(turn * 17.0 - slow * 1.7 + 0.8);
        lit = lit * (1.0 + color.z * shaft * smoothstep(0.1, 0.7, length(way)));
        light = light + (power.y - night) * lit;
        let k = lit * lit;
        let near = mix(power.zw, color.xy, clamp(lit * 2.0 - 1.0, 0.0, 1.0));
        ab = ab + k * mix(g.night.zw, near, clamp(lit * 2.0, 0.0, 1.0));
        sum = sum + k;
    }
    {
        let d = (uv - g.voice.xy) * vec2<f32>(aspect, 1.0) * g.voice.w * vec2<f32>(0.62, 1.0);
        let lit = g.voice.z * exp(-dot(d, d));
        let color = g.lamps[2];
        light = light + (0.5 - night) * lit;
        let k = lit * lit;
        ab = ab + k * color.xy;
        sum = sum + k;
    }
    ab = ab / sum;
    // White words have to read anywhere on it.
    light = min(light, 0.5);
    var c = to_linear(vec3<f32>(light, ab));
    // What a screen cannot show gives up colour, not light.
    let grey = light * light * light;
    let low = min(c.r, min(c.g, c.b));
    if (low < 0.0) {
        c = mix(c, vec3<f32>(grey), -low / max(grey - low, 0.00001));
    }
    return vec4<f32>(encode(c), 1.0);
}

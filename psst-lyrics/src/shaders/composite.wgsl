// Scales the backdrop up to the window, with a vignette and dithering against banding.

@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var backdrop: texture_2d<f32>;

@fragment
fn fs_composite(in: FullOut) -> @location(0) vec4<f32> {
    var col = textureSample(backdrop, smp, in.uv).rgb;
    let d = (in.uv - vec2<f32>(0.5)) * vec2<f32>(1.0, 1.1);
    col = col * (1.0 - g.bg.z * smoothstep(0.2, 0.85, length(d)));
    // Interleaved gradient noise, one 8-bit step: invisible, but no bands.
    let n = fract(52.9829189 * fract(dot(in.pos.xy, vec2<f32>(0.06711056, 0.00583715))));
    col = col + vec3<f32>((n - 0.5) / 255.0);
    return output(vec4<f32>(col, 1.0));
}

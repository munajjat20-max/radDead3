// Water: tinted by its depth, mirroring the sky more the flatter you look, with drifting ripples
// and a thin line of foam that breathes at the shore. Opaque; two texture reads, no scene copy.
// The mesh (`src/terrain/water.rs`) gives the depth in uv.x and how sandy the bed is in uv.y.

#import bevy_pbr::{
    forward_io::VertexOutput,
    mesh_view_bindings::{view, globals, fog},
}
#ifdef DISTANCE_FOG
#import bevy_pbr::pbr_functions::apply_fog
#endif
#ifdef TONEMAP_IN_SHADER
#import bevy_core_pipeline::tonemapping::tone_mapping
#endif

struct SkyColours {
    zenith: vec4<f32>,
    horizon: vec4<f32>,
    glow: vec4<f32>,
    // xyz = toward the sun, w = daylight.
    sun: vec4<f32>,
    // x = cloud cover, y = rain, z = lightning flash.
    weather: vec4<f32>,
    // Light falling on level ground, and the sun's or moon's own light.
    ground: vec4<f32>,
    key: vec4<f32>,
}

@group(2) @binding(0) var<uniform> sky: SkyColours;
@group(2) @binding(1) var noise_tex: texture_2d<f32>;
@group(2) @binding(2) var noise_smp: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = in.world_position.xz;
    let time = globals.time;
    let to_eye = view.world_position - in.world_position.xyz;
    let away = length(to_eye);
    let v = to_eye / away;
    // The mountain lake (above the sea) has no depth of its own.
    let high = in.world_position.y > 0.5;
    let depth = select(max(in.uv.x, 0.0), 1.4, high);
    let sand = select(in.uv.y, 0.0, high);

    // Two sheets of ripples drifting across each other. Their channels are unrelated noise, which
    // serves as the slope directly. Far off they would only shimmer, so they lie down.
    let a = textureSampleLevel(noise_tex, noise_smp, p / 23.0 + vec2<f32>(0.013, 0.009) * time, 0.0);
    let b = textureSampleLevel(noise_tex, noise_smp, p.yx / 9.0 + vec2<f32>(-0.021, 0.017) * time, 0.0);
    let chop = (0.16 + 0.22 * sky.weather.y) / (1.0 + away * 0.018) * smoothstep(0.0, 0.5, depth + 0.1);
    let n = normalize(vec3<f32>((a.g + b.b - 1.0) * chop, 1.0, (a.b + b.g - 1.0) * chop));

    // The bed shows through shallow water; deep water has its own dark green.
    let path = depth / max(v.y, 0.3);
    let clear = exp(-path * vec3<f32>(1.35, 0.75, 0.85));
    let bed = mix(vec3<f32>(0.030, 0.023, 0.016), vec3<f32>(0.115, 0.095, 0.064), sand);
    var colour = mix(vec3<f32>(0.006, 0.020, 0.021), bed, clear) * sky.ground.rgb;

    let source = select(-1.0, 1.0, sky.sun.y >= 0.0) * sky.sun.xyz;
    var r = reflect(-v, n);
    r.y = abs(r.y);
    let mirror = mix(sky.horizon.rgb, sky.zenith.rgb, smoothstep(0.0, 0.5, r.y))
        + sky.glow.rgb * pow(max(dot(r, source), 0.0), sky.glow.w)
        + vec3<f32>(sky.weather.z * 0.2);
    let facing = 1.0 - max(dot(n, v), 0.0);
    let facing2 = facing * facing;
    colour = mix(colour, mirror, (0.03 + 0.80 * facing2 * facing2 * facing) * smoothstep(0.0, 0.12, depth));
    colour += sky.key.rgb * pow(max(dot(r, source), 0.0), 240.0) * 1.4;

    // Foam: patches that follow the shoreline and slide in and out with the swell.
    let swell = 0.10 + 0.07 * sin(time * 0.8 + a.r * 9.0);
    let edge = (1.0 - smoothstep(swell * 0.4, swell + 0.12, depth)) * smoothstep(0.0, 0.02, depth);
    colour = mix(colour, vec3<f32>(0.42) * sky.ground.rgb, edge * smoothstep(0.42, 0.62, b.a * 0.6 + a.a * 0.4) * (0.35 + 0.5 * sand));

    var out = vec4<f32>(colour, 1.0);
#ifdef DISTANCE_FOG
    out = apply_fog(fog, out, in.world_position.xyz, view.world_position.xyz);
#endif
#ifdef TONEMAP_IN_SHADER
    out = tone_mapping(out, view.color_grading);
#endif
    return out;
}

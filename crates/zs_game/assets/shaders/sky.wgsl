// The sky: a gradient, the sun and moon with their glow, stars, drifting clouds and lightning.
// Drawn on a ball that stays round the camera, behind everything else (see `src/weather.rs`).
// Two texture reads for the clouds. The horizon and the glow are the same as the fog's
// (`src/daynight.rs`), and it is tone-mapped like the land, so far hills melt into it.

#import bevy_pbr::mesh_view_bindings::{view, globals}
#ifdef TONEMAP_IN_SHADER
#import bevy_core_pipeline::tonemapping::tone_mapping
#endif

struct SkyColours {
    zenith: vec4<f32>,
    horizon: vec4<f32>,
    // Light in the haze toward the sun or moon; w = how tight.
    glow: vec4<f32>,
    // xyz = toward the sun, w = daylight (0 night, 1 day).
    sun: vec4<f32>,
    // x = cloud cover, y = rain, z = lightning flash, w = bearing of the bolt.
    weather: vec4<f32>,
    // For the water only: light on level ground, and the sun's or moon's own.
    ground: vec4<f32>,
    key: vec4<f32>,
}

@group(2) @binding(0) var<uniform> sky: SkyColours;
@group(2) @binding(1) var noise_tex: texture_2d<f32>;
@group(2) @binding(2) var noise_smp: sampler;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) dir: vec3<f32>,
}

@vertex
fn vertex(@location(0) position: vec3<f32>) -> Out {
    var out: Out;
    out.clip = view.clip_from_world * vec4<f32>(position * 100.0 + view.world_position, 1.0);
    // Depth 0 is infinitely far (reversed depth), so the land and houses always cover the sky.
    out.clip.z = 0.0;
    out.dir = position;
    return out;
}

fn hash(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

// How thick the cloud is at a spot of the cloud sheet.
fn clouds(p: vec2<f32>) -> f32 {
    return dot(textureSampleLevel(noise_tex, noise_smp, p, 0.0), vec4<f32>(0.50, 0.17, 0.25, 0.08));
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let d = normalize(in.dir);
    let day = sky.sun.w;
    let cover = sky.weather.x;
    let flash = sky.weather.z;
    let toward = dot(d, sky.sun.xyz);
    // The light in the sky: the sun, or the moon opposite it.
    let source = select(-1.0, 1.0, sky.sun.y >= 0.0);
    let glow = sky.glow.rgb * pow(max(toward * source, 0.0), sky.glow.w);

    var colour = mix(sky.horizon.rgb, sky.zenith.rgb, smoothstep(0.0, 0.5, d.y)) + glow;
    let low = smoothstep(-0.08, 0.05, sky.sun.y);
    colour += vec3<f32>(1.0, 0.72, 0.42) * (pow(max(toward, 0.0), 300.0) * 0.6 + smoothstep(0.99955, 0.9997, toward) * 3.0) * low;
    // The moon: a disc with dark seas, and a ring of light.
    let moon = smoothstep(0.99955, 0.99965, -toward);
    colour += vec3<f32>(0.62, 0.70, 0.85) * (moon * (0.75 + 0.5 * hash(floor(d.xy * 190.0))) + pow(max(-toward, 0.0), 400.0) * 0.14) * (1.0 - day);

    // Stars: a few small squares of a fine grid over the dome.
    let grid = d.xz / (d.y + 1.0) * 260.0;
    let star = step(0.9965, hash(floor(grid))) * (1.0 - smoothstep(0.15, 0.4, length(fract(grid) - 0.5)));
    colour += vec3<f32>(star * (0.35 + 0.65 * hash(floor(grid) + 5.0)) * (1.0 - day) * smoothstep(0.02, 0.2, d.y));

    if d.y > 0.0 {
        let time = globals.time;
        let p = d.xz / (d.y + 0.16) * 0.13 + vec2<f32>(time * 0.0011, time * 0.0005);
        let n = clouds(p);
        // The same cloud a little nearer the light: thinner there means this side is lit.
        let lit = clamp(0.45 + (n - clouds(p + sky.sun.xz * source * 0.022)) * 3.2, 0.0, 1.0);
        let edge = 0.74 - cover * 0.66;
        let thick = smoothstep(edge, edge + 0.26, n);
        // Undersides are darker than the sky, edges toward the light carry its colour.
        let under = mix(sky.zenith.rgb, sky.horizon.rgb, 0.42) * (0.92 - 0.35 * cover * n);
        let bright = sky.horizon.rgb * 1.9 + sky.glow.rgb * 0.8 + glow * 1.3;
        let cloud = mix(under, bright, lit * (1.0 - 0.6 * cover * cover)) + vec3<f32>(flash * (0.25 + n * 0.9));
        colour = mix(colour, cloud, thick * smoothstep(0.0, 0.16, d.y) * 0.96);
    }
    colour += vec3<f32>(flash * 0.12);

    // The bolt: a jagged line from the clouds to the land.
    if flash > 0.25 && d.y > -0.01 && d.y < 0.5 {
        let bearing = atan2(d.x, -d.z) - sky.weather.w;
        let apart = atan2(sin(bearing), cos(bearing));
        let jag = clouds(vec2<f32>(d.y * 0.9, sky.weather.w)) * 0.12 - 0.06;
        colour += vec3<f32>(0.75, 0.8, 1.0) * (1.0 - smoothstep(0.0015, 0.006, abs(apart - jag))) * flash * 4.0;
    }
    var out = vec4<f32>(colour, 1.0);
#ifdef TONEMAP_IN_SHADER
    out = tone_mapping(out, view.color_grading);
#endif
    return out;
}

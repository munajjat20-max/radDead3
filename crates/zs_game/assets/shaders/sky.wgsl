// The sky: a gradient, the sun and moon, stars, drifting clouds and lightning. Drawn on a ball
// that stays round the camera, behind everything else (see `src/weather.rs`).

#import bevy_pbr::mesh_view_bindings::view

struct SkyColours {
    zenith: vec4<f32>,
    horizon: vec4<f32>,
    // xyz = toward the sun, w = daylight (0 night, 1 day).
    sun: vec4<f32>,
    // x = cloud cover, y = seconds, z = lightning flash, w = bearing of the bolt.
    weather: vec4<f32>,
}

@group(2) @binding(0) var<uniform> sky: SkyColours;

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

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

fn clouds(p: vec2<f32>) -> f32 {
    return 0.5 * noise(p) + 0.25 * noise(p * 2.1 + 7.0) + 0.15 * noise(p * 4.3 + 13.0) + 0.1 * noise(p * 9.1);
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let d = normalize(in.dir);
    let day = sky.sun.w;
    let cover = sky.weather.x;
    let flash = sky.weather.z;
    var colour = mix(sky.horizon.rgb, sky.zenith.rgb, smoothstep(0.0, 0.55, d.y));

    let toward = dot(d, sky.sun.xyz);
    let low = smoothstep(-0.08, 0.05, sky.sun.y);
    colour += vec3<f32>(1.0, 0.72, 0.42) * (pow(max(toward, 0.0), 300.0) * 0.6 + smoothstep(0.99955, 0.9997, toward) * 3.0) * low;
    // The moon, opposite the sun.
    colour += vec3<f32>(0.55, 0.62, 0.75) * (smoothstep(0.99965, 0.99975, -toward) + pow(max(-toward, 0.0), 500.0) * 0.12) * (1.0 - day);

    // Stars: a few small squares of a fine grid over the dome.
    let grid = d.xz / (d.y + 1.0) * 260.0;
    let star = step(0.9965, hash(floor(grid))) * (1.0 - smoothstep(0.15, 0.4, length(fract(grid) - 0.5)));
    colour += vec3<f32>(star * (1.0 - day) * smoothstep(0.02, 0.2, d.y));

    if d.y > 0.0 {
        let drift = vec2<f32>(sky.weather.y * 0.012, sky.weather.y * 0.005);
        let n = clouds(d.xz / (d.y + 0.14) * 1.3 + drift);
        let edge = 0.78 - cover * 0.62;
        let thick = smoothstep(edge, edge + 0.22, n);
        let white = mix(vec3<f32>(0.012, 0.014, 0.022), vec3<f32>(0.62, 0.64, 0.68), day);
        // Heavy cover turns the clouds grey and dark underneath.
        let dark = white * (1.0 - 0.65 * cover * smoothstep(edge, edge + 0.45, n));
        let lit = mix(dark, sky.horizon.rgb, 0.25) + vec3<f32>(flash * (0.25 + n * 0.9));
        colour = mix(colour, lit, thick * smoothstep(0.0, 0.12, d.y));
    }
    colour += vec3<f32>(flash * 0.12);

    // The bolt: a jagged line from the clouds to the land.
    if flash > 0.25 && d.y > -0.01 && d.y < 0.5 {
        let bearing = atan2(d.x, -d.z) - sky.weather.w;
        let apart = atan2(sin(bearing), cos(bearing));
        let seed = sky.weather.w * 7.0;
        let jag = (noise(vec2<f32>(d.y * 24.0, seed)) - 0.5) * 0.09 + (noise(vec2<f32>(d.y * 90.0, seed)) - 0.5) * 0.025;
        colour += vec3<f32>(0.75, 0.8, 1.0) * (1.0 - smoothstep(0.0015, 0.006, abs(apart - jag))) * flash * 4.0;
    }
    return vec4<f32>(colour, 1.0);
}

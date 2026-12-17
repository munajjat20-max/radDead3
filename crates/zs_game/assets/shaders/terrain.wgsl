// Dramatic island terrain: splat-blended dirt, mottled and darkened, hazed with distance.
// Extends the standard PBR shader, so sun, shadows and ambient light come for free.
// Channels of the splat map: x = grass, y = dirt, z = rock, w = sand. The open land is mixed
// here: patches of dirt through the grass, about one part dirt to three parts grass.

#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
    mesh_view_bindings::view,
}

#ifdef PREPASS_PIPELINE
#import bevy_pbr::{
    prepass_io::{VertexOutput, FragmentOutput},
    pbr_deferred_functions::deferred_output,
}
#else
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
}
#endif

// xy = map-frame metres of the world origin (east, south).
@group(2) @binding(100) var<uniform> origin: vec4<f32>;
@group(2) @binding(101) var splat_tex: texture_2d<f32>;
@group(2) @binding(102) var splat_smp: sampler;
@group(2) @binding(103) var atlas_tex: texture_2d<f32>;
@group(2) @binding(104) var atlas_smp: sampler;
@group(2) @binding(105) var normal_tex: texture_2d<f32>;
@group(2) @binding(106) var normal_smp: sampler;
// rgb = haze colour (linear) and w = haze density per metre, for the time of day (`daynight.rs`).
@group(2) @binding(107) var<uniform> haze_colour: vec4<f32>;

const MAP_SIDE: f32 = 5000.0;
const TILE_METRES: f32 = 6.0;
// Where the patch noise turns to dirt: a few stray patches, about 3% of the land; the rest of the
// brown (towns, fields, quarry, river mud) comes from the splat map, 7% in all (tools/rework_map.py).
const DIRT_LINE: f32 = 0.765;

// Hash without sin: the sin hash loses precision on phone GPUs at map-sized coordinates and
// drew the ground patches as blocks.
fn hash(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

// One 128 px tile out of the 2x2 atlas: dirt top-left, grass top-right, rock bottom-left, sand bottom-right.
fn tile(slot: vec2<f32>, uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(atlas_tex, atlas_smp, slot * 0.5 + fract(uv) * 0.5, 0.0).rgb;
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let mp = in.world_position.xz + origin.xy;
    let dist = distance(in.world_position.xyz, view.world_position);
    var w = textureSampleLevel(splat_tex, splat_smp, mp / MAP_SIDE, 0.0);
    // Grass and dirt patches, 5 to 100 m across; the towns' dirt in the splat map stays dirt.
    let patch_noise = 0.6 * vnoise(mp / 55.0) + 0.3 * vnoise(mp / 17.0) + 0.1 * vnoise(mp / 5.0);
    let dirt_patch = smoothstep(DIRT_LINE - 0.04, DIRT_LINE + 0.04, patch_noise);
    let soil = w.x + w.y;
    let dirt_share = max(dirt_patch, w.y / max(soil, 0.0001));
    w = vec4<f32>(soil * (1.0 - dirt_share), soil * dirt_share, w.z, w.w);

    // The four ground tiles, blended so the brighter, rougher tile wins at the edges.
    let tuv = mp / TILE_METRES;
    // The grass tile leans green, so grass reads as grass next to the dirt.
    let grass = tile(vec2<f32>(1.0, 0.0), tuv) * vec3<f32>(0.85, 1.15, 0.72);
    let dirt = tile(vec2<f32>(0.0, 0.0), tuv);
    let rock = tile(vec2<f32>(0.0, 1.0), tuv);
    let sand = tile(vec2<f32>(1.0, 1.0), tuv);
    var bw = w * (vec4<f32>(luma(grass), luma(dirt), luma(rock), luma(sand)) + 0.35);
    bw = pow(bw, vec4<f32>(3.0));
    bw = bw / max(dot(bw, vec4<f32>(1.0)), 0.0001);
    var albedo = grass * bw.x + dirt * bw.y + rock * bw.z + sand * bw.w;

    // Far away the 3 cm texels would shimmer, so fall back to the plain splat colour.
    let flat_colour = pow(
        vec3<f32>(0.15, 0.25, 0.09) * w.x + vec3<f32>(0.28, 0.20, 0.14) * w.y
            + vec3<f32>(0.38, 0.37, 0.36) * w.z + vec3<f32>(0.55, 0.48, 0.34) * w.w,
        vec3<f32>(2.2),
    );
    let fade = smoothstep(25.0, 90.0, dist);
    albedo = mix(albedo, flat_colour, fade);

    // Big, medium and small patches so no stretch of ground looks the same, then dark wet scars.
    let mottle = 0.55 + 0.9 * (0.55 * vnoise(mp / 90.0) + 0.3 * vnoise(mp / 23.0) + 0.15 * vnoise(mp / 7.0));
    albedo = albedo * mottle;
    let wet = smoothstep(0.72, 0.86, vnoise(mp / 38.0 + vec2<f32>(17.0, 3.0)));
    albedo = mix(albedo, albedo * 0.45, wet);

    // Grade: drained of some colour, more contrast, for the dead island.
    albedo = mix(vec3<f32>(luma(albedo)), albedo, 0.74);
    albedo = pow(albedo, vec3<f32>(1.12));

    pbr_input.material.base_color = vec4<f32>(albedo, 1.0);
    pbr_input.material.perceptual_roughness = mix(0.95, 0.22, wet);

    // Rough dirt bumps near the camera; wet ground is smoother.
    let nv = textureSampleLevel(normal_tex, normal_smp, tuv, 0.0).xyz * 2.0 - 1.0;
    let bump = (1.0 - fade) * 0.9 * (1.0 - wet * 0.7);
    pbr_input.N = normalize(pbr_input.N + vec3<f32>(nv.x, 0.0, nv.y) * bump);

    pbr_input.material.base_color = alpha_discard(pbr_input.material, pbr_input.material.base_color);

#ifdef PREPASS_PIPELINE
    let out = deferred_output(in, pbr_input);
#else
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    let haze = clamp(1.0 - exp(-dist * haze_colour.w), 0.0, 0.95);
    out.color = vec4<f32>(mix(out.color.rgb, haze_colour.rgb, haze), out.color.a);
#endif
    return out;
}

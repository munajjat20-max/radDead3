// The island's ground: five tiling layers picked by the splat map, the trees and roads
// (`land_cover.png`), the slope and the height, coloured here and broken up by big soft patches.
// Six texture reads: splat, cover, noise twice, and the two strongest layers.
// Extends the standard PBR shader, so sun, shadows, ambient light and fog come from Bevy.

#import bevy_pbr::{
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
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

// xy = map-frame metres of the world origin (east, south), z = how hard it rains.
@group(2) @binding(100) var<uniform> place: vec4<f32>;
@group(2) @binding(101) var splat_tex: texture_2d<f32>;
@group(2) @binding(102) var splat_smp: sampler;
// RG = normal, B = height, A = accent; the layers are in the order of `LOW`.
@group(2) @binding(103) var layer_tex: texture_2d_array<f32>;
@group(2) @binding(104) var layer_smp: sampler;
@group(2) @binding(105) var noise_tex: texture_2d<f32>;
@group(2) @binding(106) var noise_smp: sampler;
// R = tree cover, G = road verge, B = burnt woods, A = water depth.
@group(2) @binding(107) var cover_tex: texture_2d<f32>;

const MAP_SIDE: f32 = 5000.0;
const TILE_METRES: f32 = 5.0;

// Low, high and accent colour (linear) of grass, forest litter, dirt, rock and sand.
fn colour_of(layer: i32, texel: vec4<f32>) -> vec3<f32> {
    var low = vec3<f32>(0.022, 0.024, 0.012);
    var high = vec3<f32>(0.085, 0.105, 0.040);
    var accent = vec3<f32>(0.165, 0.140, 0.070);
    switch layer {
        case 1: { low = vec3<f32>(0.016, 0.012, 0.008); high = vec3<f32>(0.080, 0.056, 0.032); accent = vec3<f32>(0.140, 0.075, 0.032); }
        case 2: { low = vec3<f32>(0.028, 0.020, 0.014); high = vec3<f32>(0.115, 0.084, 0.058); accent = vec3<f32>(0.160, 0.150, 0.135); }
        case 3: { low = vec3<f32>(0.030, 0.030, 0.032); high = vec3<f32>(0.165, 0.160, 0.152); accent = vec3<f32>(0.100, 0.112, 0.062); }
        case 4: { low = vec3<f32>(0.120, 0.098, 0.066); high = vec3<f32>(0.290, 0.240, 0.165); accent = vec3<f32>(0.400, 0.370, 0.310); }
        default: {}
    }
    return mix(mix(low, high, texel.b), accent * (0.4 + 0.6 * texel.b), texel.a);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let mp = in.world_position.xz + place.xy;
    let up = in.world_position.y;
    let splat = textureSample(splat_tex, splat_smp, mp / MAP_SIDE);
    let cover = textureSample(cover_tex, splat_smp, mp / MAP_SIDE);
    // r = 50 m, g = 13 m, b = 25 m patches, then the same noise at 8 m, 2 m and 4 m, turned.
    let big = textureSample(noise_tex, noise_smp, mp / 310.0);
    let small = textureSample(noise_tex, noise_smp, vec2<f32>(mp.y, -mp.x) / 47.0);
    let rough = 0.55 * small.b + 0.45 * small.g;

    // How much of each layer. Trees bring litter, roads a worn verge, cliffs bare rock.
    let soil = splat.x + splat.y;
    let cliff = 1.0 - smoothstep(0.72, 0.86, in.world_normal.y + (rough - 0.5) * 0.12);
    let bank = (1.0 - smoothstep(0.5, 1.9, up + rough * 0.8)) * (1.0 - splat.w);
    let bare = max(max(splat.y, smoothstep(0.72, 0.9, 0.6 * big.g + 0.4 * small.r) * 0.8),
        max(bank, smoothstep(0.25, 0.75, cover.g * (0.55 + 0.9 * rough))));
    let litter = smoothstep(0.18, 0.7, cover.r + (rough - 0.5) * 0.5);
    let open = 1.0 - bare;
    var w = array<f32, 5>(
        soil * open * (1.0 - litter),
        soil * open * litter,
        soil * bare + bank * 0.5,
        splat.z + cliff * 1.6,
        splat.w * (1.0 - cliff),
    );

    // The two strongest, the higher one of the pair winning at the seam.
    var first = 0;
    var second = 1;
    if w[1] > w[0] { first = 1; second = 0; }
    for (var i = 2; i < 5; i++) {
        if w[i] > w[first] { second = first; first = i; } else if w[i] > w[second] { second = i; }
    }
    let uv = mp / TILE_METRES;
    let a = textureSampleBias(layer_tex, layer_smp, uv, first, -0.6);
    let b = textureSampleBias(layer_tex, layer_smp, uv, second, -0.6);
    let lead = w[first] - w[second] + (a.b - b.b) * 0.7;
    let share = smoothstep(-0.18, 0.18, lead + step(w[second], 0.02));
    var albedo = mix(colour_of(second, b), colour_of(first, a), share);
    let texel = mix(b, a, share);

    // Dry and lush meadows, light and dark ground, char where the woods burnt.
    let green = w[0] / max(w[0] + w[1] + w[2] + w[3] + w[4], 0.001);
    albedo *= mix(vec3<f32>(1.0), mix(vec3<f32>(0.72, 0.92, 0.70), vec3<f32>(1.45, 1.15, 0.80), smoothstep(0.3, 0.75, big.r)), green);
    albedo *= 0.62 + 0.5 * big.b + 0.35 * small.r;
    albedo = mix(albedo, vec3<f32>(0.012, 0.011, 0.011) + vec3<f32>(0.05) * texel.a, cover.b * smoothstep(0.2, 0.5, rough) * 0.92);
    // From far off the woods are a dark roof of leaves, not litter.
    let away = distance(in.world_position.xyz, view.world_position);
    albedo = mix(albedo, vec3<f32>(0.020, 0.030, 0.014) * (0.6 + 0.8 * small.g), cover.r * smoothstep(140.0, 420.0, away) * 0.85);

    // Wet: the edge of the water, old puddles in low bare spots, and everything in the rain.
    let shore = 1.0 - smoothstep(0.15, 0.95, up - rough * 0.35);
    let puddle = smoothstep(0.60, 0.72, big.g * 0.5 + (1.0 - texel.b) * 0.35 + bare * 0.12) * (1.0 - smoothstep(0.0, 0.6, splat.w + cliff));
    let wet = max(max(shore, puddle * (0.55 + 0.45 * place.z)), place.z * 0.55);
    albedo *= 1.0 - 0.5 * wet;

    pbr_input.material.base_color = vec4<f32>(albedo, 1.0);
    pbr_input.material.perceptual_roughness = mix(0.95, 0.30, wet * wet);
    let bump = (texel.rg * 2.0 - 1.0) * (1.0 - 0.75 * puddle);
    pbr_input.N = normalize(pbr_input.N + vec3<f32>(bump.x, 0.0, bump.y));
    // The gaps between blades and leaves get less sky.
    pbr_input.diffuse_occlusion = vec3<f32>(0.55 + 0.45 * texel.b);

#ifdef PREPASS_PIPELINE
    let out = deferred_output(in, pbr_input);
#else
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, apply_pbr_lighting(pbr_input));
#endif
    return out;
}

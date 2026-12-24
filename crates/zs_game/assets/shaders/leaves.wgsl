// Everything that grows. Vertex: sways each corner by its colour's alpha, in metres. Fragment: one
// read of the leaf-litter layer turns smooth crowns into leaves with ragged edges, and streaks the
// bark; blades of grass read nothing. uv.x says which: 0 bark, 0.5 blade, 1 crown.

#import bevy_pbr::{
    forward_io::{Vertex, VertexOutput, FragmentOutput},
    mesh_functions,
    mesh_view_bindings::{view, globals},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    view_transformations::position_world_to_clip,
}

// x = how hard the wind blows.
@group(2) @binding(100) var<uniform> wind: vec4<f32>;
@group(2) @binding(101) var layer_tex: texture_2d_array<f32>;
@group(2) @binding(102) var layer_smp: sampler;

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(in.instance_index);
    var world = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(in.position, 1.0));
    var colour = vec4<f32>(1.0, 1.0, 1.0, 0.0);
#ifdef VERTEX_COLORS
    colour = in.color;
#endif
    // Slow gusts that cross the land, and a quick flutter on top.
    let t = globals.time;
    let gust = sin(t * 0.9 - world.x * 0.09 - world.z * 0.05) * 0.6 + sin(t * 0.37 + world.z * 0.031) * 0.4 + 0.35;
    let flutter = sin(t * 3.7 + world.x * 1.3 + world.z * 1.7 + world.y) * 0.35;
    let sway = colour.a * wind.x * (gust + flutter);
    world = vec4<f32>(world.x + sway, world.y - abs(sway) * 0.15, world.z + sway * 0.45, world.w);
    out.world_position = world;
    out.position = position_world_to_clip(world.xyz);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(in.normal, in.instance_index);
#ifdef VERTEX_UVS_A
    out.uv = in.uv;
#endif
#ifdef VERTEX_COLORS
    // No two stands of trees are quite the same green.
    let hue = sin(world.x * 0.037 + 1.0) * sin(world.z * 0.043) + 0.5 * sin((world.x + world.z) * 0.11);
    out.color = vec4<f32>(colour.rgb * (vec3<f32>(1.0) + vec3<f32>(0.26, 0.05, -0.05) * hue), 1.0);
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    out.instance_index = in.instance_index;
#endif
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    // Leaves are lit the same from both sides, so a blade is never black from behind.
    var pbr_input = pbr_input_from_standard_material(in, true);
    let p = in.world_position.xyz;
    let dx = dpdx(p);
    let dy = dpdy(p);
    let kind = in.uv.x;
    if kind > 0.75 {
        // The side of the crown that faces us most is papered with leaves.
        let n = abs(pbr_input.N);
        var uv = p.xy;
        var ux = dx.xy;
        var uy = dy.xy;
        if n.y > max(n.x, n.z) { uv = p.xz; ux = dx.xz; uy = dy.xz; } else if n.x > n.z { uv = p.zy; ux = dx.zy; uy = dy.zy; }
        let leaf = textureSampleGrad(layer_tex, layer_smp, uv / 3.2, 1, ux / 3.2, uy / 3.2);
        let rim = 1.0 - abs(dot(pbr_input.N, pbr_input.V));
        if leaf.b < (rim - 0.62) * 1.5 { discard; }
        pbr_input.material.base_color = vec4<f32>(pbr_input.material.base_color.rgb * (0.35 + 1.45 * leaf.b)
            * mix(vec3<f32>(1.0), vec3<f32>(1.22, 1.08, 0.75), leaf.a), 1.0);
        pbr_input.N = normalize(pbr_input.N + vec3<f32>(leaf.r - 0.5, 0.0, leaf.g - 0.5) * 1.1);
    } else if kind < 0.25 {
        let uv = vec2<f32>((p.x + p.z) * 0.9, p.y * 0.12);
        let grain = textureSampleGrad(layer_tex, layer_smp, uv, 1, vec2<f32>((dx.x + dx.z) * 0.9, dx.y * 0.12), vec2<f32>((dy.x + dy.z) * 0.9, dy.y * 0.12));
        pbr_input.material.base_color = vec4<f32>(pbr_input.material.base_color.rgb * (0.45 + 1.2 * grain.b), 1.0);
    }
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, apply_pbr_lighting(pbr_input));
    return out;
}

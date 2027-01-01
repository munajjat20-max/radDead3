// Mobile-friendly Fresnel Rim Lighting + 3D Ambient Probe bounce for zombies.
// Separates dark zombie silhouettes from dark night/interior backgrounds in the fragment
// shader without adding extra dynamic scene lights.

#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
}

struct ZombieRimUniform {
    // rgb = linear rim tint * intensity, w = Fresnel exponent (e.g. 3.0)
    rim: vec4<f32>,
    // rgb = subtle ambient probe bounce tint, w = probe boost
    probe: vec4<f32>,
};

@group(2) @binding(100) var<uniform> ext: ZombieRimUniform;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    var lit = apply_pbr_lighting(pbr_input);

    // Lightweight Fresnel rim glow along silhouette edges, biased slightly toward sky hemisphere.
    let ndotv = clamp(dot(pbr_input.N, pbr_input.V), 0.0, 1.0);
    let fresnel = pow(1.0 - ndotv, ext.rim.w);
    let hemi = 0.35 + 0.65 * clamp(pbr_input.N.y * 0.5 + 0.5, 0.0, 1.0);
    let rim_glow = ext.rim.rgb * (fresnel * hemi);

    // Subtle 3D light-probe ambient bounce modulated by base albedo so dark clothes stay grounded.
    let probe_bounce = pbr_input.material.base_color.rgb * ext.probe.rgb * ext.probe.w;

    lit = vec4<f32>(lit.rgb + rim_glow + probe_bounce, lit.a);

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, lit);
    return out;
}

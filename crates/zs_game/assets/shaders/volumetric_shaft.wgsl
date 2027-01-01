// Mobile-friendly Fake Volumetric Light Shaft shader.
// Replaces costly 3D ray-marching with an additive cone/shaft mesh whose alpha fades
// softly at steep viewing angles (Fresnel edge fade) and along the beam length.

#import bevy_pbr::{
    forward_io::VertexOutput,
    mesh_view_bindings::{view, globals},
}

struct ShaftUniform {
    // rgb = linear light tint, a = base opacity
    color: vec4<f32>,
    // x = fresnel edge power, y = length falloff power, z = dust shimmer amount, w = unused
    params: vec4<f32>,
};

@group(2) @binding(0) var<uniform> shaft: ShaftUniform;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let V = normalize(view.world_position - in.world_position.xyz);
    let N = normalize(in.world_normal);

    // Smoothly vanish at grazing/steep edges so the cone silhouette is never hard.
    let edge = pow(abs(dot(N, V)), shaft.params.x);

    // uv.y = 0 at emitter tip, 1 at far end of cone.
    let t = clamp(in.uv.y, 0.0, 1.0);
    let near_soft = smoothstep(0.0, 0.14, t);
    let far_fade = pow(1.0 - t, shaft.params.y);

    // Subtle floating dust shimmer in the beam.
    let p = in.world_position.xyz;
    let dust = 1.0 + shaft.params.z * sin(p.x * 3.1 + globals.time * 0.7) * cos(p.z * 2.7 - globals.time * 0.5);

    let alpha = clamp(edge * near_soft * far_fade * shaft.color.a * dust, 0.0, 1.0);
    return vec4<f32>(shaft.color.rgb * alpha, alpha);
}

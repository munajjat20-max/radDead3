// Red edges that flash when the player is hit and stay faintly while health is low.
#import bevy_ui::ui_vertex_output::UiVertexOutput

// x: flash after a hit (0..1), y: low health (0..1),
// z, w: screen direction of the last attacker (right, down); both 0 when unknown.
@group(1) @binding(0) var<uniform> params: vec4<f32>;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let p = (in.uv - vec2<f32>(0.5, 0.5)) * 2.0;
    let edge = smoothstep(0.35, 1.3, length(p));
    // A hit shows strongest on the side it came from.
    var side = 1.0;
    let toward = length(params.zw);
    if (toward > 0.01) {
        let n = normalize(p + vec2<f32>(0.0001, 0.0));
        side = mix(0.3, 1.0, clamp(dot(n, params.zw / toward) * 0.5 + 0.5, 0.0, 1.0));
    }
    let alpha = clamp(edge * (params.x * side * 0.9 + params.y * 0.6), 0.0, 0.95);
    return vec4<f32>(0.55, 0.02, 0.02, alpha);
}

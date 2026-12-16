// Dark crescent over the left of the screen, like a closed left eye while aiming.
#import bevy_ui::ui_vertex_output::UiVertexOutput

// x: opacity now, y: falloff power, z: edge at mid height (0..1 across), w: edge at top and bottom
@group(1) @binding(0) var<uniform> params: vec4<f32>;
// x: how wide the soft edge is (0..1 across)
@group(1) @binding(1) var<uniform> shape: vec4<f32>;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let uv = in.uv;
    // 0 at mid height, 1 at the top and bottom edges.
    let t = abs(uv.y - 0.5) * 2.0;
    // The edge bows like "(": far left at mid height, creeping toward the middle at the corners.
    let edge = mix(params.z, params.w, t * t);
    let inside = clamp((edge - uv.x) / max(shape.x, 0.001), 0.0, 1.0);
    let shade = pow(smoothstep(0.0, 1.0, inside), params.y);
    // Darkest in the two left corners.
    let corner = 0.7 + 0.3 * t;
    return vec4<f32>(0.01, 0.01, 0.015, shade * corner * params.x);
}

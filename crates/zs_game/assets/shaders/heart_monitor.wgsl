// A hospital-style heart monitor: a bright head sweeps left to right drawing heartbeats,
// and the older trace fades behind it.
#import bevy_ui::ui_vertex_output::UiVertexOutput

// x: beat number at the head, y: head position across (0..1),
// z: beats shown across the width, w: height of the beat (0..1)
@group(1) @binding(0) var<uniform> sweep: vec4<f32>;
// Trace colour.
@group(1) @binding(1) var<uniform> tint: vec4<f32>;
// x: uneven beats (0..1), y: flash after a hit (0..1), z: 1 when flat-lined
@group(1) @binding(2) var<uniform> state: vec4<f32>;

fn hash(n: f32) -> f32 {
    return fract(sin(n * 127.1) * 43758.5453);
}

fn bump(x: f32, centre: f32, width: f32, narrowest: f32) -> f32 {
    let d = (x - centre) / max(width, narrowest);
    return exp(-d * d);
}

// One heartbeat: a small P bump, the Q dip, the tall R spike, the S dip and the rounded T bump.
fn beat(p: f32, narrowest: f32) -> f32 {
    let number = floor(p);
    let irregular = state.x;
    let strength = 1.0 - irregular * 0.5 * hash(number);
    let drift = irregular * 0.06 * (hash(number + 7.0) - 0.5);
    let t = p - number - drift;
    let y = 0.12 * bump(t, 0.14, 0.035, narrowest)
        - 0.14 * bump(t, 0.295, 0.010, narrowest)
        + 1.00 * bump(t, 0.325, 0.013, narrowest)
        - 0.28 * bump(t, 0.360, 0.012, narrowest)
        + 0.26 * bump(t, 0.560, 0.050, narrowest);
    return y * strength + irregular * 0.035 * sin(p * 40.0);
}

// Height of the trace (0 top, 1 bottom) at across-position u.
fn trace(u: f32, narrowest: f32) -> f32 {
    let behind = fract(sweep.y - u + 1.0);
    var y = 0.0;
    if (state.z < 0.5) {
        y = beat(sweep.x - behind * sweep.z, narrowest) * sweep.w;
    }
    return 0.68 - 0.6 * y;
}

fn over(dst: vec4<f32>, rgb: vec3<f32>, a: f32) -> vec4<f32> {
    let out_a = a + dst.a * (1.0 - a);
    let out_rgb = (rgb * a + dst.rgb * dst.a * (1.0 - a)) / max(out_a, 0.0001);
    return vec4<f32>(out_rgb, out_a);
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let size = in.size;
    let u = in.uv.x;
    let v = in.uv.y;

    // Keep the sharp spike at least about a pixel wide, however fast the beat.
    let narrowest = 1.1 / (size.x / max(sweep.z, 0.5));
    // Steep strokes cross several rows in one column, so take the span over nearby columns.
    var low = 10.0;
    var high = -10.0;
    for (var i = 0; i < 7; i = i + 1) {
        let x = clamp(u + (f32(i) - 3.0) * (0.5 / size.x), 0.0, 1.0);
        let y = trace(x, narrowest);
        low = min(low, y);
        high = max(high, y);
    }
    let away = max(max(low - v, v - high), 0.0) * size.y;
    let line = 1.0 - smoothstep(0.7, 1.7, away);
    let glow = 0.4 * exp(-away / 3.5);

    let behind = fract(sweep.y - u + 1.0);
    var fade = mix(0.12, 1.0, pow(1.0 - behind, 2.2));
    // Wipe the old trace just ahead of the head.
    fade = fade * (1.0 - smoothstep(0.95, 1.0, behind));
    let head = exp(-behind * size.x * 0.12);
    let colour = mix(tint.rgb, vec3<f32>(1.0, 1.0, 1.0), clamp(0.55 * head + 0.6 * state.y, 0.0, 1.0));

    var panel = vec4<f32>(0.0, 0.03, 0.02, 0.38);
    let edge = min(min(u * size.x, (1.0 - u) * size.x), min(v * size.y, (1.0 - v) * size.y));
    panel = over(panel, tint.rgb, 0.45 * (1.0 - smoothstep(0.6, 1.4, edge)));
    panel = over(panel, colour, max(line, glow) * fade);
    return panel;
}

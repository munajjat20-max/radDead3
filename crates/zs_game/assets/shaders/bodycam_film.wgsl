// Bodycam look laid over the picture: film grain (the old chunky dark specks), scanlines, a rolling bar, now and then a
// glitch line, and dark corners. Cheap on purpose (a few hashes per pixel) so a phone can run it.
#import bevy_ui::ui_vertex_output::UiVertexOutput

// x: time in seconds, already stepped to the film's frame rate. y: overall strength (0..1).
// z: how much of the white it adds is left (less at night).
@group(1) @binding(0) var<uniform> params: vec4<f32>;

// How much of the first build's grain is left (0.4 = 60% less).
const GRAIN: f32 = 0.4;

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(443.897, 441.423));
    q = q + dot(q, q.yx + 19.19);
    return fract((q.x + q.y) * q.x);
}

// Lays `rgb` at `alpha` over what is already in `under`.
fn over(under: vec4<f32>, rgb: vec3<f32>, alpha: f32) -> vec4<f32> {
    let a = alpha + under.a * (1.0 - alpha);
    let c = (rgb * alpha + under.rgb * under.a * (1.0 - alpha)) / max(a, 0.0001);
    return vec4<f32>(c, a);
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let strength = params.y;
    let t = params.x;
    let pixel = in.uv * in.size;
    var out = vec4<f32>(0.0, 0.0, 0.0, 0.0);

    // Dark corners.
    let p = (in.uv - vec2<f32>(0.5, 0.5)) * 2.0;
    out = over(out, vec3<f32>(0.0), smoothstep(0.6, 1.5, length(p)) * 0.55);

    // Scanlines: a dark line every third pixel row.
    let row = floor(pixel.y);
    if (row - 3.0 * floor(row / 3.0) < 1.0) {
        out = over(out, vec3<f32>(0.0), 0.13);
    }

    // A faint bar that rolls down the picture.
    let roll = fract(in.uv.y - t * 0.11);
    out = over(out, vec3<f32>(1.0), smoothstep(0.0, 0.5, roll) * smoothstep(1.0, 0.5, roll) * 0.035 * params.z);

    // Grain, like the first RadDead build: big dark specks on a 427 by 240 grid, a few light
    // ones, four looping frames at about 11 a second. It darkens and dirties the picture.
    let cell = floor(in.uv * vec2<f32>(427.0, 240.0));
    let frame = floor(t * 11.0) - 4.0 * floor(t * 11.0 / 4.0);
    let seed = cell + vec2<f32>(frame * 37.1, frame * 19.7);
    let r = hash(seed);
    let k = hash(seed + vec2<f32>(11.3, 7.9));
    if (r < 0.60) {
        out = over(out, vec3<f32>(0.0), k * 0.43 * GRAIN);
    } else if (r < 0.68) {
        out = over(out, vec3<f32>(1.0), k * 0.16 * GRAIN * params.z);
    }

    // Now and then a thin horizontal glitch line.
    let slot = floor(t * 6.0);
    if (hash(vec2<f32>(slot, 7.0)) > 0.8) {
        let at = hash(vec2<f32>(slot, 3.0));
        if (abs(in.uv.y - at) < 0.0015) {
            out = over(out, vec3<f32>(1.0), 0.12 * params.z);
        }
    }

    out.a = out.a * strength;
    return out;
}

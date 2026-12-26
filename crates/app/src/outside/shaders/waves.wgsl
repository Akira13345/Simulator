// The surface of the sea on squares that repeat, one for each band of
// wavelengths, as a sum of simple waves.

const CASCADES = 4u;
/// Same as in `waves.rs`.
const PER_CASCADE = 64u;
/// How far crests are pulled together: the sea has sharp tops and wide hollows.
const PULL = 1.15;

struct Wave {
    // turns across the square, east and north, then height and phase
    shape: vec4f,
    // direction it runs to, then its steepness, then nothing
    slope: vec4f,
    // cosine and sine of the phase between two points, east then north
    step: vec4f,
    // the same between now and each of the moments in the past
    past_cos: vec4f,
    past_sin: vec4f,
}

@group(0) @binding(0) var<uniform> waves: array<Wave, 256>;
// movement east and north, height, steepness of the crest
@group(0) @binding(1) var shape_out: texture_storage_2d_array<rgba16float, write>;
// slopes east and north, their squares, steepness over the last seconds
@group(0) @binding(2) var slope_out: texture_storage_2d_array<rgba16float, write>;

fn turned(a: vec2f, b: vec2f) -> vec2f {
    return vec2f(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x);
}

/// Works on four neighbours at once: the sines of one give the others.
@compute @workgroup_size(8, 8)
fn raise(@builtin(global_invocation_id) id: vec3u) {
    let first = id.xy * 2u;
    let at = (vec2f(first) + 0.5) / vec2f(textureDimensions(shape_out));
    // movement along each axis, height and steepness of the four
    var east = vec4f(0.0);
    var north = vec4f(0.0);
    var height = vec4f(0.0);
    var steepness = vec4f(0.0);
    var slope_east = vec4f(0.0);
    var slope_north = vec4f(0.0);
    var past = array<vec4f, 3>();
    let breaks = id.z < 2u;
    for (var i = 0u; i < PER_CASCADE; i++) {
        let wave = waves[id.z * PER_CASCADE + i];
        let phase = fract(dot(wave.shape.xy, at) + wave.shape.w) * 6.283185307;
        let a = vec2f(cos(phase), sin(phase));
        let b = turned(a, wave.step.xy);
        let c = turned(a, wave.step.zw);
        let d = turned(b, wave.step.zw);
        let cosines = vec4f(a.x, b.x, c.x, d.x);
        let sines = vec4f(a.y, b.y, c.y, d.y);
        let moved = sines * wave.shape.z;
        east -= moved * wave.slope.x;
        north -= moved * wave.slope.y;
        height += cosines * wave.shape.z;
        steepness += cosines * wave.slope.z;
        let steep = sines * wave.slope.z;
        slope_east -= steep * wave.slope.x;
        slope_north -= steep * wave.slope.y;
        // The foam stays on the water once the crest that made it has gone.
        if (breaks) {
            for (var j = 0; j < 3; j++) {
                past[j] += (cosines * wave.past_cos[j] - sines * wave.past_sin[j]) * wave.slope.z;
            }
        }
    }
    let left = max(max(steepness, past[0] * 0.9), max(past[1] * 0.78, past[2] * 0.66));
    for (var i = 0u; i < 4u; i++) {
        let point = first + vec2u(i & 1u, i >> 1u);
        let slope = vec2f(slope_east[i], slope_north[i]);
        textureStore(shape_out, point, id.z,
            vec4f(east[i] * PULL, north[i] * PULL, height[i], steepness[i]));
        textureStore(slope_out, point, id.z, vec4f(slope, dot(slope, slope), left[i]));
    }
}

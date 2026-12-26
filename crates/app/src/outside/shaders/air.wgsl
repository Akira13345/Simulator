// Everything that is looked up in the sky once it has been drawn, and the
// parts of the view that lie behind or in front of all the others.

@group(0) @binding(4) var shapes: texture_2d_array<f32>;
@group(0) @binding(5) var slopes: texture_2d_array<f32>;
@group(0) @binding(6) var sky: texture_2d<f32>;
@group(0) @binding(7) var around: sampler;

/// Colour of the sky in some direction, blurred over 2^`blur` points of its
/// picture, then part of the light of the sun and the stars that gets through.
fn sky_at(direction: vec3f, blur: f32) -> vec4f {
    // The clouds have moved a little since the picture was drawn.
    let up = max(direction.z, 0.0);
    let seen = normalize(vec3f(
        direction.xy + scene.drift.xy * up / (scene.clouds.z + 400.0), up + 1e-5));
    let height = sqrt(asin(clamp(seen.z, 0.0, 1.0)) / (TAU / 4.0));
    return textureSampleLevel(sky, around, vec2f(atan2(seen.x, seen.y) / TAU, height), blur);
}

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) at: vec2f,
}

@vertex
fn full_vertex(@builtin(vertex_index) index: u32) -> Corner {
    let at = vec2f(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0);
    return Corner(vec4f(at, 0.0, 1.0), at);
}

fn towards_pixel(at: vec2f) -> vec3f {
    return normalize(scene.forward.xyz
        + scene.right.xyz * at.x * scene.right.w
        + scene.up.xyz * at.y * scene.up.w);
}

@fragment
fn sky_fragment(corner: Corner) -> @location(0) vec4f {
    let direction = towards_pixel(corner.at);
    // Points of the picture of the sky are larger than those of the view.
    let sky_here = sky_at(direction, 0.7);
    var colour = sky_here.rgb;
    let towards = dot(direction, scene.sun.xyz);
    let disc = smoothstep(0.999985, 0.99999, towards);
    let ring = exp((towards - 1.0) * 9000.0) * 0.6;
    colour += scene.sun_colour.rgb * (disc * 14.0 + ring) * sky_here.a;

    if (scene.sun.w > 0.0 && direction.z > 0.0) {
        let cell = direction.xy / (1.0 + direction.z) * 420.0;
        let seed = hash(floor(cell));
        let middle = 0.3 + 0.4 * vec2f(hash(floor(cell) + 7.0), hash(floor(cell) + 13.0));
        let size = length(fract(cell) - middle);
        let bright = step(0.985, seed) * pow((seed - 0.985) / 0.015, 4.0);
        let star = exp(-size * size * 90.0) * (0.05 + 1.6 * bright) * step(0.985, seed);
        let tint = mix(vec3f(1.0, 0.86, 0.72), vec3f(0.78, 0.88, 1.0), hash(floor(cell) + 3.0));
        colour += tint * star * scene.sun.w * min(direction.z * 5.0, 1.0) * sky_here.a;
    }
    return encode(colour, corner.position.xy);
}

/// Drops falling close to the eyes.
@fragment
fn rain_fragment(corner: Corner) -> @location(0) vec4f {
    let strength = scene.horizon.w;
    let direction = towards_pixel(corner.at);
    let bearing = atan2(dot(direction, scene.right.xyz), dot(direction, scene.forward.xyz));
    var streaks = 0.0;
    for (var i = 0; i < 3; i++) {
        let near = f32(i);
        let scale = 34.0 + 30.0 * near;
        let slanted = bearing + direction.z * (0.10 + 0.03 * near);
        let column = floor(slanted * scale);
        let start = hash(vec2f(column, near * 17.0));
        let fall = direction.z * (2.2 + 1.1 * near) + scene.zenith.w * (4.6 - 0.8 * near) + start * 9.0;
        let drop = hash(vec2f(column, floor(fall)));
        let across = abs(fract(slanted * scale) - 0.2 - 0.6 * start);
        let along = fract(fall);
        let shown = step(1.0 - 0.75 * strength, drop);
        streaks += shown * smoothstep(0.07, 0.0, across) * smoothstep(0.0, 0.25, along)
            * smoothstep(0.75, 0.35, along) * (1.0 - 0.22 * near);
    }
    let light = mix(veil(direction), grey_sky(), 0.5) * 1.25;
    let shown = encode(light, corner.position.xy).rgb;
    return vec4f(shown, min(streaks, 1.0) * 0.26 * sqrt(strength));
}

// Copy of the finished picture to the window.

@group(0) @binding(8) var picture: texture_2d<f32>;
@group(0) @binding(9) var picture_sampler: sampler;

@fragment
fn copy_fragment(corner: Corner) -> @location(0) vec4f {
    let at = vec2f(0.5 + 0.5 * corner.at.x, 0.5 - 0.5 * corner.at.y);
    return textureSampleLevel(picture, picture_sampler, at, 0.0);
}

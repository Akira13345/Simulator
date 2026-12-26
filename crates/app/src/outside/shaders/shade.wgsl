// Shadows of the ships, on board and on the water.

const SHADOWS = 4u;

/// Three rows each, which turn a place into a place on the map from 0 to 1,
/// then a depth from the sun.
struct Shadow {
    // from a place on board
    board: mat3x4f,
    // from a place given from the eyes
    water: mat3x4f,
    // starboard, ahead and up, with the place of the eyes on board
    axes: mat3x4f,
    // half width, half length and height of the hull and its cargo, or zero
    size: vec4f,
    // colour of the hull
    paint: vec4f,
}

@group(0) @binding(10) var<uniform> shadows: array<Shadow, SHADOWS>;
@group(0) @binding(11) var shadow_maps: texture_depth_2d_array;
@group(0) @binding(12) var shadow_sampler: sampler_comparison;

/// Part of the sun that reaches a place on a map, numbered from 1.
fn sun_on(map: u32, at: vec3f) -> f32 {
    if (map == 0u || any(at != clamp(at, vec3f(0.0), vec3f(1.0)))) {
        return 1.0;
    }
    let texel = 0.75 / 2048.0;
    var light = 0.0;
    for (var i = 0; i < 4; i++) {
        let shift = vec2f(f32(i % 2) - 0.5, f32(i / 2) - 0.5) * 2.0 * texel;
        light += textureSampleCompareLevel(shadow_maps, shadow_sampler, at.xy + shift, map - 1u, at.z - 0.0008);
    }
    return light * 0.25;
}

/// Ship mirrored in the water: her colour, then how much of her is seen, for
/// a ray that leaves the water.
fn mirrored(at: vec3f, towards: vec3f, spread: f32) -> vec4f {
    for (var i = 0u; i < SHADOWS; i++) {
        let shadow = shadows[i];
        if (shadow.size.z <= 0.0) {
            continue;
        }
        let start = vec4f(at, 1.0) * shadow.axes;
        // Too far for the ray to meet her.
        if (length(start.xy) > shadow.size.y + 8.0 * shadow.size.z) {
            continue;
        }
        let ray = vec4f(towards, 0.0) * shadow.axes;
        let inverse = 1.0 / (ray.xy + vec2f(1e-5));
        let one = (-shadow.size.xy - start.xy) * inverse;
        let two = (shadow.size.xy - start.xy) * inverse;
        let into = max(max(min(one.x, two.x), min(one.y, two.y)), 0.0);
        let out = min(max(one.x, two.x), max(one.y, two.y));
        if (out <= into) {
            continue;
        }
        // The hull is thinner at both ends, and waves blur her outline.
        let through = smoothstep(0.0, shadow.size.x * 1.2, (out - into) * length(ray.xy));
        let height = into * ray.z;
        let soft = 0.15 + 2.0 * spread;
        let seen = 1.0 - smoothstep(1.0 - soft, 1.0 + soft, height / shadow.size.z);
        return vec4f(shadow.paint.rgb, seen * through * 0.85);
    }
    return vec4f(0.0);
}

/// Part of the sun that passes beside the ships to reach the water.
fn sun_on_water(at: vec3f) -> f32 {
    var light = 1.0;
    for (var i = 0u; i < SHADOWS; i++) {
        light = min(light, sun_on(i + 1u, vec4f(at, 1.0) * shadows[i].water));
    }
    return light;
}

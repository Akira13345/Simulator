// What all the shaders of the outside view share.
// Lengths are in metres; x points east, y north and z up, from the eyes.
// Colours are proportional to light until `encode`.

const TAU = 6.283185307;
const SHOWERS = 8u;
const CASCADES = 4u;
/// Radius of the earth, a little larger because the air bends light.
const EARTH = 7.4e6;
/// Thickness of the layer of haze.
const HAZE_TOP = 700.0;
/// Nearest distance drawn.
const NEAR = 0.3;
/// Sizes over which the shapes of the clouds repeat. Both divide
/// `CLOUD_TILE` in `mod.rs`.
const CLOUD_FIELD = 32000.0;
const CLOUD_SHAPE = 6400.0;
const CLOUD_DEPTH = 1500.0;

struct Scene {
    // xyz, then tangent of half the angle seen across
    right: vec4f,
    // xyz, then tangent of half the angle seen up
    up: vec4f,
    // xyz, then height of the eyes
    forward: vec4f,
    // direction of the sun, then visibility of the stars
    sun: vec4f,
    // direct light, then part of the sky covered by clouds
    sun_colour: vec4f,
    // then seconds, starting again every hour
    zenith: vec4f,
    // then strength of the rain around the eyes, from 0 to 1
    horizon: vec4f,
    // then part of the sea covered with foam
    water: vec4f,
    // haze per metre, angle of one pixel, roughness of the sea too fine to
    // be drawn, height of the waves
    haze: vec4f,
    // bearing of the middle of the sea in sight, half its width, then lowest
    // and highest angles below the horizontal
    fan: vec4f,
    // place of the eyes under the clouds, height of their base, then usual
    // steepness of the crests
    clouds: vec4f,
    // movement since the sky was drawn, then direction of the wind
    drift: vec4f,
    // place of the eyes on each square of waves, size of the square
    cascades: array<vec4f, CASCADES>,
    // wave vector, phase and strength of the groups of waves
    groups: array<vec4f, 4>,
    // place from the eyes, radius, haze per metre in the middle
    showers: array<vec4f, SHOWERS>,
}

@group(0) @binding(0) var<uniform> scene: Scene;
@group(0) @binding(1) var pattern: texture_2d<f32>;
@group(0) @binding(2) var volume: texture_3d<f32>;
@group(0) @binding(3) var tiled: sampler;

fn hash(p: vec2f) -> f32 {
    var q = fract(vec3f(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn brightness(colour: vec3f) -> f32 {
    return dot(colour, vec3f(0.25, 0.6, 0.15));
}

/// Light under a sky entirely covered.
fn grey_sky() -> vec3f {
    let light = brightness(scene.horizon.rgb) * 0.70 + brightness(scene.zenith.rgb) * 0.34;
    return light * vec3f(0.93, 1.0, 1.08);
}

/// How much the clouds hide the blue sky as a whole.
fn dullness() -> f32 {
    return smoothstep(0.55, 1.0, scene.sun_colour.w);
}

/// Direct light once the clouds have taken their share.
fn sunlight() -> vec3f {
    return scene.sun_colour.rgb * (1.0 - 0.94 * smoothstep(0.6, 0.95, scene.sun_colour.w));
}

/// Sky without clouds or stars.
fn clear_sky(direction: vec3f) -> vec3f {
    let up = max(direction.z, 0.0);
    let towards = max(dot(direction, scene.sun.xyz), 0.0);
    // Pale and thick near the horizon, deep above.
    let base = mix(scene.horizon.rgb, scene.zenith.rgb, 1.0 - exp(-5.5 * pow(up, 0.8)));
    let glow = pow(towards, 5.0) * 0.16 + pow(towards, 40.0) * 0.28 + pow(towards, 600.0) * 0.6;
    let warmth = scene.horizon.rgb * vec3f(1.15, 0.92, 0.66);
    let blue = base + (warmth * exp(-3.0 * up) + scene.sun_colour.rgb * 0.45) * glow;
    // When the sky is covered it is darker near the horizon.
    let grey = grey_sky() * (0.8 + 0.3 * up);
    return mix(blue, grey, dullness());
}

/// Colour of the air far away in some direction.
fn veil(direction: vec3f) -> vec3f {
    return clear_sky(normalize(vec3f(direction.xy, 1e-4)));
}

/// Part of the light that crosses the rain on the way to a distance.
fn through_rain(direction: vec3f, reach: f32) -> f32 {
    let across = length(direction.xy);
    let end = reach * across;
    let climb = max(direction.z, 0.0) / max(across, 1e-5);
    let heading = direction.xy / max(across, 1e-5);
    var depth = 0.0;
    for (var i = 0u; i < SHOWERS; i++) {
        let shower = scene.showers[i];
        let middle = dot(shower.xy, heading);
        let miss = shower.xy - heading * middle;
        let square = shower.z * shower.z - dot(miss, miss);
        if (square <= 0.0) {
            continue;
        }
        let half = sqrt(square);
        let far = clamp(middle + half, 0.0, end);
        let chord = far - clamp(middle - half, 0.0, end);
        // Curtains hang from the base of the cloud, blown into streaks.
        let height = climb * max(middle, 0.0) / scene.clouds.z;
        let bearing = atan2(heading.x, heading.y);
        let slanted = bearing * 5.0 + height * 0.07;
        let drawn = textureSampleLevel(pattern, tiled, vec2f(slanted, 0.31 + height * 0.02), 0.0).z;
        // They cannot be told apart from inside.
        let streak = mix(0.5, drawn, smoothstep(1.0, 2.5, middle / shower.z));
        let falling = 1.0 - smoothstep(0.85, 1.3, height + (streak - 0.5) * 0.15);
        depth += shower.w * chord * square / (shower.z * shower.z)
            * (0.55 + 0.9 * streak) * falling;
    }
    return exp(-depth);
}

/// Colour of whatever is `reach` metres away once seen through the air.
fn through_air(colour: vec3f, direction: vec3f, reach: f32) -> vec3f {
    let air = air_to(direction, reach);
    return colour * air.a + air.rgb;
}

/// Light added by the air up to a distance, then part of the light it lets
/// through.
fn air_to(direction: vec3f, reach: f32) -> vec4f {
    let air = veil(direction);
    let clear = exp(-scene.haze.x * min(reach, HAZE_TOP / max(direction.z, 1e-4)));
    let rain = through_rain(direction, reach);
    let wet = mix(air, grey_sky(), 0.7) * 0.62;
    return vec4f(mix(wet, air * (1.0 - clear), rain), clear * rain);
}

/// Amount of cloud at a place, given from the eyes, and at a height in the
/// layer from 0 to 1. `fine` adds the small shapes.
fn cloud(at: vec2f, level: f32, fine: bool) -> f32 {
    let place = at + scene.clouds.xy;
    // Large clear and covered areas.
    let field = textureSampleLevel(pattern, tiled, place / CLOUD_FIELD, 0.0).w;
    var cover = scene.sun_colour.w;
    // An almost clear or covered sky is even, a half covered one is not.
    cover += (field - 0.5) * 1.2 * cover * (1.0 - cover);
    for (var i = 0u; i < SHOWERS; i++) {
        let shower = scene.showers[i];
        if (shower.z > 0.0) {
            let away = length(at - shower.xy) / shower.z + (field - 0.5) * 1.1;
            cover = max(cover, 1.12 * (1.0 - smoothstep(0.6, 2.3, away)));
        }
    }
    let coordinates = vec3f(place / CLOUD_SHAPE, level * CLOUD_DEPTH / CLOUD_SHAPE);
    let shape = textureSampleLevel(volume, tiled, coordinates, 0.0);
    // Flat below, round above; thin clouds do not climb high.
    let profile = smoothstep(0.0, 0.08, level) * (1.0 - smoothstep(0.25 + 0.6 * cover, 0.45 + 0.65 * cover, level));
    var amount = shape.x * 0.75 + shape.y * 0.25 - (1.0 - cover) * 0.86 - 0.10 + 0.32 * cover;
    amount = clamp(amount * 2.6, 0.0, 1.0) * profile;
    if (fine && amount > 0.0) {
        let small = textureSampleLevel(volume, tiled, coordinates * 5.0 + 0.37, 0.0).z;
        amount = clamp(amount - (1.0 - small) * 0.42 * (1.0 - amount * 0.7), 0.0, 1.0);
    }
    return amount;
}

/// Part of the direct light left by the clouds above a place on the water.
fn cloud_shade(at: vec2f) -> f32 {
    if (scene.sun.z < 0.05) {
        return 1.0;
    }
    let above = at + scene.sun.xy / scene.sun.z * (scene.clouds.z + 250.0);
    return 1.0 - 0.8 * smoothstep(0.05, 0.6, cloud(above, 0.2, false));
}

/// Distance to calm water, or a negative number towards the sky.
fn distance_to_water(direction: vec3f) -> f32 {
    let bend = dot(direction.xy, direction.xy) / (2.0 * EARTH);
    let square = direction.z * direction.z - 4.0 * bend * scene.forward.w;
    if (direction.z >= 0.0 || square < 0.0) {
        return -1.0;
    }
    return 2.0 * scene.forward.w / (sqrt(square) - direction.z);
}

/// Lowers what is far away, as the earth is round.
fn curved(at: vec3f) -> vec3f {
    return vec3f(at.xy, at.z - dot(at.xy, at.xy) / (2.0 * EARTH));
}

fn on_screen(at: vec3f) -> vec4f {
    return vec4f(dot(at, scene.right.xyz) / scene.right.w,
        dot(at, scene.up.xyz) / scene.up.w,
        NEAR,
        dot(at, scene.forward.xyz));
}

/// From light to the values sent to the screen: bright parts lose their
/// colour slowly, as on a film. A little grain hides the steps between dark
/// shades.
fn encode(colour: vec3f, pixel: vec2f) -> vec4f {
    let x = max(colour, vec3f(0.0)) * 0.82;
    // The eye gets used to the dark.
    let dark = 0.03 + 0.17 * scene.sun.w;
    let film = x * (2.51 * x + dark) / (x * (2.43 * x + 0.59) + 0.14);
    let shown = pow(clamp(film, vec3f(0.0), vec3f(1.0)), vec3f(1.0 / 2.2));
    return vec4f(shown + (hash(pixel) - 0.5) / 255.0, 1.0);
}

// Sky, clouds, sea, rain and haze, worked out for each point of the picture.
// Lengths are in metres; x points east, y north and z up, from the water
// below the eyes. Colours are proportional to light until `encode`.

const WAVES = 28u;
const SHOWERS = 8u;
/// Radius of the earth, a little larger because the air bends light.
const EARTH = 7.4e6;
/// Thickness of the layer of haze.
const HAZE_TOP = 700.0;
const CLOUD_HEIGHT = 1100.0;
/// Size of a pixel of the sea and the sky, drawn smaller than the ships.
/// Inverse of `BACKDROP` in `gpu.rs`.
const COARSE = 1.0 / 0.7;
/// Same as in `mod.rs`.
const PATCH = 4096.0;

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
    zenith: vec4f,
    horizon: vec4f,
    water: vec4f,
    // haze per metre, angle of one pixel, roughness of the sea, foam
    haze: vec4f,
    // movement of the clouds east and north, place of the eyes on the foam
    drift: vec4f,
    // place from the eyes, radius, haze per metre in the middle
    showers: array<vec4f, SHOWERS>,
    // wave vector, slope, phase below the eyes
    waves: array<vec4f, WAVES>,
}

@group(0) @binding(0) var<uniform> scene: Scene;

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) at: vec2f,
}

@vertex
fn background_vertex(@builtin(vertex_index) index: u32) -> Corner {
    let at = vec2f(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0);
    return Corner(vec4f(at, 0.0, 1.0), at);
}

fn hash(p: vec2f) -> f32 {
    var q = fract(vec3f(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec2f) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let low = mix(hash(cell), hash(cell + vec2f(1.0, 0.0)), s.x);
    let high = mix(hash(cell + vec2f(0.0, 1.0)), hash(cell + vec2f(1.0, 1.0)), s.x);
    return mix(low, high, s.y);
}

fn hash2(p: vec2f) -> vec2f {
    var q = fract(vec3f(p.xyx) * vec3f(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.xx + q.yz) * q.zy);
}

/// Two noises over the water that repeat every `PATCH` metres. `size` is the
/// size of their grain and must divide `PATCH`.
fn water_noise(at: vec2f, size: f32) -> vec2f {
    let cells = PATCH / size;
    let p = (at + scene.drift.zw) / size;
    let cell = floor(p);
    let f = p - cell;
    let s = f * f * (3.0 - 2.0 * f);
    let a = cell - cells * floor(cell / cells);
    let b = cell + 1.0 - cells * floor((cell + 1.0) / cells);
    let low = mix(hash2(a), hash2(vec2f(b.x, a.y)), s.x);
    let high = mix(hash2(vec2f(a.x, b.y)), hash2(b), s.x);
    return mix(low, high, s.y);
}

/// Sky without clouds or stars.
fn clear_sky(direction: vec3f) -> vec3f {
    let up = max(direction.z, 0.0);
    let towards = max(dot(direction, scene.sun.xyz), 0.0);
    let base = mix(scene.horizon.rgb, scene.zenith.rgb, 1.0 - exp(-4.0 * up));
    // The sky is brighter and warmer around the sun, most of all when low.
    let glow = pow(towards, 6.0) * 0.22 + pow(towards, 60.0) * 0.35;
    let warmth = scene.horizon.rgb * vec3f(1.15, 0.95, 0.7);
    return base + warmth * glow * exp(-3.0 * up) + scene.sun_colour.rgb * glow * 0.35;
}

fn sky(direction: vec3f) -> vec3f {
    var colour = clear_sky(direction);
    let up = max(direction.z, 0.0);

    if (scene.sun.w > 0.0 && up > 0.0) {
        let cell = direction.xy / (1.0 + up) * 420.0;
        let seed = hash(floor(cell));
        let spot = 1.0 - smoothstep(0.0, 0.32, length(fract(cell) - 0.5));
        colour += step(0.991, seed) * spot * (seed - 0.99) * 60.0 * scene.sun.w * min(up * 4.0, 1.0);
    }
    let disc = smoothstep(0.99998, 0.999985, dot(direction, scene.sun.xyz));
    colour += scene.sun_colour.rgb * disc * 4.0;

    // Clouds lie on a flat layer; far ones melt into the haze.
    let place = direction.xy / (up + 0.06) * CLOUD_HEIGHT + scene.drift.xy;
    var thickness = 0.0;
    var size = 0.55;
    var p = place / 1500.0;
    for (var i = 0; i < 5; i++) {
        thickness += noise(p) * size;
        size *= 0.5;
        p = p * 2.07 + vec2f(17.3, 9.1);
    }
    let cover = smoothstep(1.0 - scene.sun_colour.w, 1.35 - scene.sun_colour.w, thickness);
    let grey = 0.75 * scene.horizon.rgb + 0.25 * scene.zenith.rgb;
    let lit = grey * 1.05 + scene.sun_colour.rgb * 0.22;
    let cloud = mix(lit, grey * 0.72, smoothstep(0.3, 1.0, cover));
    return mix(colour, cloud, cover * smoothstep(0.0, 0.12, up) * 0.9);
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
        let chord = clamp(middle + half, 0.0, end) - clamp(middle - half, 0.0, end);
        // Rain thins out towards the top of the cloud, and streaks vary.
        let height = climb * max(middle, 0.0) / CLOUD_HEIGHT;
        let across_rain = atan2(heading.x, heading.y);
        let streak = 0.8 + 0.4 * noise(vec2f(across_rain * 60.0, height));
        let top = 0.8 + 0.5 * noise(vec2f(across_rain * 9.0, 3.0));
        let falling = 1.0 - smoothstep(0.0, top * half / shower.z, height);
        depth += shower.w * chord * square / (shower.z * shower.z) * streak * falling;
    }
    return exp(-depth);
}

/// Colour of whatever is `reach` metres away once seen through the air.
fn through_air(colour: vec3f, direction: vec3f, reach: f32) -> vec3f {
    let flat_direction = normalize(vec3f(direction.xy, 0.0) + vec3f(0.0, 0.0, 1e-4));
    let veil = clear_sky(flat_direction);
    let clear = exp(-scene.haze.x * min(reach, HAZE_TOP / max(direction.z, 1e-4)));
    let rain = through_rain(direction, reach);
    return mix(veil * 0.62, mix(veil, colour, clear), rain);
}

fn sea(direction: vec3f, reach: f32) -> vec3f {
    let at = direction.xy * reach;
    let flat_direction = normalize(direction.xy);
    // Size of a pixel on the water. Waves shorter than that are averaged.
    let width = reach * scene.haze.y * COARSE;
    let depth = width / max(-direction.z, 1e-4);

    // Bends the crests and makes groups, or the sum of a few regular waves
    // looks like a cloth.
    let bend = water_noise(at, 64.0) - 0.5;
    let ruffle = water_noise(at, 8.0) - 0.5;
    let bent = at + bend * 26.0 + ruffle * 3.0;
    let gust = 0.55 + 0.9 * water_noise(at, 32.0).x;

    var slope = vec2f(0.0);
    var lost = scene.haze.z;
    var crest = 0.0;
    for (var i = 0u; i < WAVES; i++) {
        let wave = scene.waves[i];
        let size = length(wave.xy);
        // Waves come from the longest to the shortest, all equally steep:
        // once one is smaller than a pixel, so are the next.
        if (size * width > 4.0) {
            lost += 0.5 * wave.z * wave.z * f32(WAVES - i);
            break;
        }
        let along = dot(wave.xy, flat_direction) * depth;
        let across = (wave.x * flat_direction.y - wave.y * flat_direction.x) * width;
        let kept = exp(-0.35 * (along * along + across * across));
        let phase = dot(wave.xy, bent) + wave.w;
        slope += wave.xy / size * wave.z * kept * gust * cos(phase);
        crest += kept * sin(phase) * step(f32(i), 9.0);
        lost += 0.5 * wave.z * wave.z * (1.0 - kept * kept);
    }

    var normal = normalize(vec3f(-slope, 1.0));
    // Slopes facing away cannot be seen.
    let facing = max(dot(normal, -direction), 0.02);
    let spread = sqrt(lost);
    let mirror = 0.02 + 0.98 * pow(1.0 - facing, 5.0 * exp(-2.69 * spread))
        / (1.0 + 22.7 * pow(spread, 1.5));
    var bounced = reflect(direction, normal);
    // Rough water reflects a higher part of the sky than a mirror would.
    bounced.z = abs(bounced.z) + spread * 0.9;
    bounced = normalize(bounced);
    let overcast = mix(vec3f(1.0), vec3f(0.92), scene.sun_colour.w);
    var colour = mix(scene.water.rgb, clear_sky(bounced) * overcast, mirror);

    // Reflection of the sun on the facets that happen to face it.
    if (scene.sun.z > 0.0) {
        let half = normalize(scene.sun.xyz - direction);
        let missing = -half.xy / half.z - slope;
        let variance = lost + 0.0004;
        let chance = exp(-dot(missing, missing) / (2.0 * variance)) / (6.283 * variance);
        let shine = chance * mirror_at(dot(half, -direction)) / (4.0 * pow(half.z, 4.0) * facing);
        colour += scene.sun_colour.rgb * min(shine * 0.8, 3.0) * (1.0 - 0.6 * scene.sun_colour.w);
    }

    // White horses on the highest crests.
    let level = 2.236 * sqrt(max(-2.0 * log(4.0 * scene.haze.w + 1e-6), 0.0));
    let near = exp(-depth * 0.03);
    var sharp = 0.0;
    if (crest * 1.3 > level && near > 0.01) {
        let patches = water_noise(at, 4.0).x * 0.6 + water_noise(at, 1.0).x * 0.4;
        sharp = smoothstep(level, level + 1.2, crest * (0.7 + 0.6 * patches))
            * (0.35 + 0.65 * smoothstep(0.35, 0.6, patches));
    }
    let foam = mix(scene.haze.w, sharp, near);
    let white = 0.55 * scene.horizon.rgb + 0.35 * scene.sun_colour.rgb;
    return mix(colour, white, clamp(foam, 0.0, 0.85));
}

fn mirror_at(facing: f32) -> f32 {
    return 0.02 + 0.98 * pow(1.0 - clamp(facing, 0.0, 1.0), 5.0);
}

/// Distance to the water, or a negative number towards the sky.
fn distance_to_water(direction: vec3f) -> f32 {
    let bend = dot(direction.xy, direction.xy) / (2.0 * EARTH);
    let square = direction.z * direction.z - 4.0 * bend * scene.forward.w;
    if (direction.z >= 0.0 || square < 0.0) {
        return -1.0;
    }
    return 2.0 * scene.forward.w / (sqrt(square) - direction.z);
}

/// From light to the values sent to the screen, with a little grain that
/// hides the steps between dark shades.
fn encode(colour: vec3f, pixel: vec2f) -> vec4f {
    let soft = colour / (1.0 + max(colour - 0.8, vec3f(0.0)));
    let shown = pow(clamp(soft, vec3f(0.0), vec3f(1.0)), vec3f(1.0 / 2.2));
    return vec4f(shown + (hash(pixel) - 0.5) / 255.0, 1.0);
}

@fragment
fn background_fragment(corner: Corner) -> @location(0) vec4f {
    let direction = normalize(scene.forward.xyz
        + scene.right.xyz * corner.at.x * scene.right.w
        + scene.up.xyz * corner.at.y * scene.up.w);
    let reach = distance_to_water(direction);
    var colour: vec3f;
    if (reach < 0.0) {
        colour = through_air(sky(direction), direction, 1e6);
    } else {
        colour = through_air(sea(direction, reach), direction, reach);
    }
    return encode(colour, corner.position.xy);
}

// Copy of a finished picture, enlarged when needed.

@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;

@fragment
fn copy_fragment(corner: Corner) -> @location(0) vec4f {
    let at = vec2f(0.5 + 0.5 * corner.at.x, 0.5 - 0.5 * corner.at.y);
    return textureSampleLevel(picture, smooth_sampler, at, 0.0);
}

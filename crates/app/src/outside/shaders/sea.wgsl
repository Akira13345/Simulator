// The sea, a net of points spread over the part of the water in sight, and
// the wakes, drawn again over it with more detail.

/// Points of the net, across then away. Same as in `gpu.rs`.
const NET = vec2u(320u, 288u);
/// Points of each wake, across then along. Same as in `gpu.rs`.
const WAKE_NET = vec2u(17u, 81u);
/// Points across each square of waves.
const TEXELS = 256.0;
/// Length of a wake, compared with the ship.
const WAKE_LENGTH = 9.0;

struct SeaCorner {
    @builtin(position) position: vec4f,
    // on calm water, from the eyes
    @location(0) at: vec2f,
    // once raised by the waves and lowered by the curve of the earth
    @location(1) raised: vec3f,
    // from the track of the ship, to starboard and behind the bow; metres
    @location(2) track: vec2f,
    // half beam, length, strength, speed
    @location(3) @interpolate(flat) wake: vec4f,
    @location(4) @interpolate(flat) ahead: vec2f,
    // light added by the air, then part that it lets through
    @location(5) air: vec4f,
    // strength of the waves, light left by the clouds, rain
    @location(6) weather: vec3f,
}

/// What changes slowly over the water is worked out once for each point.
fn sea_corner(at: vec2f, spacing: f32) -> SeaCorner {
    let place = raised(at, spacing);
    let reach = length(place);
    var out: SeaCorner;
    out.position = on_screen(place);
    out.at = at;
    out.raised = place;
    out.track = vec2f(1e6);
    out.wake = vec4f(1.0, 1.0, 0.0, 1.0);
    out.ahead = vec2f(0.0, 1.0);
    out.air = air_to(place / reach, reach);
    out.weather = vec3f(group_strength(at), cloud_shade(at), rain_on(at));
    return out;
}

/// Waves come in groups: some places are rougher than others.
fn group_strength(at: vec2f) -> f32 {
    var strength = 1.0;
    for (var i = 0; i < 4; i++) {
        let wave = scene.groups[i];
        strength += wave.w * sin(dot(wave.xy, at) + wave.z);
    }
    return strength;
}

/// Place of a point of the water once moved by the waves longer than twice
/// `spacing`.
fn raised(at: vec2f, spacing: f32) -> vec3f {
    var moved = vec3f(0.0);
    for (var i = 0u; i < 3u; i++) {
        let cascade = scene.cascades[i];
        let blur = log2(max(spacing * TEXELS / cascade.z, 1.0));
        moved += textureSampleLevel(shapes, tiled, (at + cascade.xy) / cascade.z, i, blur).xyz;
    }
    moved *= group_strength(at);
    return curved(vec3f(at + moved.xy, moved.z - scene.forward.w));
}

@vertex
fn sea_vertex(@builtin(vertex_index) index: u32) -> SeaCorner {
    let part = vec2f(vec2u(index % NET.x, index / NET.x)) / vec2f(NET - 1u);
    let bearing = scene.fan.x + scene.fan.y * (part.x * 2.0 - 1.0);
    let heading = vec2f(sin(bearing), cos(bearing));
    let horizon = sqrt(2.0 * EARTH * scene.forward.w);
    // Evenly spread angles below the horizon; the last row lies beyond it.
    let dip = scene.fan.z + (scene.fan.w - scene.fan.z) * part.y;
    let across = distance_to_water(vec3f(heading * cos(dip), -sin(dip)));
    let away = select(across * cos(dip), horizon, across < 0.0);
    let reach = select(min(away, horizon), horizon * 1.1, index < NET.x);
    let step_angle = (scene.fan.w - scene.fan.z) / f32(NET.y);
    let spacing = max(reach * scene.fan.y * 2.0 / f32(NET.x),
        reach * reach / scene.forward.w * step_angle);
    let at = heading * reach;
    return sea_corner(at, spacing);
}

fn mirror_at(facing: f32) -> f32 {
    return 0.02 + 0.98 * pow(1.0 - clamp(facing, 0.0, 1.0), 5.0);
}

/// What a wake adds to the water: slope, then foam, then smoothness.
fn wake_at(track: vec2f, wake: vec4f, ahead: vec2f, pattern_here: vec4f) -> vec4f {
    let half_beam = wake.x;
    let across = abs(track.x);
    let behind = track.y;
    let astern = max(behind - wake.y, 0.0);
    let side = sign(track.x);
    let starboard = vec2f(ahead.y, -ahead.x);

    // Water broken by the hull then by the propeller.
    let core = half_beam * (0.95 + 0.25 * sqrt(astern / wake.y));
    let inside = smoothstep(core * 1.15, core * 0.7, across);
    let age = exp(-astern / (wake.y * 1.1));
    let boil = inside * step(0.5, astern) * age;
    let along_hull = exp(-abs(across - half_beam * 1.03) / (0.6 + 0.10 * half_beam))
        * smoothstep(-0.02 * wake.y, 0.04 * wake.y, behind) * smoothstep(wake.y * 1.1, wake.y * 0.8, behind)
        * (0.35 + 0.65 * exp(-behind / (0.22 * wake.y)));
    var foam = max(boil * 0.95, along_hull * 0.9);

    // Waves that leave the bow and the stern in a wedge of 19.5 degrees.
    let speed = max(wake.w, 0.5);
    let length = 4.19 * speed * speed / 9.81;
    var slope = vec2f(0.0);
    for (var i = 0; i < 2; i++) {
        let since = behind - f32(i) * wake.y * 0.92;
        if (since <= 0.0) {
            continue;
        }
        let edge = half_beam * select(0.7, 0.5, i == 1) + 0.345 * since;
        let width = min(2.0, half_beam * 0.2) + 0.07 * since + half_beam * 0.25;
        let near = (across - edge) / width;
        let arm = exp(-near * near) * pow(1.0 + since / (2.0 * half_beam), -0.45);
        // The crests lie at 35 degrees from the track.
        let normal = normalize(starboard * side * 0.82 + ahead * 0.57);
        let phase = (across * 0.82 - since * 0.57) * TAU / length;
        slope += normal * cos(phase) * arm * 0.30;
        let first = exp(-since / (0.16 * wake.y)) * (1.0 - 0.45 * f32(i))
            * smoothstep(0.0, 0.05 * wake.y, since);
        foam = max(foam, 1.2 * arm * first * smoothstep(0.25, 0.6, pattern_here.y));
    }
    let slick = inside * step(0.0, astern) * exp(-astern / (wake.y * 4.5));
    return vec4f(slope * wake.z, foam * wake.z, slick * wake.z);
}

/// Strength of the rain falling on a place, from 0 to 1.
fn rain_on(at: vec2f) -> f32 {
    var rain = 0.0;
    for (var i = 0u; i < SHOWERS; i++) {
        let shower = scene.showers[i];
        let away = length(at - shower.xy) / max(shower.z, 1.0);
        rain = max(rain, shower.w * 600.0 * clamp(1.0 - away * away, 0.0, 1.0));
    }
    return min(rain, 1.0);
}

/// Colour of the water before the air changes it.
fn water_colour(corner: SeaCorner) -> vec3f {
    let at = corner.at;
    let reach = length(corner.raised);
    let direction = corner.raised / reach;

    var slope = vec2f(0.0);
    var squares = 0.0;
    var crest = 0.0;
    var old_crest = 0.0;
    var height = 0.0;
    for (var i = 0u; i < CASCADES; i++) {
        let cascade = scene.cascades[i];
        let place = (at + cascade.xy) / cascade.z;
        let here = textureSample(slopes, tiled, place, i);
        slope += here.xy;
        squares += max(here.z - dot(here.xy, here.xy), 0.0);
        if (i < 2u) {
            old_crest += here.w;
            let shape = textureSample(shapes, tiled, place, i);
            height += shape.z;
            crest += shape.w;
        }
    }
    let strength = corner.weather.x;
    // Two sizes of the pattern, far enough apart to hide that they repeat.
    let far_pattern = textureSample(pattern, tiled, (at + scene.cascades[1].xy) / (scene.cascades[1].z * 2.0));
    let near_pattern = textureSample(pattern, tiled, (at + scene.cascades[2].xy) / scene.cascades[2].z);
    // Gusts leave darker and lighter patches.
    let gust = strength * (0.8 + 0.4 * far_pattern.y);
    slope *= gust;
    var lost = scene.haze.z + squares * 0.5 * gust * gust;

    var made = vec4f(0.0);
    if (corner.wake.z > 0.0) {
        made = wake_at(corner.track, corner.wake, corner.ahead, far_pattern);
    }
    slope = slope * (1.0 - 0.55 * made.w) + made.xy;
    lost *= 1.0 - 0.6 * made.w;

    // Drops roughen the water.
    lost += 0.03 * corner.weather.z;

    let normal = normalize(vec3f(-slope, 1.0));
    // Slopes facing away cannot be seen.
    let facing = max(dot(normal, -direction), 0.03);
    let spread = sqrt(lost);
    let mirror = 0.02 + 0.98 * pow(1.0 - facing, 5.0 * exp(-2.69 * spread))
        / (1.0 + 22.7 * pow(spread, 1.5));
    var bounced = reflect(direction, normal);
    // Rough water reflects a higher part of the sky than a mirror would.
    bounced.z = abs(bounced.z) + spread * 0.75;
    bounced = normalize(bounced);
    var reflected = sky_at(bounced, 2.0 + 5.0 * smoothstep(0.0, 0.3, spread)).rgb;
    let ship = mirrored(corner.raised, bounced, spread);
    let around = mix(mix(scene.horizon.rgb, scene.zenith.rgb, 0.4), grey_sky(), dullness());
    reflected = mix(reflected, ship.rgb * around * 0.6, ship.a);

    let shade = corner.weather.y;
    let clear = sun_on_water(corner.raised);
    let sun = sunlight() * shade * clear;
    let day = 0.45 + 0.55 * shade * (0.45 + 0.55 * clear);
    // Light that crossed a crest comes out green.
    let through = clamp(height * strength / (scene.haze.w * 0.5 + 0.4), 0.0, 1.5);
    let against = pow(max(dot(direction.xy, normalize(scene.sun.xy + 1e-5)), 0.0), 3.0);
    let body = scene.water.rgb * day * (1.0 + 0.35 * through)
        + vec3f(0.010, 0.070, 0.058) * sun * through * (0.18 + 0.9 * against) * (1.0 - facing);
    var colour = mix(body, reflected, mirror);

    // Reflection of the sun on the facets that happen to face it.
    if (scene.sun.z > 0.0) {
        let half = normalize(scene.sun.xyz - direction);
        let missing = -half.xy / half.z - slope;
        let variance = lost * 0.8 + 0.0006;
        let chance = exp(-dot(missing, missing) / (2.0 * variance)) / (6.283 * variance);
        let shine = chance * mirror_at(dot(half, -direction)) / (4.0 * pow(half.z, 4.0) * facing);
        colour += sun * min(shine, 9.0);
    }

    // White horses: fresh foam on the crests that break, then threads that
    // stay behind them. Far away only their mean is seen.
    let usual = scene.clouds.w;
    let level = usual * sqrt(max(-2.0 * log(3.4 * scene.water.w + 1e-7), 0.0));
    let breaking = crest * gust - level + (far_pattern.x - 0.5) * usual * 1.0;
    let behind = old_crest * gust - level * 0.92 + (far_pattern.y - 0.5) * usual * 1.6;
    // The wind pulls the old foam into streaks.
    let downwind = scene.drift.zw;
    let along = dot(at + scene.cascades[0].xy, downwind);
    let aside = dot(at + scene.cascades[0].xy, vec2f(-downwind.y, downwind.x));
    let pulled = textureSample(pattern, tiled, vec2f(along * 0.22, aside) / 26.0).x;
    let bubbles = textureSample(pattern, tiled, (at + scene.cascades[3].xy) / scene.cascades[3].z).x;
    let texture_near = near_pattern.x * 0.45 + bubbles * 0.25 + far_pattern.x * 0.30;
    let fresh = smoothstep(0.0, usual * 0.7, breaking)
        * smoothstep(0.30, 0.62, texture_near + min(breaking / usual, 1.0) * 0.22);
    let threads = smoothstep(0.0, usual * 1.6, behind)
        * smoothstep(0.40, 0.75, pulled * 0.6 + near_pattern.x * 0.4) * 0.55;
    let detail = exp(-reach * scene.haze.y * reach / scene.forward.w * 0.05);
    let mean_foam = scene.water.w * 1.4 * gust * gust;
    var foam = mix(mean_foam, max(fresh, threads), detail);
    let made_foam = made.z * smoothstep(0.25, 0.75, texture_near + made.z * 0.55);
    foam = clamp(max(foam, made_foam), 0.0, 0.92);
    let above = mix(scene.horizon.rgb, scene.zenith.rgb, 0.4);
    let lit = mix(above, grey_sky(), dullness());
    let white = lit * (0.40 + 0.22 * near_pattern.x + 0.14 * bubbles) + sun * 0.42 * max(dot(normal, scene.sun.xyz) + 0.15, 0.0);
    colour = mix(colour, white, foam);
    return colour;
}

/// Water of the sea or of a wake.
@fragment
fn sea_fragment(corner: SeaCorner) -> @location(0) vec4f {
    let colour = water_colour(corner);
    return encode(colour * corner.air.a + corner.air.rgb, corner.position.xy);
}

@vertex
fn wake_vertex(
    @builtin(vertex_index) index: u32,
    @location(3) right: vec4f,
    @location(4) ahead: vec4f,
    // half beam, length, strength from 0 to 1, bend of the wake per metre
    @location(7) wake: vec4f,
    // speed through the water
    @location(8) pace: vec4f,
) -> SeaCorner {
    let part = vec2f(vec2u(index % WAKE_NET.x, index / WAKE_NET.x)) / vec2f(WAKE_NET - 1u);
    let side = part.x * 2.0 - 1.0;
    // Short pieces along the hull, longer ones behind.
    let behind = (WAKE_LENGTH + 0.06) * wake.y * pow(part.y, 1.8) - 0.06 * wake.y;
    let half_width = wake.x * 1.6 + 4.0 + 0.43 * max(behind, 0.0);
    // More points near the track, where the foam is.
    let across = half_width * sign(side) * pow(abs(side), 1.5);
    let astern = max(behind - wake.y, 0.0);
    let forward = normalize(ahead.xy);
    let starboard = vec2f(forward.y, -forward.x);
    let at = vec2f(right.w, ahead.w) - forward * (behind - 0.5 * wake.y)
        + starboard * (0.5 * wake.w * astern * astern + across);
    let reach = max(length(at), 1.0);
    let spacing = max(reach * reach / scene.forward.w * (scene.fan.w - scene.fan.z) / f32(NET.y),
        reach * scene.fan.y * 2.0 / f32(NET.x));
    var out = sea_corner(at, spacing);
    // Drawn just in front of the same water.
    out.position.z *= 1.004;
    out.track = vec2f(across, behind);
    out.wake = vec4f(wake.xy, wake.z * smoothstep(WAKE_LENGTH, WAKE_LENGTH * 0.4, behind / wake.y), pace.x);
    out.ahead = forward;
    return out;
}

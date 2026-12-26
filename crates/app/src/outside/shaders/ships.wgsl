// Ships, buoys, day shapes and land.

/// How a surface looks. Same numbers as `Material` in `shape.rs`.
const HULL = 1u;
const CONTAINER = 2u;
const GLASS = 3u;
const DECK = 4u;
const RAIL = 5u;
const CABIN = 6u;
const GROUND = 7u;
const CLOTH = 8u;

struct Ship {
    // directions of starboard, ahead and up on board, then the place of the
    // ship from the eyes
    @location(3) right: vec4f,
    @location(4) ahead: vec4f,
    @location(5) up: vec4f,
    // then a number that differs from one ship to the next
    @location(6) paint: vec4f,
    // speed, then number of the shadow map, from 1, or 0
    @location(8) pace: vec4f,
}

struct Corner3 {
    @builtin(position) position: vec4f,
    // from the eyes, once the earth is curved
    @location(0) at: vec3f,
    @location(1) normal: vec3f,
    @location(2) colour: vec3f,
    // place on the face, in metres
    @location(3) place: vec2f,
    @location(4) board: vec3f,
    // part of the sky seen from there
    @location(5) open: f32,
    @location(6) shadow: vec3f,
    // material, shadow map
    @location(7) @interpolate(flat) kind: vec2u,
    // size of the face in metres, number of the ship, whether it faces ahead
    @location(8) @interpolate(flat) face: vec4f,
}

@vertex
fn ship_vertex(
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) colour: vec4f,
    // material, part of the sky in sight, width and height of the face
    @location(9) details: vec4u,
    @location(10) place: vec2f,
    ship: Ship,
) -> Corner3 {
    let middle = vec3f(ship.right.w, ship.ahead.w, ship.up.w);
    let axes = mat3x3f(ship.right.xyz, ship.ahead.xyz, ship.up.xyz);
    var out: Corner3;
    out.at = curved(middle + axes * position);
    out.position = on_screen(out.at);
    out.normal = axes * normal;
    out.colour = pow(mix(ship.paint.rgb, colour.rgb, colour.a), vec3f(2.2));
    out.place = place;
    out.board = position;
    out.open = f32(details.y) / 255.0;
    out.kind = vec2u(details.x, u32(ship.pace.y + 0.5));
    if (out.kind.y > 0u) {
        // Slightly off the surface, which must not shade itself.
        let lifted = vec4f(position + normal * 0.25, 1.0);
        out.shadow = lifted * shadows[out.kind.y - 1u].board;
    }
    let unit = select(0.5, 0.1, details.x == CONTAINER);
    out.face = vec4f(f32(details.z) * unit, f32(details.w) * 0.1, ship.paint.w, normal.y);
    return out;
}

/// 1 inside a band, 0 outside, with edges as soft as the pixels are large.
fn band(x: f32, low: f32, high: f32, pixel: f32) -> f32 {
    let soft = max(pixel, 1e-3);
    let inside = min(x - low, high - x);
    // A band thinner than a pixel only covers part of it.
    return clamp(inside / soft + 0.5, 0.0, 1.0) * min((high - low) / soft, 1.0);
}

/// Lines repeated every `spacing`, `width` wide.
fn lines(x: f32, spacing: f32, width: f32, pixel: f32) -> f32 {
    let from_line = abs(fract(x / spacing + 0.5) - 0.5) * spacing;
    let near = clamp((width * 0.5 - from_line) / max(pixel, 1e-3) + 0.5, 0.0, 1.0)
        * min(width / max(pixel, 1e-3), 1.0);
    return mix(near, width / spacing, smoothstep(0.3, 0.8, pixel / spacing));
}

fn worn(at: vec2f, scale: vec2f, pixel: f32) -> vec4f {
    let level = log2(max(pixel * max(scale.x, scale.y) * 512.0, 1.0));
    return textureSampleLevel(pattern, tiled, at * scale, level);
}

/// Colour of a ship before the air changes it.
fn ship_colour(corner: Corner3) -> vec3f {
    let across = fwidth(corner.place);
    let pixel = max(across.x, across.y);
    let direction = normalize(corner.at);
    var normal = normalize(corner.normal);
    // Faces are seen from both sides; round ones turn away slowly.
    let away = dot(normal, direction);
    normal = select(normalize(normal - direction * max(away, 0.0)), -normal, away > 0.3);
    let kind = corner.kind.x;
    let place = corner.place;

    var colour = corner.colour;
    var glass = 0.0;
    var gloss = 0.35;
    var window = vec2f(0.0);
    if (kind == HULL) {
        let paint = worn(place, vec2f(0.021, 0.034), pixel);
        colour *= 0.90 + 0.22 * paint.z;
        // Seams of the plating, then rust that ran down from the deck.
        let seams = max(lines(place.y, 2.7, 0.05, across.y), lines(place.x, 9.0, 0.05, across.x));
        colour *= 1.0 - 0.22 * seams;
        let streaks = worn(place, vec2f(0.11, 0.006), pixel).y;
        colour = mix(colour, vec3f(0.13, 0.055, 0.025), 0.45 * smoothstep(0.62, 0.85, streaks));
        // Always wet near the water.
        colour *= mix(0.55, 1.0, smoothstep(0.2, 1.6, corner.board.z + paint.y * 0.8));
        gloss = 0.7;
    } else if (kind == CONTAINER) {
        let size = corner.face.xy;
        let edge = min(min(place.x, size.x - place.x), min(place.y, size.y - place.y));
        let frame = 1.0 - band(edge, 0.10, 100.0, pixel);
        if (size.x > 10.0) {
            let folds = cos(place.x * TAU / 0.28) * (1.0 - smoothstep(0.08, 0.2, across.x));
            colour *= 1.0 + 0.24 * folds * (1.0 - frame);
        } else if (size.y > 10.0) {
            let folds = cos(place.y * TAU / 0.28) * (1.0 - smoothstep(0.08, 0.2, across.y));
            colour *= 1.0 + 0.10 * folds * (1.0 - frame);
        } else {
            // Bars that close the doors.
            let from_middle = abs(place.x - size.x * 0.5);
            let bars = max(band(from_middle, 0.28, 0.34, across.x), band(from_middle, 0.80, 0.86, across.x));
            colour = mix(colour, vec3f(0.35), 0.5 * bars);
            colour *= 1.0 - 0.6 * band(from_middle, -1.0, 0.02, across.x);
        }
        let wear = worn(place + corner.board.xz * 0.37, vec2f(0.09, 0.07), pixel);
        // Taken from the place on board, so that no two boxes look the same.
        var spot = corner.board.xz + corner.board.y * 3.1;
        if (size.x > 10.0) {
            spot = corner.board.yz + corner.board.x * 3.1;
        } else if (size.y > 10.0) {
            spot = corner.board.xy + corner.board.z * 3.1;
        }
        let rust = worn(spot, vec2f(0.087, 0.071), pixel).y;
        colour = mix(colour, vec3f(0.16, 0.08, 0.05), 0.4 * smoothstep(0.66, 0.85, rust));
        colour *= (0.88 + 0.24 * wear.z) * (1.0 - 0.18 * frame);
        // Dark joint around each box.
        colour *= 1.0 - 0.6 * (1.0 - band(edge, 0.03, 100.0, pixel));
    } else if (kind == DECK) {
        let wear = worn(corner.board.xy, vec2f(0.043, 0.037), pixel);
        colour *= 0.78 + 0.40 * wear.z;
        colour = mix(colour, vec3f(0.12, 0.065, 0.04), 0.35 * smoothstep(0.6, 0.85, wear.y));
        gloss = 0.15;
    } else if (kind == GLASS) {
        glass = 1.0;
    } else if (kind == CABIN) {
        let spacing = 2.9;
        let count = floor(max(corner.face.x - 0.6, 0.0) / spacing);
        let margin = (corner.face.x - count * spacing) * 0.5;
        let along = (place.x - margin) / spacing;
        let within = fract(along) * spacing;
        let there = band(within, 1.05, 1.85, across.x) * band(place.y, 1.20, 1.90, across.y)
            * step(0.0, along) * step(along, count);
        glass = mix(there, 0.07, smoothstep(0.8, 1.8, pixel));
        window = vec2f(floor(along), floor(corner.board.z / 2.5));
        // Water that dripped from the edge above.
        colour *= 0.93 + 0.10 * worn(place, vec2f(0.13, 0.021), pixel).z;
    } else if (kind == GROUND || kind == CLOTH) {
        gloss = 0.0;
    }

    let above = mix(mix(scene.horizon.rgb, scene.zenith.rgb, 0.4), grey_sky(), dullness());
    // Faces turned down only get what the sea sends back.
    let sky_light = mix(above * 0.42, above, 0.5 + 0.5 * normal.z) * (0.18 + 0.82 * corner.open);
    let direct = sunlight() * cloud_shade(corner.at.xy) * sun_on(corner.kind.y, corner.shadow);
    var facing = max(dot(normal, scene.sun.xyz), 0.0);
    if (kind == CLOTH) {
        // Sails let some light through.
        facing = max(facing, -0.55 * dot(normal, scene.sun.xyz));
    }
    var shown = colour * (sky_light * 0.72 + direct * facing);

    // What shines: the sky in the paint and the glass, then the sun.
    let bounced = reflect(direction, normal);
    let slant = pow(1.0 - max(-dot(direction, normal), 0.0), 5.0);
    let sky = mix(scene.water.rgb * 2.0, clear_sky(bounced), smoothstep(-0.05, 0.08, bounced.z));
    let half = normalize(scene.sun.xyz - direction);
    let shine = direct * pow(max(dot(half, normal), 0.0), 60.0) * 0.5;
    shown += (sky * (0.02 + 0.30 * slant) * corner.open + shine * 0.25) * gloss * (1.0 - glass);
    let pane = vec3f(0.012, 0.016, 0.020) * brightness(above) + sky * (0.10 + 0.75 * slant) + shine * 3.0;
    shown = mix(shown, pane, glass);

    // Cabins are lit at night, with curtains drawn on the side of the bow.
    let night = 1.0 - smoothstep(-0.06, 0.05, scene.sun.z);
    if (kind == CABIN && night > 0.0 && corner.face.w < 0.5) {
        let chance = hash(window * vec2f(1.7, 3.1) + corner.face.z * 91.0 + corner.face.w * 7.0);
        let lit = smoothstep(0.62, 0.66, chance) * (0.5 + chance * 0.5);
        shown += vec3f(1.0, 0.72, 0.40) * 0.12 * glass * lit * night;
    }
    return shown;
}

@fragment
fn ship_fragment(corner: Corner3) -> @location(0) vec4f {
    let reach = length(corner.at);
    let colour = through_air(ship_colour(corner), corner.at / reach, reach);
    return encode(colour, corner.position.xy);
}

/// Railings: the part covered by the bars becomes a number of samples.
@fragment
fn rail_fragment(corner: Corner3) -> @location(0) vec4f {
    let pixel = fwidth(corner.place);
    let bars = max(lines(corner.place.y + 0.02, 0.36, 0.05, pixel.y), lines(corner.place.x, 1.6, 0.06, pixel.x));
    let reach = length(corner.at);
    let colour = through_air(ship_colour(corner), corner.at / reach, reach);
    return vec4f(encode(colour, corner.position.xy).rgb, bars);
}

/// Depth of a ship seen from the sun.
@vertex
fn shadow_vertex(
    @location(0) position: vec3f,
    @location(3) x: vec4f,
    @location(4) y: vec4f,
    @location(5) z: vec4f,
) -> @builtin(position) vec4f {
    let at = vec4f(position, 1.0);
    return vec4f(dot(at, x) * 2.0 - 1.0, 1.0 - dot(at, y) * 2.0, dot(at, z), 1.0);
}

struct Lamp {
    // from the eyes, then intensity divided by the weakest one seen from one
    // metre
    @location(0) at: vec4f,
    @location(1) colour: vec4f,
}

struct LampCorner {
    @builtin(position) position: vec4f,
    // pixels from the middle
    @location(0) from_middle: vec2f,
    @location(1) @interpolate(flat) colour: vec3f,
    // radius in pixels, then opacity
    @location(2) @interpolate(flat) look: vec2f,
}

/// Lights are pulled towards the eyes so that masts and shapes do not hide them.
const PULL = 5.0;

@vertex
fn lamp_vertex(@builtin(vertex_index) index: u32, lamp: Lamp) -> LampCorner {
    var out: LampCorner;
    let at = curved(lamp.at.xyz);
    let reach = length(at);
    let direction = at / reach;
    let water = distance_to_water(direction);
    // How many times brighter than the faintest light that can be seen.
    let power = lamp.at.w * exp(-scene.haze.x * reach) * through_rain(direction, reach)
        / (reach * reach);
    if (power < 1.0 || (water > 0.0 && water < reach * 0.999)) {
        out.position = vec4f(0.0, 0.0, -1.0, 1.0);
        return out;
    }
    let radius = 1.5 + 1.1 * log2(power) / 3.32;
    let corner = vec2f(select(-1.0, 1.0, index == 1u || index == 2u || index == 4u),
        select(-1.0, 1.0, index == 2u || index == 4u || index == 5u));
    out.from_middle = corner * radius * 5.0;
    out.colour = lamp.colour.rgb;
    out.look = vec2f(radius, mix(0.3, 1.0, smoothstep(0.0, 4.0, log2(power))));
    out.position = on_screen(at - direction * min(PULL, reach * 0.5));
    let pixel = scene.haze.y / vec2f(scene.right.w, scene.up.w);
    out.position += vec4f(out.from_middle * pixel * out.position.w, 0.0, 0.0);
    return out;
}

@fragment
fn lamp_fragment(corner: LampCorner) -> @location(0) vec4f {
    let radius = corner.look.x;
    let away = length(corner.from_middle);
    let heart = 1.0 - smoothstep(radius - 0.6, radius + 0.6, away);
    let halo = 0.6 * exp(-1.6 * away / radius) * max(1.0 - away / (radius * 5.0), 0.0);
    let bright = mix(corner.colour, vec3f(1.0), 0.35 * heart * smoothstep(2.5, 5.0, radius));
    // The halo is added to what is behind, the heart covers it.
    return vec4f(bright * max(heart, halo), heart) * corner.look.y;
}

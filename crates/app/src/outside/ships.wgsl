// Ships and their wakes. Shares the scene with `scene.wgsl`.

struct Ship {
    // directions of starboard, ahead and up on board, then the place of the
    // ship from the eyes
    @location(3) right: vec4f,
    @location(4) ahead: vec4f,
    @location(5) up: vec4f,
    @location(6) paint: vec4f,
    // half beam, length, strength from 0 to 1, bend of the wake per metre
    @location(7) wake: vec4f,
}

struct Corner3 {
    @builtin(position) position: vec4f,
    // from the eyes, once the earth is curved
    @location(0) at: vec3f,
    @location(1) normal: vec3f,
    @location(2) colour: vec3f,
    @location(3) height: f32,
}

struct WakeCorner {
    @builtin(position) position: vec4f,
    @location(0) at: vec3f,
    // across from -1 to 1, then distance from the bow in ship lengths
    @location(1) along: vec2f,
    @location(2) strength: f32,
}

/// Nearest distance drawn.
const NEAR = 0.3;
/// Pieces of a wake; `gpu.rs` draws six corners for each.
const WAKE_PIECES = 32.0;
const WAKE_LENGTH = 9.0;

fn curved(at: vec3f) -> vec3f {
    return vec3f(at.xy, at.z - dot(at.xy, at.xy) / (2.0 * EARTH));
}

fn on_screen(at: vec3f) -> vec4f {
    return vec4f(dot(at, scene.right.xyz) / scene.right.w,
        dot(at, scene.up.xyz) / scene.up.w,
        NEAR,
        dot(at, scene.forward.xyz));
}

@vertex
fn ship_vertex(
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) colour: vec4f,
    ship: Ship,
) -> Corner3 {
    let place = vec3f(ship.right.w, ship.ahead.w, ship.up.w);
    let axes = mat3x3f(ship.right.xyz, ship.ahead.xyz, ship.up.xyz);
    let from_eyes = place + axes * position;
    var out: Corner3;
    out.at = curved(from_eyes);
    out.position = on_screen(out.at);
    out.normal = axes * normal;
    out.colour = pow(mix(ship.paint.rgb, colour.rgb, colour.a), vec3f(2.2));
    out.height = from_eyes.z + scene.forward.w;
    return out;
}

@fragment
fn ship_fragment(corner: Corner3) -> @location(0) vec4f {
    let reach = length(corner.at);
    let direction = corner.at / reach;
    // The sea is not in the depth buffer: hide what is under it or behind
    // the horizon.
    let water = distance_to_water(direction);
    if (corner.height < 0.0 || (water > 0.0 && water < reach * 0.999)) {
        discard;
    }
    var normal = normalize(corner.normal);
    normal *= -sign(dot(normal, direction) + 1e-6);
    let sky_light = 0.6 * scene.horizon.rgb + 0.4 * scene.zenith.rgb;
    let sunlight = scene.sun_colour.rgb * max(dot(normal, scene.sun.xyz), 0.0);
    let light = sky_light * (0.62 + 0.38 * normal.z) + sunlight * (1.0 - 0.3 * scene.sun_colour.w);
    return encode(through_air(corner.colour * light, direction, reach), corner.position.xy);
}

@vertex
fn wake_vertex(@builtin(vertex_index) index: u32, ship: Ship) -> WakeCorner {
    let piece = f32(index / 6u);
    let i = index % 6u;
    let side = select(-1.0, 1.0, i == 1u || i == 2u || i == 4u);
    let end = select(0.0, 1.0, i == 2u || i == 4u || i == 5u);
    // Short pieces along the hull, longer ones behind.
    let part = (piece + end) / WAKE_PIECES;
    let lengths = WAKE_LENGTH * part * part;
    let behind = max(lengths - 1.0, 0.0) * ship.wake.y;
    let half_width = ship.wake.x * (min(lengths * 9.0, 1.0) * 1.12 + 0.35 * lengths);
    let turned = ship.wake.w * behind;
    let astern = -ship.ahead.xyz;
    var at = vec3f(ship.right.w, ship.ahead.w, -scene.forward.w)
        + astern * (lengths - 0.49) * ship.wake.y
        + ship.right.xyz * (0.5 * turned * behind + side * half_width);
    at.z = -scene.forward.w + 0.05;
    var out: WakeCorner;
    out.at = curved(at);
    out.position = on_screen(out.at);
    out.along = vec2f(side, lengths);
    out.strength = ship.wake.z;
    return out;
}

@fragment
fn wake_fragment(corner: WakeCorner) -> @location(0) vec4f {
    let reach = length(corner.at);
    let direction = corner.at / reach;
    let water = distance_to_water(direction);
    if (water > 0.0 && water < reach * 0.98 - 5.0) {
        discard;
    }
    let depth = reach * scene.haze.y / max(-direction.z, 1e-4);
    let grain = water_noise(corner.at.xy, 8.0).x * 0.4 + water_noise(corner.at.xy, 2.0).x * 0.6;
    let patches = mix(0.4, smoothstep(0.35, 0.65, grain), exp(-depth * 0.06));
    let across = abs(corner.along.x);
    // Foam is thickest along the edges, then only a smooth trail is left.
    let edge = smoothstep(1.0, 0.8, across) * (0.45 + 0.55 * smoothstep(0.3, 0.85, across));
    let age = exp(-max(corner.along.y - 1.0, 0.0) * 0.55);
    let last = smoothstep(WAKE_LENGTH, WAKE_LENGTH * 0.6, corner.along.y);
    let amount = corner.strength * edge * last * (patches * age + 0.12);
    let white = 0.55 * scene.horizon.rgb + 0.35 * scene.sun_colour.rgb;
    let colour = encode(through_air(white, direction, reach), corner.position.xy);
    return vec4f(colour.rgb, clamp(amount, 0.0, 0.9));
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

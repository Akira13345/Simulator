// Ships, buoys, day shapes, land and lights.

struct Ship {
    // directions of starboard, ahead and up on board, then the place of the
    // ship from the eyes
    @location(3) right: vec4f,
    @location(4) ahead: vec4f,
    @location(5) up: vec4f,
    @location(6) paint: vec4f,
}

struct Corner3 {
    @builtin(position) position: vec4f,
    // from the eyes, once the earth is curved
    @location(0) at: vec3f,
    @location(1) normal: vec3f,
    @location(2) colour: vec3f,
    @location(3) height: f32,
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
    var normal = normalize(corner.normal);
    normal *= -sign(dot(normal, direction) + 1e-6);
    let above = mix(mix(scene.horizon.rgb, scene.zenith.rgb, 0.4), grey_sky(), dullness());
    // Faces turned down only get what the sea sends back.
    let sky_light = mix(above * 0.42, above, 0.5 + 0.5 * normal.z);
    let sun = sunlight() * cloud_shade(corner.at.xy) * max(dot(normal, scene.sun.xyz), 0.0);
    let light = sky_light * 0.72 + sun;
    return encode(through_air(corner.colour * light, direction, reach), corner.position.xy);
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

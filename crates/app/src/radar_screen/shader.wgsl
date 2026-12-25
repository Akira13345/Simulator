// Turns the polar radar picture into the round display.

struct Display {
    // Centre of the video circle and its radius, in pixels.
    centre: vec2f,
    radius: f32,
    // Bearing at the top of the display, in radians.
    top: f32,
    // Own ship from the centre, in radii; y points up.
    own: vec2f,
    // The picture reaches this many times the range scale.
    view_ratio: f32,
    // Cells of the trail grid along the radius of the circle.
    trail_cells: f32,
    // Own ship on the trail grid, in cells.
    trail_own: vec2f,
    // Present time, and longest age shown, in time stamps.
    trail_now: f32,
    trail_age: f32,
    sea: vec4f,
    faint: vec4f,
    bright: vec4f,
    trail: vec4f,
};

@group(0) @binding(0) var<uniform> display: Display;
@group(0) @binding(1) var video: texture_2d<u32>;
@group(0) @binding(2) var trails: texture_2d<u32>;

const TAU: f32 = 6.283185307;
// Brightness from which an echo is drawn at full strength.
const STRONG: u32 = 70u;
// Time stamps start again after this many.
const STAMPS: f32 = 65535.0;

fn turned(p: vec2f, angle: f32) -> vec2f {
    let c = cos(angle);
    let s = sin(angle);
    return vec2f(p.x * c + p.y * s, p.y * c - p.x * s);
}

// Colour of a place without an echo: the sea, or an older trail.
fn background(from_own: vec2f) -> vec4f {
    let size = textureDimensions(trails);
    let place = display.trail_own + turned(from_own, display.top) * display.trail_cells;
    let cell = vec2i(floor(place)) & vec2i(size - 1u);
    let stamp = f32(textureLoad(trails, cell, 0).r);
    let age = (display.trail_now - stamp + STAMPS) % STAMPS;
    if stamp == 0.0 || age >= display.trail_age {
        return display.sea;
    }
    return mix(display.trail, display.sea, 0.85 * age / display.trail_age);
}

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    // One triangle large enough to cover the viewport.
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fragment(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let screen = (position.xy - display.centre) / display.radius;
    let point = vec2f(screen.x, -screen.y);
    if length(point) > 1.0 {
        discard;
    }

    let from_own = point - display.own;
    let size = textureDimensions(video);
    let bearing = atan2(from_own.x, from_own.y) + display.top;
    let turn = fract(bearing / TAU + 1.0);
    let spoke = u32(turn * f32(size.y) + 0.5) % size.y;
    let bin = u32(length(from_own) / display.view_ratio * f32(size.x));
    if bin >= size.x {
        return background(from_own);
    }

    let level = textureLoad(video, vec2u(bin, spoke), 0).r;
    if level >= STRONG {
        return display.bright;
    }
    if level > 0u {
        return display.faint;
    }
    return background(from_own);
}

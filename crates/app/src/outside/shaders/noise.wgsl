// Patterns worked out once at the start. All of them repeat without a seam.

@group(0) @binding(0) var flat_out: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(1) var volume_out: texture_storage_3d<rgba8unorm, write>;

fn scramble(v: vec3u) -> vec3u {
    var p = v * 1664525u + 1013904223u;
    p.x += p.y * p.z;
    p.y += p.z * p.x;
    p.z += p.x * p.y;
    p ^= p >> vec3u(16u);
    p.x += p.y * p.z;
    p.y += p.z * p.x;
    p.z += p.x * p.y;
    return p;
}

fn random(cell: vec3i, period: i32) -> vec3f {
    let wrapped = ((cell % period) + period) % period;
    return vec3f(scramble(vec3u(wrapped) + u32(period) * 7919u) >> vec3u(8u)) / 16777216.0;
}

/// Smooth noise from 0 to 1 that repeats after `period` cells.
fn smooth_noise(p: vec3f, period: i32) -> f32 {
    let cell = floor(p);
    let f = p - cell;
    let s = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var sum = 0.0;
    for (var i = 0; i < 8; i++) {
        let corner = vec3i(i & 1, (i >> 1) & 1, i >> 2);
        let slope = random(vec3i(cell) + corner, period) * 2.0 - 1.0;
        let part = mix(1.0 - s, s, vec3f(corner));
        sum += dot(slope, f - vec3f(corner)) * part.x * part.y * part.z;
    }
    return clamp(0.5 + sum * 0.85, 0.0, 1.0);
}

/// Distance to the nearest of scattered points, from 0 to 1.
fn bubbles(p: vec3f, period: i32) -> f32 {
    let cell = vec3i(floor(p));
    var nearest = 1.0;
    for (var i = 0; i < 27; i++) {
        let next = cell + vec3i(i % 3, i / 3 % 3, i / 9) - 1;
        let away = vec3f(next) + random(next, period) - p;
        nearest = min(nearest, dot(away, away));
    }
    return sqrt(nearest);
}

fn layered(p: vec3f, period: i32, count: i32) -> f32 {
    var sum = 0.0;
    var size = 0.5;
    var scale = 1;
    for (var i = 0; i < count; i++) {
        sum += (smooth_noise(p * f32(scale * period), scale * period) - 0.5) * size * 2.0;
        size *= 0.5;
        scale *= 2;
    }
    return clamp(0.5 + sum * 0.8, 0.0, 1.0);
}

/// Foam, two soft noises, then the large areas of clouds.
@compute @workgroup_size(8, 8)
fn draw_pattern(@builtin(global_invocation_id) id: vec3u) {
    let size = vec2f(textureDimensions(flat_out));
    let p = (vec2f(id.xy) + 0.5) / size;
    // Foam is a net of threads around holes of all sizes.
    let bend = vec2f(layered(vec3f(p, 0.3), 6, 3), layered(vec3f(p, 0.7), 6, 3)) - 0.5;
    let q = p + bend * 0.07;
    var foam = 0.0;
    var part = 0.5;
    for (var i = 0; i < 3; i++) {
        let cells = 9 << u32(i);
        foam += part * smoothstep(0.25, 0.85, bubbles(vec3f(q, 0.5) * f32(cells), cells));
        part *= 0.6;
    }
    let soft = layered(vec3f(p, 0.2), 4, 6);
    let fine = layered(vec3f(p, 0.6), 24, 4);
    let field = layered(vec3f(p, 0.9), 3, 4);
    textureStore(flat_out, id.xy, 0, vec4f(foam, soft, fine, smoothstep(0.2, 0.8, field)));
}

@compute @workgroup_size(4, 4, 4)
fn draw_volume(@builtin(global_invocation_id) id: vec3u) {
    let size = vec3f(textureDimensions(volume_out));
    let p = (vec3f(id) + 0.5) / size;
    var heaps = 0.0;
    var part = 0.62;
    for (var i = 0; i < 3; i++) {
        let cells = 6 << u32(i);
        heaps += part * (1.0 - bubbles(p * f32(cells), cells));
        part *= 0.45;
    }
    let smoke = layered(p, 4, 4);
    // Smoke, swollen by round heaps.
    let body = clamp(smoke * 0.75 + heaps * 0.55 - 0.12, 0.0, 1.0);
    let small = 0.65 * (1.0 - bubbles(p * 14.0, 14)) + 0.35 * (1.0 - bubbles(p * 28.0, 28));
    textureStore(volume_out, id, vec4f(body, heaps, small, 1.0));
}

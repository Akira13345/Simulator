// Sky, clouds and curtains of rain, all around the eyes, on a flat picture:
// the bearing runs across, and the height above the horizon up. It is slow to
// work out but changes slowly: a few columns are drawn at a time.

struct Slice {
    // first column to draw
    start: vec4u,
}

@group(1) @binding(0) var sky_out: texture_storage_2d_array<rgba16float, write>;
@group(1) @binding(1) var<uniform> slice: Slice;

const STEPS = 72;

/// Light sent towards the eyes by small drops, for the cosine of the angle
/// from the sun: mostly straight on, a little back.
fn lobe(towards: f32, g: f32) -> f32 {
    return (1.0 - g * g) / pow(1.0 + g * g - 2.0 * g * towards, 1.5);
}

/// Colour of the clouds, then part of the light from behind that goes through.
fn clouds(direction: vec3f, grain: f32) -> vec4f {
    let up = max(direction.z, 0.002);
    let base = scene.clouds.z;
    // Distance at which the ray reaches a height, as the earth is round.
    let reaches = EARTH * (sqrt(up * up + 2.0 * vec2f(base, base + CLOUD_DEPTH) / EARTH) - up);
    let first = reaches.x;
    let last = min(reaches.y, first + 16000.0);
    let stride = (last - first) / f32(STEPS);

    let towards = dot(direction, scene.sun.xyz);
    let phase = 0.62 * lobe(towards, 0.55) + 0.38 * lobe(towards, -0.25);
    let light = scene.sun_colour.rgb * (0.55 + 0.45 * phase);
    let above = mix(scene.zenith.rgb, scene.horizon.rgb, 0.55) + scene.sun_colour.rgb * 0.05;
    let sun_step = normalize(scene.sun.xyz + vec3f(0.0, 0.0, 0.12));

    var colour = vec3f(0.0);
    var clear = 1.0;
    for (var i = 0; i < STEPS; i++) {
        let reach = first + (f32(i) + 0.25 + 0.5 * grain) * stride;
        let height = direction.z * reach + reach * reach * (1.0 - up * up) / (2.0 * EARTH);
        let level = (height - base) / CLOUD_DEPTH;
        let at = direction.xy * reach;
        let amount = cloud(at, level, true);
        if (amount <= 0.0) {
            continue;
        }
        // What the light crosses before getting there.
        var crossed = 0.0;
        for (var j = 0; j < 4; j++) {
            let away = 70.0 * f32((j + 1) * (j + 1));
            let p = vec3f(at, height) + sun_step * away;
            let p_level = (p.z - base) / CLOUD_DEPTH;
            if (p_level < 1.0) {
                crossed += cloud(p.xy, p_level, false) * 70.0 * f32(2 * j + 1);
            }
        }
        let thick = crossed * 0.011;
        // Light that bounced several times goes further.
        let direct = exp(-thick) * 0.72 + exp(-thick * 0.22) * 0.34;
        let soft = above * (0.42 + 0.58 * clamp(level * 1.6, 0.0, 1.0)) * exp(-thick * 0.10);
        // Folds under the base, all that is left to see when it is covered.
        let fold = textureSampleLevel(pattern, tiled, (at + scene.clouds.xy) / 6400.0, 0.0).y;
        let lit = (light * direct + soft) * (0.62 + 0.76 * fold);
        let kept = exp(-amount * 0.012 * stride);
        colour += clear * (1.0 - kept) * lit;
        clear *= kept;
        if (clear < 0.02) {
            clear = 0.0;
            break;
        }
    }
    return vec4f(colour, clear);
}

@compute @workgroup_size(8, 8)
fn draw_sky(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(sky_out);
    let at = (vec2f(f32(id.x + slice.start.x), f32(id.y)) + 0.5) / vec2f(size);
    let bearing = at.x * TAU;
    let height = at.y * at.y * TAU / 4.0;
    let direction = vec3f(sin(bearing) * cos(height), cos(bearing) * cos(height), sin(height));

    var colour = clear_sky(direction);
    // Thin veils of ice, far above the other clouds.
    let place = direction.xy / (direction.z + 0.08) * 9000.0 + scene.clouds.xy * 0.4;
    let bent = place + (textureSampleLevel(pattern, tiled, place / 52000.0, 0.0).yz - 0.5) * 9000.0;
    let ice = textureSampleLevel(pattern, tiled, bent * vec2f(1.0, 0.32) / 30000.0, 0.0).y;
    let wisps = textureSampleLevel(pattern, tiled, bent * vec2f(1.0, 0.18) / 9000.0, 0.0).y;
    let thin = smoothstep(0.52, 0.95, ice * 0.7 + wisps * 0.42) * smoothstep(0.02, 0.25, direction.z)
        * min(scene.sun_colour.w * 1.6, 0.6);
    let white = scene.horizon.rgb * 0.8 + scene.sun_colour.rgb * 0.35;
    colour = mix(colour, white, thin * 0.6);

    let grain = hash(vec2f(f32(id.x + slice.start.x), f32(id.y)));
    let layer = clouds(direction, grain);
    // Far clouds melt into the haze.
    let far = smoothstep(0.0, 0.10, direction.z);
    let kept = mix(1.0, layer.a, far);
    colour = colour * kept + layer.rgb * far;

    let seen = through_air(colour, direction, 1e6);
    let haze = exp(-scene.haze.x * HAZE_TOP / max(direction.z, 1e-3));
    let open = kept * (1.0 - thin * 0.5) * haze * through_rain(direction, 1e6)
        * (1.0 - 0.98 * dullness());
    textureStore(sky_out, vec2u(id.x + slice.start.x, id.y), 0, vec4f(seen, open));
}

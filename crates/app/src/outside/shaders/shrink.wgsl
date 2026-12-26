// Each level of a texture is the average of the one before.

@group(0) @binding(0) var large: texture_2d_array<f32>;
@group(0) @binding(1) var small: texture_storage_2d_array<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn shrink(@builtin(global_invocation_id) id: vec3u) {
    if (any(id.xy >= textureDimensions(small))) {
        return;
    }
    let at = id.xy * 2u;
    let sum = textureLoad(large, at, id.z, 0)
        + textureLoad(large, at + vec2u(1u, 0u), id.z, 0)
        + textureLoad(large, at + vec2u(0u, 1u), id.z, 0)
        + textureLoad(large, at + vec2u(1u, 1u), id.z, 0);
    textureStore(small, id.xy, id.z, sum * 0.25);
}

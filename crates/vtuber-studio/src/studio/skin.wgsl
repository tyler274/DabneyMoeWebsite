@group(0) @binding(0) var<uniform> palette: array<mat4x4<f32>,400>;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var filtering: sampler;
struct Out {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) alpha: f32,
}
@vertex fn vertex(@location(0) pos: vec3f, @location(1) uv: vec2f, @location(2) j: vec4u, @location(3) w: vec4f, @location(4) alpha: f32, @location(5) garment: vec4f) -> Out {
    let skin = palette[j.x]*w.x + palette[j.y]*w.y + palette[j.z]*w.z + palette[j.w]*w.w;
    // Both positions are already projected. A garment vertex is never skinned twice.
    let position = mix(skin * vec4f(pos,1.), vec4f(garment.xyz, 1.), garment.w);
    return Out(position, uv, alpha);
}
@fragment fn solid(in: Out) -> @location(0) vec4f {
    return vec4f(textureSample(atlas,filtering,in.uv).rgb,1.);
}
@fragment fn translucent(in: Out) -> @location(0) vec4f {
    let color = textureSample(atlas,filtering,in.uv);
    return vec4f(color.rgb, color.a * in.alpha);
}

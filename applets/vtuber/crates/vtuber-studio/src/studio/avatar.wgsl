struct Uniforms {
    projection: mat4x4<f32>,
    color: vec4<f32>,
    shade: vec4<f32>,
    emission: vec4<f32>,
    uv: vec4<f32>,
    settings: vec4<f32>,
}
@group(0) @binding(0) var<uniform> palette: array<mat4x4<f32>, 400>;
@group(0) @binding(1) var<uniform> paint: Uniforms;
@group(0) @binding(2) var base_map: texture_2d<f32>;
@group(0) @binding(3) var shade_map: texture_2d<f32>;
@group(0) @binding(4) var linear_sampler: sampler;

struct Output {
    @builtin(position) position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
}
@vertex fn vertex(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>, @location(3) ids: vec4<u32>, @location(4) weights: vec4<f32>) -> Output {
    let skin = palette[ids.x] * weights.x + palette[ids.y] * weights.y
             + palette[ids.z] * weights.z + palette[ids.w] * weights.w;
    var out: Output;
    out.position = paint.projection * skin * vec4(position, 1.0);
    out.normal = (skin * vec4(normal, 0.0)).xyz;
    out.uv = uv * paint.uv.xy + paint.uv.zw;
    return out;
}
@fragment fn fragment(in: Output) -> @location(0) vec4<f32> {
    let base = textureSample(base_map, linear_sampler, in.uv) * paint.color;
    let shade = textureSample(shade_map, linear_sampler, in.uv).rgb * paint.shade.rgb;
    let cutoff = paint.settings.x;
    if base.a < cutoff { discard; }
    let light = dot(normalize(in.normal), normalize(vec3(-0.3, 0.7, 0.7)));
    let width = max(0.001, 1.0 - paint.settings.z);
    let mix_factor = clamp(0.5 + 0.5 * (light + paint.settings.y) / width, 0.0, 1.0);
    let lit = select(base.rgb, mix(shade, base.rgb, mix_factor), paint.settings.w > 0.0);
    let linear = max(vec3(0.0), lit + paint.emission.rgb);
    let srgb = select(12.92 * linear, 1.055 * pow(linear, vec3(1.0/2.4)) - 0.055, linear > vec3(0.0031308));
    return vec4(select(srgb, linear, paint.emission.w > 0.0), select(1.0, base.a, cutoff == 0.0));
}

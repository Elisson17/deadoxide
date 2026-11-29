// Human mesh already deformed by the source-faithful CPU skinning path.
struct CharacterView {
    clip_x: vec4<f32>,
    clip_y: vec4<f32>,
    clip_z: vec4<f32>,
    light: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: CharacterView;
@group(0) @binding(1) var skin: texture_2d<f32>;
@group(0) @binding(2) var skin_sampler: sampler;

struct Output {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) normal: vec3<f32>,
};

@vertex
fn vs_main(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>,
           @location(2) uv: vec2<f32>) -> Output {
    let p = vec4<f32>(position, 1.0);
    var o: Output;
    o.position = vec4<f32>(dot(camera.clip_x, p), dot(camera.clip_y, p), dot(camera.clip_z, p), 1.0);
    o.uv = uv;
    o.normal = normal;
    return o;
}

@fragment
fn fs_main(i: Output) -> @location(0) vec4<f32> {
    let tex = textureSample(skin, skin_sampler, i.uv);
    // Original basicEffect.frag alpha threshold. Approximate its lighting with
    // one diffuse light and ambient; world RGB lights, hue and masks are absent.
    if (tex.a < 0.01) { discard; }
    let n = i.normal * inverseSqrt(max(dot(i.normal, i.normal), 0.000001));
    let diffuse = max(dot(n, camera.light.xyz), 0.0);
    let illumination = camera.light.w * (0.45 + 0.55 * diffuse);
    return vec4<f32>(tex.rgb * illumination, tex.a);
}

struct SceneUniform {
    cam_center: vec2<f32>,
    cam_scale: vec2<f32>,
    light_dir: vec4<f32>,     // xyz = normalized light direction, w = ambient_light
    light_color: vec4<f32>,   // rgb = directional key tint, w = fog_intensity
    ambient_color: vec4<f32>, // rgb = ambient fill tint, w = rain_intensity
};

@group(0) @binding(0) var<uniform> scene: SceneUniform;

struct VertexIn {
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) flash: f32,
};

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) flash: f32,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    // Exact isometric projection matching zomboid_scene::scene::iso(x, y, z):
    //   iso_x = (x - y) * 64.0
    //   iso_y = (x + y) * 32.0 - z * 192.0
    let iso_px = vec2<f32>(
        (in.world_pos.x - in.world_pos.y) * 64.0,
        (in.world_pos.x + in.world_pos.y) * 32.0 - in.world_pos.z * 192.0,
    );
    let ndc = (iso_px - scene.cam_center) * scene.cam_scale * vec2<f32>(1.0, -1.0);

    var out: VertexOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.normal = in.normal;
    out.color = in.color;
    out.flash = in.flash;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let l = normalize(scene.light_dir.xyz);
    let ndotl = max(dot(n, l), 0.0);
    let hemi = clamp(0.5 + 0.5 * n.z, 0.0, 1.0);
    let amb = scene.light_dir.w;

    let amb_factor = (0.38 + 0.22 * hemi) * amb;
    let diff_factor = 0.65 * ndotl * amb;

    let lit = in.color.rgb * (
        scene.ambient_color.rgb * amb_factor +
        scene.light_color.rgb * diff_factor
    );

    let flash_t = clamp(in.flash, 0.0, 1.0);
    let final_rgb = mix(lit, vec3<f32>(1.0, 0.25, 0.2), flash_t);
    return vec4<f32>(clamp(final_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), in.color.a);
}

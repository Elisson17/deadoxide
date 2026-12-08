// Original IsoDepthHelper, IsoSprite.startTileDepthShader, tileWithDepth.frag.
// Camera-centred square depths are shared with the skinned model.
struct Camera {
    center: vec2<f32>,
    scale: vec2<f32>,
    light: vec4<f32>,
    origin: vec2<f32>,
    _pad: vec2<f32>,
};
@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var atlas: texture_2d_array<f32>;
@group(0) @binding(2) var maps: texture_2d_array<f32>;
@group(0) @binding(3) var samp: sampler;

fn square_depth(p: vec3<f32>) -> f32 {
    let chunk = floor(p.xy / 8.0);
    let min_level = floor(p.z / 2.0) * 2.0;
    let indices = (cam.origin + vec2<f32>(10.0) - chunk) * 8.0;
    let start = (indices.x + indices.y) / 8.0 / 40.0 * 0.46187335 - min_level * 0.0028867084;
    let local = vec2<f32>(8.0) - (p.xy - chunk * 8.0);
    return start + ((local.x + local.y) / 16.0 * 0.023093667 + (2.0 - (p.z - min_level)) * 0.0028867084);
}

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) layer: i32,
    @location(2) @interpolate(flat) bounds: vec2<f32>,
    @location(3) @interpolate(flat) mode: u32,
};
@vertex
fn vs_main(@builtin(vertex_index) vi: u32, @location(0) rect: vec4<f32>,
    @location(1) uv: vec4<f32>, @location(2) layer: f32,
    @location(3) square: vec3<f32>, @location(4) mode: u32) -> VOut {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    let world = rect.xy + corner * rect.zw;
    let ndc = (world - cam.center) * cam.scale * vec2<f32>(1.0, -1.0);
    var o: VOut;
    o.pos = vec4<f32>(ndc, 0.5, 1.0);
    o.uv = mix(uv.xy, uv.zw, corner);
    o.layer = i32(layer + 0.5);
    o.mode = mode;
    var anchor = square;
    if mode == 2u { anchor += vec3<f32>(0.99, 0.99, 0.0); }
    if mode == 3u { anchor += vec3<f32>(0.25, 0.25, 0.0); }
    o.bounds = vec2<f32>(square_depth(anchor + vec3<f32>(1.0)), square_depth(anchor));
    return o;
}
struct Fragment { @location(0) color: vec4<f32>, @builtin(frag_depth) depth: f32 };
@fragment
fn fs_main(i: VOut) -> Fragment {
    let c = textureSample(atlas, samp, i.uv, i.layer);
    if c.a < 0.004 { discard; }
    var depth = i.bounds.y;
    if i.mode == 0u {
        let d = textureSampleLevel(maps, samp, i.uv, i.layer, 0.0).r;
        if d <= 0.0 { discard; }
        depth = (i.bounds.y - i.bounds.x) * d + i.bounds.x;
    }
    var o: Fragment;
    let lit = c.rgb * cam.light.rgb;
    let lum = max(max(cam.light.r, cam.light.g), cam.light.b);
    let fog_col = vec3<f32>(0.68, 0.72, 0.76) * lum;
    o.color = vec4<f32>(mix(lit, fog_col, clamp(cam.light.a * 0.35, 0.0, 0.45)), c.a);
    o.depth = clamp(depth, 0.0, 1.0);
    return o;
}

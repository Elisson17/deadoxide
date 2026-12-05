struct SceneUniform {
    cam_center: vec2<f32>,
    cam_scale: vec2<f32>,
    light_dir: vec4<f32>,     // xyz = normalized light direction, w = ambient_light
    light_color: vec4<f32>,   // rgb = directional key tint, w = fog_intensity
    ambient_color: vec4<f32>, // rgb = ambient fill tint, w = rain_intensity
};

@group(0) @binding(0) var<uniform> scene: SceneUniform;

struct CharacterInstance {
    model: mat4x4<f32>,
    tint: vec4<f32>,
    params: vec4<f32>, // x = hit_flash
    bones: array<mat4x4<f32>, 32>,
};

@group(1) @binding(0) var<storage, read> instances: array<CharacterInstance>;

@group(2) @binding(0) var body_tex: texture_2d<f32>;
@group(2) @binding(1) var body_sampler: sampler;

fn project_iso_ndc(world_pos: vec3<f32>) -> vec4<f32> {
    // Exact isometric projection matching zomboid_scene::scene::iso(x, y, z):
    //   iso_x = (x - y) * 64.0
    //   iso_y = (x + y) * 32.0 - z * 192.0
    let iso_px = vec2<f32>(
        (world_pos.x - world_pos.y) * 64.0,
        (world_pos.x + world_pos.y) * 32.0 - world_pos.z * 192.0,
    );
    let ndc = (iso_px - scene.cam_center) * scene.cam_scale * vec2<f32>(1.0, -1.0);
    // Isometric depth matching zomboid-client/src/shader.wgsl:
    // larger (x + y) is closer to the camera (smaller NDC depth).
    let base_level = floor(world_pos.z + 0.02);
    let feet_y = (world_pos.x + world_pos.y) * 32.0 - base_level * 192.0;
    let local_z = clamp(world_pos.z - base_level, 0.0, 1.0);
    let depth = clamp(
        0.5 - (feet_y - scene.cam_center.y) * 0.0001 - local_z * 0.00001,
        0.01,
        0.98,
    );
    return vec4<f32>(ndc, depth, 1.0);
}

fn shade_lit(normal_in: vec3<f32>, base_rgb: vec3<f32>, flash: f32) -> vec3<f32> {
    let n = normalize(normal_in);
    let l = normalize(scene.light_dir.xyz);
    let ndotl = max(dot(n, l), 0.0);
    let hemi = clamp(0.5 + 0.5 * n.z, 0.0, 1.0);
    let amb = scene.light_dir.w;

    let amb_factor = (0.38 + 0.22 * hemi) * amb;
    let diff_factor = 0.65 * ndotl * amb;

    let lit = base_rgb * (
        scene.ambient_color.rgb * amb_factor +
        scene.light_color.rgb * diff_factor
    );

    let flash_t = clamp(flash, 0.0, 1.0);
    let final_rgb = mix(lit, vec3<f32>(1.0, 0.25, 0.2), flash_t);
    return clamp(final_rgb, vec3<f32>(0.0), vec3<f32>(1.0));
}

// ---------------------------------------------------------------------------
// Untextured vertex-colored pass (procedural fallback, shadows, melee weapon)
// ---------------------------------------------------------------------------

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
    var out: VertexOut;
    out.pos = project_iso_ndc(in.world_pos);
    out.normal = in.normal;
    out.color = in.color;
    out.flash = in.flash;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let rgb = shade_lit(in.normal, in.color.rgb, in.flash);
    return vec4<f32>(rgb, in.color.a);
}

// ---------------------------------------------------------------------------
// Textured skinned 3D pass (real Project Zomboid MaleBody.x / FemaleBody.x)
// ---------------------------------------------------------------------------

struct SkinnedVertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) bone_indices: vec4<u32>,
    @location(4) bone_weights: vec4<f32>,
};

struct SkinnedVertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) tint: vec4<f32>,
    @location(3) flash: f32,
};

@vertex
fn vs_skinned(
    in: SkinnedVertexIn,
    @builtin(instance_index) inst_idx: u32,
) -> SkinnedVertexOut {
    let inst = instances[inst_idx];

    let w = in.bone_weights;
    let wsum = w.x + w.y + w.z + w.w;
    var local_pos = vec4<f32>(in.pos, 1.0);
    var local_nrm = in.normal;

    if (wsum > 0.0001) {
        let b0 = inst.bones[min(in.bone_indices.x, 31u)];
        let b1 = inst.bones[min(in.bone_indices.y, 31u)];
        let b2 = inst.bones[min(in.bone_indices.z, 31u)];
        let b3 = inst.bones[min(in.bone_indices.w, 31u)];

        let skinned_p =
            (b0 * local_pos) * (w.x / wsum) +
            (b1 * local_pos) * (w.y / wsum) +
            (b2 * local_pos) * (w.z / wsum) +
            (b3 * local_pos) * (w.w / wsum);
        local_pos = vec4<f32>(skinned_p.xyz, 1.0);

        let skinned_n =
            (b0 * vec4<f32>(local_nrm, 0.0)).xyz * (w.x / wsum) +
            (b1 * vec4<f32>(local_nrm, 0.0)).xyz * (w.y / wsum) +
            (b2 * vec4<f32>(local_nrm, 0.0)).xyz * (w.z / wsum) +
            (b3 * vec4<f32>(local_nrm, 0.0)).xyz * (w.w / wsum);
        local_nrm = skinned_n;
    }

    let world_pos = (inst.model * local_pos).xyz;
    let world_nrm = (inst.model * vec4<f32>(local_nrm, 0.0)).xyz;

    var out: SkinnedVertexOut;
    out.pos = project_iso_ndc(world_pos);
    out.normal = world_nrm;
    out.uv = in.uv;
    out.tint = inst.tint;
    out.flash = inst.params.x;
    return out;
}

@fragment
fn fs_skinned(in: SkinnedVertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(body_tex, body_sampler, in.uv);
    let alpha = texel.a * in.tint.a;
    if (alpha < 0.05) {
        discard;
    }
    let base_rgb = texel.rgb * in.tint.rgb;
    let rgb = shade_lit(in.normal, base_rgb, in.flash);
    return vec4<f32>(rgb, alpha);
}

struct UiUniform {
    viewport: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> ui: UiUniform;
@group(0) @binding(1) var font_atlas: texture_2d<f32>;
@group(0) @binding(2) var font_samp: sampler;
@group(0) @binding(3) var ui_atlas: texture_2d<f32>;
@group(0) @binding(4) var ui_samp: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) local_px: vec2<f32>,
    @location(3) size_px: vec2<f32>,
    @location(4) @interpolate(flat) params: vec4<f32>,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vi: u32,
    @location(0) rect: vec4<f32>,
    @location(1) uv: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) params: vec4<f32>,
) -> VOut {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    let px = rect.xy + corner * rect.zw;
    let vp = max(ui.viewport, vec2<f32>(1.0, 1.0));
    let ndc = vec2<f32>(
        (px.x / vp.x) * 2.0 - 1.0,
        1.0 - (px.y / vp.y) * 2.0,
    );

    var out: VOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = mix(uv.xy, uv.zw, corner);
    out.color = color;
    out.local_px = corner * rect.zw;
    out.size_px = rect.zw;
    out.params = params;
    return out;
}

fn rounded_box_sdf(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let r = min(radius, min(half_size.x, half_size.y));
    let q = abs(p) - (half_size - vec2<f32>(r, r));
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs_main(i: VOut) -> @location(0) vec4<f32> {
    // Sample unconditionally so textureSample stays in uniform control flow.
    let font_alpha = textureSample(font_atlas, font_samp, i.uv).a;
    let ui_texel = textureSample(ui_atlas, ui_samp, i.uv);

    // Mode 3: BMFont glyph from ui_atlas (alpha mask tinted by i.color).
    if (i.params.x > 2.5) {
        let a = i.color.a * ui_texel.a;
        if (a < 0.01) {
            discard;
        }
        return vec4<f32>(i.color.rgb, a);
    }

    // Mode 2: RGBA UI sprite from ui_atlas modulated by i.color.
    if (i.params.x > 1.5) {
        let out_col = ui_texel * i.color;
        if (out_col.a < 0.01) {
            discard;
        }
        return out_col;
    }

    // Mode 1: Embedded 5x7 bitmap font glyph from font_atlas.
    if (i.params.x > 0.5) {
        let a = i.color.a * font_alpha;
        if (a < 0.01) {
            discard;
        }
        return vec4<f32>(i.color.rgb, a);
    }

    // Mode 0: Solid / rounded rectangle or hollow border ring.
    let radius = i.params.y;
    let border = i.params.z;
    var alpha = i.color.a;

    if (radius > 0.0 || border > 0.0) {
        let half_size = i.size_px * 0.5;
        let p = i.local_px - half_size;
        let d = rounded_box_sdf(p, half_size, radius);
        let outer_cov = 1.0 - smoothstep(-0.5, 0.5, d);
        var cov = outer_cov;
        if (border > 0.0) {
            let inner_cov = 1.0 - smoothstep(-0.5, 0.5, d + border);
            cov = max(outer_cov - inner_cov, 0.0);
        }
        alpha = alpha * cov;
    }

    if (alpha < 0.004) {
        discard;
    }
    return vec4<f32>(i.color.rgb, alpha);
}

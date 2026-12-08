// FBORenderChunk.renderInWorldMainThread and chunkShader.frag:
// premultiplied chunk color, sampled depth + camera-relative chunkDepth.
struct Camera {
    center:vec2<f32>,scale:vec2<f32>,light:vec4<f32>,origin:vec2<f32>,_pad:vec2<f32>,
};
struct Chunk {rect:vec4<f32>,origin:vec4<f32>};
@group(0) @binding(0) var<uniform> cam:Camera;
@group(1) @binding(0) var<uniform> chunk:Chunk;
@group(2) @binding(0) var rgba:texture_2d<f32>;
@group(2) @binding(1) var depth_map:texture_depth_2d;
@group(2) @binding(2) var samp:sampler;
struct VOut {
    @builtin(position) pos:vec4<f32>,
    @location(0) uv:vec2<f32>,
    @location(1) @interpolate(flat) depth_start:f32,
};
@vertex fn vs_main(@builtin(vertex_index) vi:u32)->VOut{
    let corner=vec2<f32>(f32(vi&1u),f32((vi>>1u)&1u));
    let world=chunk.rect.xy+corner*chunk.rect.zw;
    var o:VOut;
    o.pos=vec4<f32>((world-cam.center)*cam.scale*vec2<f32>(1.0,-1.0),0.5,1.0);
    o.uv=corner;
    let indices=(cam.origin+vec2<f32>(10.0)-chunk.origin.xy)*8.0;
    o.depth_start=(indices.x+indices.y)/8.0/40.0*0.46187335-chunk.origin.z*0.0028867084;
    return o;
}
struct Fragment { @location(0) color:vec4<f32>,@builtin(frag_depth) depth:f32 };
@fragment fn fs_main(i:VOut)->Fragment{
    let c=textureSample(rgba,samp,i.uv);
    let size=vec2<i32>(textureDimensions(depth_map));
    let p=clamp(vec2<i32>(i.uv*vec2<f32>(size)),vec2<i32>(0),size-vec2<i32>(1));
    let d=textureLoad(depth_map,p,0);
    // Original chunk shader does not discard mip-filtered color at the
    // edge of a sprite when the nearest depth texel is clear.
    if c.a<=0.0 && d>=1.0{discard;}
    var o:Fragment;
    let lit=c.rgb*cam.light.rgb;
    let lum=max(max(cam.light.r,cam.light.g),cam.light.b);
    let fog_col=vec3<f32>(0.68,0.72,0.76)*lum;
    o.color=vec4<f32>(mix(lit,fog_col,clamp(cam.light.a*0.35,0.0,0.45)),c.a);
    o.depth=clamp(i.depth_start+d,0.0,1.0);
    return o;
}

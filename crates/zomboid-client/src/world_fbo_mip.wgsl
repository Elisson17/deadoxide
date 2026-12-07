// FBORenderChunk.endRenderThread glGenerateMipmap on the premultiplied
// chunk color texture. Depth remains the unfiltered base level.
@group(0) @binding(0) var src:texture_2d<f32>;
@vertex fn vs_main(@builtin(vertex_index) vi:u32)->@builtin(position) vec4<f32>{
    let corner=vec2<f32>(f32(vi&1u),f32((vi>>1u)&1u));
    return vec4<f32>(corner*vec2<f32>(2.0,-2.0)+vec2<f32>(-1.0,1.0),0.0,1.0);
}
@fragment fn fs_main(@builtin(position) p:vec4<f32>)->@location(0) vec4<f32>{
    let s=vec2<i32>(textureDimensions(src));
    let a=vec2<i32>(p.xy)*2;
    let b=min(a+vec2<i32>(1,0),s-vec2<i32>(1));
    let c=min(a+vec2<i32>(0,1),s-vec2<i32>(1));
    let d=min(a+vec2<i32>(1,1),s-vec2<i32>(1));
    return (textureLoad(src,a,0)+textureLoad(src,b,0)+textureLoad(src,c,0)+textureLoad(src,d,0))*0.25;
}

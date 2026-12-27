// Original IsoDepthHelper, IsoSprite.startTileDepthShader, tileWithDepth.frag,
// opaqueWithDepth.frag and chunkShader.frag. Chunk raster depth is relative
// to the chunk's two-level group; composition adds its camera-relative start.
struct Camera {
    center: vec2<f32>,
    scale: vec2<f32>,
    light: vec4<f32>,
    origin: vec2<f32>,
    _pad: vec2<f32>,
    mask: vec2<f32>, // the middle of the player's transparency mask, world pixels
    _pad2: vec2<f32>,
};
struct Chunk {
    rect: vec4<f32>,
    origin: vec4<f32>, // wx, wy, even min z, reserved
};
@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var atlas: texture_2d_array<f32>;
@group(0) @binding(2) var maps: texture_2d_array<f32>;
@group(0) @binding(3) var samp: sampler;
@group(0) @binding(4) var parent_maps: texture_2d_array<f32>;
@group(0) @binding(5) var world_samp: sampler;
@group(0) @binding(6) var cut_masks: texture_2d_array<f32>; // wallcutaways.png, windowframe_cutaways(_2,_3).png
@group(1) @binding(0) var<uniform> chunk: Chunk;

fn chunk_start(origin: vec2<f32>, at: vec2<f32>, z: f32) -> f32 {
    let indices = (origin + vec2<f32>(10.0) - at) * 8.0;
    return (indices.x + indices.y) / 8.0 / 40.0 * 0.46187335 - z * 0.0028867084;
}
fn square_depth(p: vec3<f32>) -> f32 {
    let c = floor(p.xy / 8.0);
    let z = floor(p.z / 2.0) * 2.0;
    let local = vec2<f32>(8.0) - (p.xy - c * 8.0);
    return chunk_start(cam.origin,c,z) + ((local.x + local.y) / 16.0 * 0.023093667 + (2.0 - (p.z - z)) * 0.0028867084);
}
// Algebraic cancellation of camera-dependent chunkDepth in
// IsoSprite.startTileDepthShader. Preserves adjacent-chunk/front-level terms.
fn local_depth(p: vec3<f32>) -> f32 {
    let c = floor(p.xy / 8.0);
    let z = floor(p.z / 2.0) * 2.0;
    let delta = chunk.origin.xy - c;
    let start = (delta.x + delta.y) / 40.0 * 0.46187335 - (z-chunk.origin.z)*0.0028867084;
    let local = vec2<f32>(8.0) - (p.xy - c*8.0);
    return start + ((local.x+local.y)/16.0*0.023093667 + (2.0-(p.z-z))*0.0028867084);
}
struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) layer: i32,
    @location(2) @interpolate(flat) bounds: vec2<f32>,
    @location(3) @interpolate(flat) mode: u32,
    @location(4) @interpolate(flat) alpha: f32,
    @location(5) parent_uv: vec2<f32>,
    @location(6) @interpolate(flat) parent_layer: i32,
    @location(7) mask_px:vec2<f32>,
    @location(8) @interpolate(flat) parent_origin:vec2<i32>,
    @location(9) @interpolate(flat) mask_layer:i32,
    // chunkShader.vert `col`: the light colour of the quad corner, interpolated across the quad
    @location(10) col:vec3<f32>,
};
fn anchor(square:vec3<f32>,mode:u32)->vec3<f32>{
    if (mode & 3u)==2u {return square+vec3<f32>(0.99,0.99,0.0);}
    if (mode & 3u)==3u {return square+vec3<f32>(0.25,0.25,0.0);}
    return square;
}
fn make_vertex(strip:u32,rect:vec4<f32>,uv:vec4<f32>,layer:f32,mode:u32,alpha:f32,
    parent_uv:vec4<f32>,parent_layer:u32,parent_origin:vec2<u32>,
    seam_x:vec4<f32>,seam_y:vec4<f32>,seam_trim:vec2<f32>,mask_slot:u32,cols:vec4<u32>)->VOut{
    // SpriteRenderer.buildDrawBuffer splits the quad along TL-BR when col0 == col2, else along TR-BL (what our strip does):
    // swapping each pair of strip vertices moves the split to the other diagonal.
    let vi=select(strip,strip^1u,cols[0]==cols[2]);
    var corner=vec2<f32>(f32(vi&1u),f32((vi>>1u)&1u));
    if (mode&512u)!=0u{
        // DiamondShaper: the quad's vertices are the tips of the tile, one pixel outside the sprite
        let k=select(vi,5u-vi,vi>=2u);
        let tip=array<vec2<f32>,4>(vec2<f32>(0.0,-0.5),vec2<f32>(0.5,0.0),vec2<f32>(0.0,0.5),vec2<f32>(-0.5,0.0))[k];
        corner=vec2<f32>(0.5)+tip*(rect.zw+vec2<f32>(2.0))/rect.zw;
    }
    // the two halves of a NW wall (WallShaperW, WallShaperN), each with its own four colours
    if (mode&1024u)!=0u{corner.x=corner.x*0.5+0.5;}
    if (mode&2048u)!=0u{corner.x=corner.x*0.5;}
    var out:VOut;
    // our strip is TL, TR, BL, BR; the four colours are TextureDraw col0..col3 = TL, TR, BR, BL
    out.col=unpack4x8unorm(cols[select(vi,5u-vi,vi>=2u)]).rgb;
    out.pos=vec4<f32>(rect.xy+corner*rect.zw,0.5,1.0);
    out.uv=mix(uv.xy,uv.zw,corner);
    out.layer=i32(layer+0.5);
    out.mode=mode;
    out.alpha=alpha;
    out.parent_uv=mix(parent_uv.xy,parent_uv.zw,corner);
    out.parent_layer=i32(parent_layer);
    out.parent_origin=vec2<i32>(parent_origin);
    out.mask_px=vec2<f32>(0.0);
    out.mask_layer=0;
    if (mode&128u)!=0u{
        // setCutawayTexture(x, y, w, h): the quad is clipped to the cutaway rectangle on the CPU and its corners map 1:1
        // onto the mask pixels from the origin in seam_trim.
        out.mask_px=seam_trim+corner*rect.zw;
        out.mask_layer=i32(mask_slot);
    }
    if (mode&32768u)!=0u{
        // RenderData.addSquare: the corners are north, west, south, east, in the triangles 0 1 2 and 0 2 3
        let k=array<u32,4>(1u,0u,2u,3u)[strip];
        let px=vec2<f32>(seam_x[k],seam_y[k]);
        let bit=vec3<f32>(vec3<u32>(mask_slot>>k,mask_slot>>(4u+k),mask_slot>>(8u+k))&vec3<u32>(1u));
        out.pos=vec4<f32>(rect.xy+px,0.5,1.0);
        out.uv=uv.xy+px*uv.zw;
        out.parent_uv=bit.xy;
        out.mask_px=vec2<f32>(1.0-bit.z,0.0);
        out.col=unpack4x8unorm(cols[k]).rgb;
    }
    if (mode&32u)!=0u{
        // TileSeamManager's four corners are TL/TR/BR/BL; our strip
        // vertices are TL/TR/BL/BR. Keep the original skew geometry.
        let k=select(vi,5u-vi,vi>=2u);
        let px=vec2<f32>(seam_x[k],seam_y[k]);
        let offset=px-seam_trim;
        out.pos=vec4<f32>(rect.xy+offset,0.5,1.0);
        out.uv=uv.xy+offset/rect.zw*(uv.zw-uv.xy);
        out.parent_uv=(vec2<f32>(parent_origin)+px)/1024.0;
        out.mask_px=vec2<f32>(f32(mask_slot)*128.0+px.x,px.y);
    }
    return out;
}
@vertex
fn vs_local(@builtin(vertex_index) vi:u32,@location(0) rect:vec4<f32>,
    @location(1) uv:vec4<f32>,@location(2) layer:f32,@location(3) square:vec3<f32>,
    @location(4) mode:u32,@location(5) alpha:f32,@location(6) parent_uv:vec4<f32>,
    @location(7) parent_layer:u32,@location(8) parent_origin:vec2<u32>,
    @location(9) seam_x:vec4<f32>,@location(10) seam_y:vec4<f32>,
    @location(11) seam_trim:vec2<f32>,@location(12) mask_slot:u32,@location(13) depth_delta:f32,@location(14) cols:vec4<u32>)->VOut{
    var out=make_vertex(vi,rect,uv,layer,mode,alpha,parent_uv,parent_layer,parent_origin,seam_x,seam_y,seam_trim,mask_slot,cols);
    let local=(out.pos.xy-chunk.rect.xy)/chunk.rect.zw;
    out.pos=vec4<f32>(local*vec2<f32>(2.0,-2.0)+vec2<f32>(-1.0,1.0),0.5,1.0);
    let p=anchor(square,mode);
    out.bounds=vec2<f32>(local_depth(p+vec3<f32>(1.0)),local_depth(p));
    if (mode&3u)==0u{out.bounds+=vec2<f32>(depth_delta);}
    return out;
}
@vertex
fn vs_world(@builtin(vertex_index) vi:u32,@location(0) rect:vec4<f32>,
    @location(1) uv:vec4<f32>,@location(2) layer:f32,@location(3) square:vec3<f32>,
    @location(4) mode:u32,@location(5) alpha:f32,@location(6) parent_uv:vec4<f32>,
    @location(7) parent_layer:u32,@location(8) parent_origin:vec2<u32>,
    @location(9) seam_x:vec4<f32>,@location(10) seam_y:vec4<f32>,
    @location(11) seam_trim:vec2<f32>,@location(12) mask_slot:u32,@location(13) depth_delta:f32,@location(14) cols:vec4<u32>)->VOut{
    var out=make_vertex(vi,rect,uv,layer,mode,alpha,parent_uv,parent_layer,parent_origin,seam_x,seam_y,seam_trim,mask_slot,cols);
    // drawStencilMask: 1024 mask pixels, two world pixels each
    if (mode&4096u)!=0u{out.mask_px=(out.pos.xy-cam.mask)*0.5+vec2<f32>(512.0);}
    out.pos=vec4<f32>((out.pos.xy-cam.center)*cam.scale*vec2<f32>(1.0,-1.0),0.5,1.0);
    let p=anchor(square,mode);
    out.bounds=vec2<f32>(square_depth(p+vec3<f32>(1.0)),square_depth(p));
    if (mode&3u)==0u{out.bounds+=vec2<f32>(depth_delta);}
    return out;
}
struct Fragment { @location(0) color:vec4<f32>, @builtin(frag_depth) depth:f32 };
fn wrap_px(p:vec2<i32>,size:vec2<i32>)->vec2<i32>{
    return ((p%size)+size)%size;
}
fn full_depth(i:VOut)->f32{
    // The full original map is GL_REPEAT nearest, not a color-aligned
    // crop. Explicit wrapping prevents bleeding into adjacent packed slots.
    let p=vec2<i32>(floor(i.parent_uv*1024.0))-i.parent_origin;
    return textureLoad(parent_maps,i.parent_origin+wrap_px(p,vec2<i32>(128,256)),i.parent_layer,0).r;
}
fn mask_alpha(p:vec2<f32>)->f32{
    // SEAMS_01 is a single 1024x256 PNG (first eight packed slots).
    // Original texture has linear filtering and repeat; manually sample
    // exactly that sheet, never the depth presets in the next row.
    let q=p-vec2<f32>(0.5);
    let xy=vec2<i32>(floor(q));
    let f=fract(q);
    let size=vec2<i32>(1024,256);
    let a=textureLoad(parent_maps,wrap_px(xy,size),0,0).r;
    let b=textureLoad(parent_maps,wrap_px(xy+vec2<i32>(1,0),size),0,0).r;
    let c=textureLoad(parent_maps,wrap_px(xy+vec2<i32>(0,1),size),0,0).r;
    let d=textureLoad(parent_maps,wrap_px(xy+vec2<i32>(1,1),size),0,0).r;
    return mix(mix(a,b,f.x),mix(c,d,f.x),f.y);
}
// CircleStencil.frag with discardValue = 1 (the window-frame outline pass is not drawn), and CutawayAttached.frag for the
// attached sprites of a cut wall (mode bit 256): the wall's colour through the mask, where mask.r keeps the wall.
fn cut_mask(i:VOut,c:vec4<f32>)->vec4<f32>{
    let m=textureLoad(cut_masks,vec2<i32>(floor(i.mask_px)),i.mask_layer,0);
    if (i.mode&256u)!=0u{
        if m.g+m.b>0.0{return vec4<f32>(0.0);}
        return vec4<f32>(c.rgb*m.r,c.a*m.a);
    }
    if m.r<=0.0{return vec4<f32>(0.0);}
    var o=vec4<f32>(c.rgb*m.r,c.a*m.a);
    o=vec4<f32>(o.rgb+vec3<f32>(0.75*m.b),o.a);
    o.a=max(o.a,m.b*m.a);
    o.a=max(o.a,m.g*m.a);
    o=vec4<f32>(o.rgb-vec3<f32>(m.g),o.a);
    return o;
}
fn fragment(i:VOut,c0:vec4<f32>,light:f32)->Fragment{
    var c=c0;
    if (i.mode&128u)!=0u{c=cut_mask(i,c0);}
    // The original opaqueWithDepth is selected by sprite.depthFlags & 4,
    // not by the owning object's opaque render layer.
    if c.a<=0.0 || i.alpha<=0.0 || ((i.mode&3u)==0u && (i.mode&4u)!=0u && c.a<=0.8){discard;}
    var depth=i.bounds.y;
    if (i.mode&3u)==0u {
        var d=textureSampleLevel(maps,samp,i.uv,i.layer,0.0).r;
        if (i.mode&16u)!=0u {
            d=full_depth(i);
        }
        if d<=0.0{discard;}
        if (i.mode&32u)!=0u && mask_alpha(i.mask_px)<=0.0{discard;}
        depth=(i.bounds.y-i.bounds.x)*d+i.bounds.x;
    }
    var out:Fragment;
    let alpha=c.a*i.alpha;
    // GameWindow enters with pack flag 64; TextureID uploads
    // ImageData.performPreMultipliedAlpha's truncated RGBA bytes.
    // Our source pages contain raw PNG bytes, so reproduce that conversion
    // at the nearest base-level sample before the original blend.
    var premult=c.rgb;
    // Real source-page residency now uploads premultiplied bytes/mips.
    // The diagnostic packed atlas remains straight RGBA.
    if (i.mode&8u)==0u{
        premult=vec3<f32>((vec3<u32>(round(c.rgb*255.0))*u32(round(c.a*255.0)))/255u)/255.0;
    }
    // chunkShader.frag: gl_FragColor = texture * col
    out.color=vec4<f32>(premult*i.col*light*i.alpha,alpha);
    out.depth=clamp(depth,0.0,1.0);
    return out;
}
// The bit of media/mask_transparency_player.png (world_cutaway.rs packs it beside the window frame sheet).
fn in_player_mask(px:vec2<f32>)->bool{
    let p=vec2<i32>(floor(px));
    if any(p<vec2<i32>(0))||any(p>=vec2<i32>(1024)){return false;}
    let t=vec4<u32>(round(textureLoad(cut_masks,vec2<i32>(1024+p.x/32,p.y),1,0)*255.0));
    let bit=u32(p.x)%32u;
    return ((t[bit/8u]>>(bit%8u))&1u)!=0u;
}
// FBORenderTrees.renderTree with useStencil: whole outside the mask; inside it faded to 0.05 (IsoTree.render's minAlpha)
// under the outline of its leaves (vboRenderer_Tree.frag: outlineColor 0.1, 0.1, 0.1, 0.8, stepSize 1/1024).
// Mode bit 8192: the trunk of a tree with leaves, whose outline the leaves' quad hides.
// PLACEHOLDER: the fade takes its end at once (0.045 a thirtieth of a second in the original).
fn see_through_tree(i:VOut)->vec4<f32>{
    let c=textureSampleLevel(atlas,samp,i.uv,i.layer,0.0);
    let lit=c.rgb*i.col*cam.light.x;
    if !in_player_mask(i.mask_px){return vec4<f32>(lit,c.a);}
    let s=1.0/1024.0;
    var o=4.0*c.a;
    o-=textureSampleLevel(atlas,samp,i.uv+vec2<f32>(s,0.0),i.layer,0.0).a;
    o-=textureSampleLevel(atlas,samp,i.uv-vec2<f32>(s,0.0),i.layer,0.0).a;
    o-=textureSampleLevel(atlas,samp,i.uv+vec2<f32>(0.0,s),i.layer,0.0).a;
    o-=textureSampleLevel(atlas,samp,i.uv-vec2<f32>(0.0,s),i.layer,0.0).a;
    o=o*0.8;
    if o<0.01||(i.mode&8192u)!=0u{o=0.0;}
    o=min(o,1.0);
    let a=c.a*0.05;
    return vec4<f32>(lit*a*(1.0-o)+vec3<f32>(0.1)*o,1.0-(1.0-a)*(1.0-o));
}
// puddles_hm.png under GL_LINEAR and GL_REPEAT
fn puddle_heights(uv:vec2<f32>,layer:i32)->vec3<f32>{
    let size=vec2<i32>(textureDimensions(atlas));
    let q=uv*vec2<f32>(size)-vec2<f32>(0.5);
    let p=vec2<i32>(floor(q));
    let f=fract(q);
    let a=textureLoad(atlas,wrap_px(p,size),layer,0).rgb;
    let b=textureLoad(atlas,wrap_px(p+vec2<i32>(1,0),size),layer,0).rgb;
    let c=textureLoad(atlas,wrap_px(p+vec2<i32>(0,1),size),layer,0).rgb;
    let d=textureLoad(atlas,wrap_px(p+vec2<i32>(1,1),size),layer,0).rgb;
    return mix(mix(a,b,f.x),mix(c,d,f.x),f.y);
}
// puddles_common.frag mainImage_LQ
fn puddle(i:VOut)->vec4<f32>{
    let reach=i.mask_px.x;
    let level_tex=puddle_heights(i.uv,i.layer);
    let level=mix(mix(level_tex.b,level_tex.r,i.parent_uv.x),level_tex.g,i.parent_uv.y)*reach;
    let levelf=min(pow(level,0.3),1.0)+level;
    let size=f32(i.parent_origin.x)/65535.0;
    let wet=f32(i.parent_origin.y)/65535.0*reach;
    let mud=f32(i.parent_layer)/65535.0;
    let l=levelf*size;
    let none=smoothstep(0.24,0.25,l);
    let dark_part=min(1.0,wet+smoothstep(0.25,0.34,l));
    let ambient=smoothstep(0.34,0.341,l)*(1.0-mud);
    let full=smoothstep(0.341,0.35,l);
    let dark=mix(vec3<f32>(0.1,0.1,0.2),vec3<f32>(0.30,0.21,0.18),mud);
    let reflection=vec3<f32>(0.5,0.5,0.55);
    var rgb=mix(dark,reflection,0.3);
    var a=mix(0.0,0.3,none);
    a=mix(a,0.3,dark_part);
    rgb=mix(rgb,reflection,ambient);
    a=mix(a,0.7,ambient);
    rgb=mix(rgb,mix(dark,reflection,0.8-mud*0.4),full);
    a=mix(a,0.5+mud*0.3,full);
    return vec4<f32>(rgb*i.col*a,a);
}
@fragment fn fs_local(i:VOut)->Fragment{
    if (i.mode&32768u)!=0u{
        var out:Fragment;
        out.color=puddle(i);
        out.depth=clamp(i.bounds.y,0.0,1.0);
        return out;
    }
    return fragment(i,textureSampleLevel(atlas,samp,i.uv,i.layer,0.0),1.0);
}
@fragment fn fs_world(i:VOut)->Fragment{
    // TextureID.bind selects nearest magnification at min camera zoom.
    // Client zoom is reciprocal; its upper endpoint is 4 (.25 original).
    var c=textureSample(atlas,world_samp,i.uv,i.layer);
    if (i.mode&4096u)!=0u{
        var out:Fragment;
        out.color=see_through_tree(i);
        if out.color.a<=0.0{discard;}
        out.depth=clamp(i.bounds.y,0.0,1.0);
        return out;
    }
    if cam._pad.x>0.0{c=textureSampleLevel(atlas,samp,i.uv,i.layer,0.0);}
    return fragment(i,c,cam.light.x);
}

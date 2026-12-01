//! Original ModelInstanceTextureCreator/PopTemplateManager clean clothing
//! path: resolve actual clothing XML, combine UV texture layers and mask the
//! body and each separately skinned garment. The owner supplies original
//! ItemVisuals in BodyLocationGroup render order (innermost first).
use std::{collections::HashMap, path::{Path, PathBuf}, rc::Rc};
use crate::character_renderer::{load_body_texture, equipment_visual::{asset_path, EquipmentAssetLoader, EquipmentVisual}};
use zomboid_engine::zombie::core::skinnedmodel::{
    model::skinning_data::SkinningData,
    population::clothing_item::{ClothingItem,MASKS_FOLDER_DEFAULT},
    visual::item_visual::ItemVisual,
};
use zomboid_engine::zombie::util::pz_xml_util::parse_xml;

/// CharacterMask.Part values. Torso and Pelvis are subdivided.
const PARTS:[(usize,&str);14]=[
    (0,"Head"),(3,"LeftArm"),(4,"LeftHand"),(5,"RightArm"),(6,"RightHand"),
    (7,"LeftLeg"),(8,"LeftFoot"),(9,"RightLeg"),(10,"RightFoot"),(11,"Dress"),
    (12,"Chest"),(13,"Waist"),(14,"Belt"),(15,"Crotch"),
];
#[derive(Clone,Copy)]
struct BodyMask([bool;16]);
impl BodyMask {
    fn all()->Self{Self([true;16])}
    fn is_all(self)->bool{PARTS.iter().all(|&(i,_)|self.0[i])}
    fn hide(&mut self,part:i32){
        match part {
            1=>{self.0[12]=false;self.0[13]=false;}
            2=>{self.0[14]=false;self.0[15]=false;}
            0..=15=>self.0[part as usize]=false,
            _=>{}
        }
    }
}

#[derive(Clone)]
struct Rgba { pixels:Vec<u8>, size:(u32,u32) }
impl Rgba {
    fn clear(size:(u32,u32))->Self{
        Self{pixels:vec![0;(size.0 as usize)*(size.1 as usize)*4],size}
    }
    // TextureCombiner explicitly sets nearest filtering on mask textures.
    fn mask_alpha(&self,x:u32,y:u32,size:(u32,u32))->f32 {
        let sx=((u64::from(x)*2+1)*u64::from(self.size.0)/(2*u64::from(size.0))) as usize;
        let sy=((u64::from(y)*2+1)*u64::from(self.size.1)/(2*u64::from(size.1))) as usize;
        f32::from(self.pixels[(sy*self.size.0 as usize+sx)*4+3])/255.0
    }
    // Pixel centers on the common body UV square; linear filtering for
    // diffuse texture resampling when the original dimensions differ.
    fn sample(&self,x:u32,y:u32,size:(u32,u32))->[f32;4]{
        if self.size==size {
            let i=(y as usize*self.size.0 as usize+x as usize)*4;
            return std::array::from_fn(|n|f32::from(self.pixels[i+n])/255.0);
        }
        let sx=((x as f32+0.5)*self.size.0 as f32/size.0 as f32-0.5).clamp(0.0,(self.size.0-1) as f32);
        let sy=((y as f32+0.5)*self.size.1 as f32/size.1 as f32-0.5).clamp(0.0,(self.size.1-1) as f32);
        let (x0,y0)=(sx.floor() as u32,sy.floor() as u32);
        let (x1,y1)=((x0+1).min(self.size.0-1),(y0+1).min(self.size.1-1));
        let (fx,fy)=(sx-x0 as f32,sy-y0 as f32);
        let pixel=|x:u32,y:u32,n:usize|f32::from(self.pixels[(y as usize*self.size.0 as usize+x as usize)*4+n])/255.0;
        std::array::from_fn(|n| {
            let top=pixel(x0,y0,n)*(1.0-fx)+pixel(x1,y0,n)*fx;
            let bot=pixel(x0,y1,n)*(1.0-fx)+pixel(x1,y1,n)*fx;
            top*(1.0-fy)+bot*fy
        })
    }
}

fn byte(f:f32)->u8{(f.clamp(0.0,1.0)*255.0).round() as u8}
/// util/hueShift.glsl: HSV hue offset, retaining saturation and value.
fn hue_shift(rgb:[f32;3],offset:f32)->[f32;3] {
    let [r,g,b]=rgb;
    let v=r.max(g).max(b);
    let d=v-r.min(g).min(b);
    if d==0.0{return rgb;}
    let h=if v==r{(g-b)/d}else if v==g{(b-r)/d+2.0}else{(r-g)/d+4.0};
    let h=(h/6.0+offset).rem_euclid(1.0);
    let s=d/v;
    [1.0,2.0/3.0,1.0/3.0].map(|k|{
        let p=((h+k).rem_euclid(1.0)*6.0-3.0).abs();
        v*((1.0-s)+s*(p-1.0).clamp(0.0,1.0))
    })
}
fn colorize(image:&mut Rgba,tint:[i32;3],hue:f32){
    // SmartTexture.addTexture gives non-white tint precedence over hue.
    if tint==[255;3] && hue.abs()<=0.0001{return;}
    for pixel in image.pixels.chunks_exact_mut(4){
        let rgb=std::array::from_fn(|n|f32::from(pixel[n])/255.0);
        let rgb=if tint!=[255;3]{std::array::from_fn(|n|rgb[n]*tint[n] as f32/255.0)}
            else{hue_shift(rgb,hue)};
        for n in 0..3{pixel[n]=byte(rgb[n]);}
    }
}

/// TextureCombinerCommand default GL_SRC_ALPHA, ONE_MINUS_SRC_ALPHA,
/// and separate alpha ONE, ONE_MINUS_SRC_ALPHA. For each visible part the
/// original bodyMask shader emits diffuse alpha times mask alpha.
fn blend(dst:&mut Rgba,src:&Rgba,mask:Option<&Rgba>){
    let size=dst.size;
    for y in 0..size.1{
        for x in 0..size.0{
            let mask_alpha=mask.map_or(1.0,|m|m.mask_alpha(x,y,size));
            if mask_alpha<=0.0{continue;}
            let p=src.sample(x,y,size);
            let a=p[3]*mask_alpha;
            if a<=0.0{continue;}
            let i=(y as usize*size.0 as usize+x as usize)*4;
            for n in 0..3{dst.pixels[i+n]=byte(p[n]*a+f32::from(dst.pixels[i+n])/255.0*(1.0-a));}
            dst.pixels[i+3]=byte(a+f32::from(dst.pixels[i+3])/255.0*(1.0-a));
        }
    }
}

/// SmartTexture.addRect / TextureCombiner: decal coordinates are authored
/// on the 256x256 UV canvas, independent of the backing texture dimensions.
fn blend_decal(dst:&mut Rgba,src:&Rgba,rect:[u32;4]){
    let [left,top,width,height]=rect;
    let scale=|n:u32,size:u32|(u64::from(n)*u64::from(size)/256) as u32;
    let x0=scale(left,dst.size.0);
    let y0=scale(top,dst.size.1);
    let x1=scale(left.saturating_add(width),dst.size.0);
    let y1=scale(top.saturating_add(height),dst.size.1);
    if x1<=x0||y1<=y0{return;}
    let size=(x1-x0,y1-y0);
    for y in y0..y1.min(dst.size.1){
        for x in x0..x1.min(dst.size.0){
            let p=src.sample(x-x0,y-y0,size);
            let a=p[3];
            let i=(y as usize*dst.size.0 as usize+x as usize)*4;
            for n in 0..3{dst.pixels[i+n]=byte(p[n]*a+f32::from(dst.pixels[i+n])/255.0*(1.0-a));}
            dst.pixels[i+3]=byte(a+f32::from(dst.pixels[i+3])/255.0*(1.0-a));
        }
    }
}

fn selected<'a>(textures:&'a [String],index:i32)->Result<&'a str,String>{
    if textures.len()==1&&index<=0{return Ok(&textures[0]);}
    usize::try_from(index).ok().and_then(|i|textures.get(i)).map(String::as_str)
        .ok_or_else(||format!("unresolved clothing texture choice {index} of {}",textures.len()))
}
fn model_name(clothing:&ClothingItem,female:bool)->Option<&str>{
    let name=if female{&clothing.female_model}else{&clothing.male_model};
    name.as_deref().filter(|n|!n.trim().is_empty()&&!n.eq_ignore_ascii_case("null"))
}
struct Layer{
    texture:Rgba,
    mask:BodyMask,
    folder:String,
    geometry:Option<EquipmentVisual>,
}

pub struct ZombieOutfitVisual {
    pub rgba:Vec<u8>,
    pub size:(u32,u32),
    pub equipment:Vec<EquipmentVisual>,
    /// Items not admitted by this bounded texture/mesh implementation.
    /// Their masks are not applied, so a failed asset cannot erase the skin.
    pub omitted:Vec<String>,
}

pub struct ZombieOutfitVisualLoader{
    root:PathBuf,
    male:EquipmentAssetLoader,
    female:Option<EquipmentAssetLoader>,
    clothing:HashMap<String,ClothingItem>,
    decals:HashMap<String,(String,[u32;4])>,
    textures:HashMap<String,Rc<Rgba>>,
    geometry:HashMap<(bool,String,Option<String>),EquipmentVisual>,
}
impl ZombieOutfitVisualLoader{
    pub fn new(root:&Path)->Result<Self,String>{
        Ok(Self{root:root.to_owned(),male:EquipmentAssetLoader::new(root,false)?,female:None,
            clothing:HashMap::new(),decals:HashMap::new(),textures:HashMap::new(),geometry:HashMap::new()})
    }
    fn texture(&mut self,name:&str)->Result<Rc<Rgba>,String>{
        let key=name.to_ascii_lowercase();
        if let Some(t)=self.textures.get(&key){return Ok(Rc::clone(t));}
        let path=asset_path(&self.root,name)?;
        let bytes=std::fs::read(&path).map_err(|e|format!("{}: {e}",path.display()))?;
        let (pixels,w,h)=zomboid_content::atlas::decode_png(&bytes)?;
        if w==0||h==0{return Err(format!("empty clothing texture {name}"));}
        let img=Rc::new(Rgba{pixels,size:(w,h)});
        self.textures.insert(key,Rc::clone(&img));
        Ok(img)
    }
    fn clothing(&mut self,name:&str)->Result<ClothingItem,String>{
        if let Some(c)=self.clothing.get(name){return Ok(c.clone());}
        let c=self.male.load_clothing_item(name)?;
        self.clothing.insert(name.to_owned(),c.clone());
        Ok(c)
    }
    fn decal(&mut self,name:&str,texture:&mut Rgba)->Result<(),String>{
        if name.is_empty()||name.contains(['/', '\\', ':', '.']){return Err("invalid clothing decal name".into());}
        let (path,rect)=if let Some(d)=self.decals.get(name){d.clone()}else{
            let path=asset_path(&self.root,&format!("media/clothing/clothingDecals/{name}.xml"))?;
            let xml=parse_xml(&path)?;
            if xml.name!="clothingDecal"{return Err("invalid clothing decal XML".into());}
            let field=|key:&str|xml.elements().find(|e|e.name==key).map(|e|e.text());
            let number=|key:&str|field(key).and_then(|s|s.trim().parse::<u32>().ok()).ok_or_else(||format!("invalid decal {key}"));
            let file=field("texture").filter(|s|!s.trim().is_empty()).ok_or("missing decal texture")?;
            let rect=[number("x")?,number("y")?,number("width")?,number("height")?];
            if rect[2]==0||rect[3]==0{return Err("empty decal rectangle".into());}
            let data=(format!("media/textures/{file}.png"),rect);
            self.decals.insert(name.into(),data.clone());
            data
        };
        let decal=self.texture(&path)?;
        blend_decal(texture,&decal,rect);
        Ok(())
    }
    fn garment_geometry(&mut self,clothing:&ClothingItem,name:&str,female:bool,skin:&SkinningData)->Result<EquipmentVisual,String>{
        let key=(female,name.to_ascii_lowercase(),clothing.attach_bone.clone());
        if let Some(g)=self.geometry.get(&key){return Ok(g.clone());}
        if female&&self.female.is_none(){self.female=Some(EquipmentAssetLoader::new(&self.root,true)?);}
        let loader=if female{self.female.as_ref().ok_or("missing female clothing loader")?}else{&self.male};
        let geometry=loader.load_worn_geometry(clothing,name,skin)?;
        self.geometry.insert(key,geometry.clone());
        Ok(geometry)
    }
    fn visible_masks(&mut self,mask:BodyMask,folder:&str)->Result<Vec<Rc<Rgba>>,String>{
        if mask.is_all(){return Ok(Vec::new());}
        PARTS.iter().filter(|&&(i,_)|mask.0[i]).map(|&(_,name)|self.texture(&format!("{folder}/{name}.png"))).collect()
    }
    fn apply_layer(&mut self,dst:&mut Rgba,texture:&Rgba,mask:BodyMask,folder:&str)->Result<(),String>{
        if mask.is_all(){blend(dst,texture,None);}
        else{
            for part in self.visible_masks(mask,folder)?{blend(dst,texture,Some(&part));}
        }
        Ok(())
    }
    fn make_layer(&mut self,clothing:&ClothingItem,item:&ItemVisual,female:bool,skin:&SkinningData,
        visible:BodyMask,underlay:&str)->Result<Layer,String>{
        if !item.alternate_model_name.is_empty(){return Err("alternate hand/drainable clothing item".into());}
        let name=model_name(clothing,female);
        let texture_name=if name.is_some(){selected(&clothing.texture_choices,item.texture_choice)?}
            else{selected(&clothing.base_textures,item.base_texture)?};
        let mut texture=(*self.texture(&format!("media/textures/{texture_name}.png"))?).clone();
        let tint=if clothing.allow_random_tint{
            item.tint.ok_or("outfit tint not resolved")?
        }else{[255;3]};
        let hue=if clothing.allow_random_hue{
            if !item.hue.is_finite(){return Err("outfit hue not resolved".into());}
            item.hue
        }else{0.0};
        colorize(&mut texture,tint,hue);
        if let Some(decal)=item.decal.as_deref().filter(|d|!d.is_empty()){
            // Missing optional prints must not remove the underlying garment.
            if let Err(e)=self.decal(decal,&mut texture){log::warn!("zombie clothing decal {decal}: {e}");}
        }
        let geometry=name.map(|n|self.garment_geometry(clothing,n,female,skin)).transpose()?;
        let mut folder=clothing.masks_folder.as_deref().unwrap_or(MASKS_FOLDER_DEFAULT);
        if folder.eq_ignore_ascii_case(MASKS_FOLDER_DEFAULT){folder=underlay;}
        let mask=if folder.eq_ignore_ascii_case("none")||folder.to_ascii_lowercase().contains("clothes/hat/masks"){
            BodyMask::all()
        }else{visible};
        // Resolve all mask assets before committing this garment's body mask.
        self.visible_masks(mask,folder)?;
        Ok(Layer{texture,mask,folder:folder.to_owned(),geometry})
    }
    /// ModelInstanceTextureCreator.init/render: walk outer to inner to
    /// accumulate visibility, then composite inner to outer. Uses the actual
    /// skin UV texture and actual gendered garment meshes, with no RNG draws.
    /// Source skinning must be the shared Human animation skeleton.
    pub fn load(&mut self,female:bool,skin_name:&str,items:&[ItemVisual],skinning:&SkinningData)->Result<ZombieOutfitVisual,String>{
        let (pixels,w,h)=load_body_texture(&self.root,skin_name)?;
        let skin=Rgba{pixels,size:(w,h)};
        let mut mask=BodyMask::all();
        let mut underlay=MASKS_FOLDER_DEFAULT.to_owned();
        let mut layers=Vec::new();
        let mut omitted=Vec::new();
        for item in items.iter().rev(){
            let result=(||{
                let c=self.clothing(&item.clothing_item_name)?;
                let layer=self.make_layer(&c,item,female,skinning,mask,&underlay)?;
                let mut next_mask=mask;
                for &part in &c.masks{next_mask.hide(part);}
                let next_folder=c.underlay_masks_folder.as_deref().filter(|f|!f.eq_ignore_ascii_case(MASKS_FOLDER_DEFAULT))
                    .unwrap_or(&underlay).to_owned();
                self.visible_masks(next_mask,&next_folder)?;
                Ok::<_,String>((layer,next_mask,next_folder))
            })();
            match result{
                Ok((layer,next_mask,next_folder))=>{
                    mask=next_mask;
                    underlay=next_folder;
                    layers.push(layer);
                }
                Err(e)=>omitted.push(format!("{} ({}): {e}",item.full_type,item.clothing_item_name)),
            }
        }
        let mut size=skin.size;
        for layer in &layers{
            if layer.geometry.is_none(){size=(size.0.max(layer.texture.size.0),size.1.max(layer.texture.size.1));}
        }
        let mut body=Rgba::clear(size);
        self.apply_layer(&mut body,&skin,mask,&underlay)?;
        let mut equipment=Vec::new();
        for layer in layers.into_iter().rev(){
            if let Some(mesh)=layer.geometry{
                let texture=if layer.mask.is_all(){layer.texture}else{
                    let mut out=Rgba::clear(layer.texture.size);
                    self.apply_layer(&mut out,&layer.texture,layer.mask,&layer.folder)?;
                    out
                };
                equipment.push(mesh.with_texture(texture.pixels,texture.size));
            }else{
                self.apply_layer(&mut body,&layer.texture,layer.mask,&layer.folder)?;
            }
        }
        Ok(ZombieOutfitVisual{rgba:body.pixels,size:body.size,equipment,omitted})
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn body_mask_subdivisions_and_texture_compositing(){
        let mut mask=BodyMask::all();
        mask.hide(1);
        mask.hide(2);
        assert!(!mask.0[12]&&!mask.0[13]&&!mask.0[14]&&!mask.0[15]);
        assert!(mask.0[0]&&mask.0[7]&&mask.0[9]);
        let src=Rgba{pixels:vec![200,100,50,255,200,100,50,255],size:(2,1)};
        let mask=Rgba{pixels:vec![0,0,0,255,0,0,0,0],size:(2,1)};
        let mut dst=Rgba::clear((2,1));
        blend(&mut dst,&src,Some(&mask));
        assert_eq!(dst.pixels,[200,100,50,255,0,0,0,0]);
        colorize(&mut dst,[128,255,255],0.5);
        assert_eq!(dst.pixels,[100,100,50,255,0,0,0,0]);
        let mut red=Rgba{pixels:vec![255,0,0,255],size:(1,1)};
        colorize(&mut red,[255;3],1.0/3.0);
        assert_eq!(red.pixels,[0,255,0,255]);
        let mut decal_canvas=Rgba::clear((256,256));
        blend_decal(&mut decal_canvas,&red,[20,30,10,8]);
        let at=|x:usize,y:usize| &decal_canvas.pixels[(y*256+x)*4..(y*256+x)*4+4];
        assert_eq!(at(20,30),[0,255,0,255]);
        assert_eq!(at(29,37),[0,255,0,255]);
        assert_eq!(at(30,37),[0,0,0,0]);
    }
    #[test]
    #[ignore="requires original game assets (PZ_ROOT)"]
    fn original_zombie_outfit_uv_and_trousers(){
        use zomboid_engine::zombie::{core::skinnedmodel::animation::animation_clips::AnimationClips,
            zomboid_file_system::ZomboidFileSystem};
        let root=PathBuf::from(std::env::var_os("PZ_ROOT").expect("PZ_ROOT"));
        let fs=ZomboidFileSystem::init(&root).unwrap();
        let (clips,_)=AnimationClips::load_with_keyframes(&fs,"Human").unwrap();
        let source=clips.skinning_data().unwrap();
        let mut loader=ZombieOutfitVisualLoader::new(&root).unwrap();
        let item=|name:&str|ItemVisual{clothing_item_name:name.into(),base_texture:0,texture_choice:0,tint:Some([128,192,255]),hue:0.0,..Default::default()};
        let items=[item("Tshirt_DefaultTEXTURE_TINT"),item("Shoes_Random"),item("Trousers_Denim")];
        for (female,skin) in [(false,"M_ZedBody01_level1"),(true,"F_ZedBody01_level1")]{
            let (naked,_,_)=load_body_texture(&root,skin).unwrap();
            let rendered=loader.load(female,skin,&items,source).unwrap();
            assert!(rendered.omitted.is_empty(),"{:?}",rendered.omitted);
            assert_eq!(rendered.equipment.len(),1);
            assert_eq!(rendered.size,(256,256));
            assert_ne!(rendered.rgba,naked);
            // Pants hide the original leg/body UV, their mesh supplies the
            // visible surface. T-shirt/shoes remain actual opaque UV layers.
            assert!(rendered.rgba.chunks_exact(4).zip(naked.chunks_exact(4))
                .any(|(a,b)|a[3]==0&&b[3]==255));
            assert!(rendered.rgba.chunks_exact(4).zip(naked.chunks_exact(4))
                .any(|(a,b)|a[3]==255&&b[3]==255&&a[..3]!=b[..3]));
            // Actual authored TShirtRJ print changes the clothing texture
            // without altering the selected trousers mesh.
            let mut printed=items.clone();
            printed[0].decal=Some("TShirtRJ".into());
            let printed=loader.load(female,skin,&printed,source).unwrap();
            assert!(printed.omitted.is_empty());
            assert_eq!(printed.equipment.len(),1);
            assert_ne!(printed.rgba,rendered.rgba);
        }
    }
}

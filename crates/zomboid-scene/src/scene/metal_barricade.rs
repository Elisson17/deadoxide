//! Original metal barricade actions, bounded to ordinary resident windows.
use super::{Scene,WindowTarget,IsoDirections,IsoFlagType,ObjectKind};
use zomboid_engine::zombie::iso::iso_object::{IsoObject,IsoBarricade};
use zomboid_engine::zombie::inventory::runtime::{World,ContainerId,ItemId,item::Kind};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum MetalBarricadeAction {
    Sheet{torch:ItemId,material:ItemId},
    Bars{torch:ItemId,material:ItemId},
    Remove{torch:ItemId},
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct MetalBarricadeMutation {
    pub target:WindowTarget,
    pub health:i32,
    pub bars:bool,
}
pub fn metal_strength(welding:i32,woodwork:i32)->f32 {
    let l=if (2..=10).contains(&welding){welding}else{woodwork};
    match l {2=>1.1,3=>1.14,4=>1.18,5=>1.22,6=>1.26,7=>1.3,8=>1.34,9=>1.4,10=>1.5,_=>1.0}
}
fn direction(t:WindowTarget)->IsoDirections {
    if t.square==t.span.0 {if t.north{IsoDirections::N}else{IsoDirections::W}}
    else if t.north{IsoDirections::S}else{IsoDirections::E}
}
fn sprite_name(d:IsoDirections,bars:bool,h:i32)->String{
    let n=if bars{match d{IsoDirections::W=>55,IsoDirections::N=>53,IsoDirections::E=>52,_=>54}}
        else{(match d{IsoDirections::W=>24,IsoDirections::N=>25,IsoDirections::E=>28,_=>29})+if h<=2500{2}else{0}};
    format!("constructedobjects_01_{n}")
}
fn owned(w:&World<'_>,root:ContainerId,id:ItemId,ty:&str)->Result<(),String>{
    let i=w.items.get(id).ok_or("missing equipped item")?;
    if i.full_type!=ty||i.container!=Some(root)||!w.containers.get(root).is_some_and(|c|c.items.iter().filter(|&&h|h==id).count()==1){
        return Err(format!("expected owned equipped {ty}"));
    }
    Ok(())
}
impl Scene {
    pub fn validate_metal_barricade(&self,m:MetalBarricadeMutation)->Result<(),String>{
        let t=m.target;
        self.revalidate_window(t)?;
        self.require_window_landing(t)?;
        let st=self.state.as_ref().ok_or("player world unavailable")?;
        if let Some(save)=st.stream.as_ref().and_then(|s|s.save.as_ref()).or(st.fixed_save.as_ref()){
            save.construction_zones.as_ref().map_err(Clone::clone)?;
        }
        if m.health==0{
            let b=t.barricade.ok_or("no character-side metal barricade")?;
            if b.num_planks()!=0 || (if m.bars{b.metal_bar_health<=0||b.metal_health>0}else{b.metal_health<=0||b.metal_bar_health>0}){
                return Err("wrong barricade variant".into());
            }
            if t.span.0==t.square&&b.object_index<=t.object_index{return Err("removal shifts window identity".into());}
        }else if !(1..=7500).contains(&m.health)||t.barricade.is_some()||!st.world.sprites.named_map.contains_key(&sprite_name(direction(t),m.bars,m.health)){
            return Err("occupied side, invalid health or missing metal barricade sprite".into());
        }
        Ok(())
    }
    /// Caller supplies equipped primary/secondary identities and an isolated
    /// inventory World; discard staging on error. Scene stays untouched.
    pub fn prepare_metal_barricade(&self,t:WindowTarget,w:&mut World<'_>,root:ContainerId,a:MetalBarricadeAction,strength:f32)->Result<MetalBarricadeMutation,String>{
        let torch=match a{MetalBarricadeAction::Sheet{torch,..}|MetalBarricadeAction::Bars{torch,..}|MetalBarricadeAction::Remove{torch}=>torch};
        owned(w,root,torch,"Base.BlowTorch")?;
        if !matches!(w.items[torch].kind,Kind::Drainable(_))||w.items[torch].uses<=0||w.items[torch].broken{return Err("usable blowtorch required".into());}
        let m=match a{
            MetalBarricadeAction::Bars{material,..}=>{
                owned(w,root,material,"Base.MetalBar")?;
                let i=&w.items[material];
                if !matches!(i.kind,Kind::WindowTool)||i.condition<=0||i.condition_max<=0||i.condition>i.condition_max||!strength.is_finite()||!(1.0..=1.5).contains(&strength){return Err("invalid bar material or strength".into());}
                let condition=i.condition;
                let consume:Vec<_>=w.containers[root].items.iter().copied().filter(|&j|w.items.get(j).is_some_and(|i|i.full_type=="Base.MetalBar")).take(3).collect();
                if consume.len()!=3{return Err("three root MetalBar items required".into());}
                for &j in &consume {
                    owned(w,root,j,"Base.MetalBar")?;
                    if !matches!(w.items[j].kind,Kind::WindowTool)||w.items[j].condition_max!=i.condition_max{return Err("unsupported bar material codec or condition maximum".into());}
                }
                let health=((condition as f32/i.condition_max as f32*5000.0) as i32 as f32*strength) as i32;
                let m=MetalBarricadeMutation{target:t,health,bars:true};
                self.validate_metal_barricade(m)?;
                for j in consume {w.remove_item(root,j)?;}
                m
            }
            MetalBarricadeAction::Sheet{material,..}=>{
                owned(w,root,material,"Base.SheetMetal")?;
                let i=&w.items[material];
                if !matches!(i.kind,Kind::Combo)||i.condition<=0||i.condition_max<=0||i.condition>i.condition_max||!strength.is_finite()||!(1.0..=1.5).contains(&strength){return Err("invalid sheet material or strength".into());}
                let health=((i.condition as f32/i.condition_max as f32*5000.0) as i32 as f32*strength) as i32;
                let m=MetalBarricadeMutation{target:t,health,bars:false};
                self.validate_metal_barricade(m)?;
                // Lua RemoveAll consumes first matching root item, but uses
                // secondary-hand condition. Bound to identical admitted type.
                let consume=w.containers[root].items.iter().copied().find(|&j|w.items[j].full_type=="Base.SheetMetal").ok_or("sheet missing")?;
                if !matches!(w.items[consume].kind,Kind::Combo)||w.items[consume].container!=Some(root){return Err("unsupported sheet ownership".into());}
                w.remove_item(root,consume)?;
                m
            }
            MetalBarricadeAction::Remove{..}=>{
                let b=t.barricade.ok_or("no character-side barricade")?;
                let bars=b.metal_bar_health>0 && b.metal_health<=0;
                let m=MetalBarricadeMutation{target:t,health:0,bars};
                self.validate_metal_barricade(m)?;
                let ty=if bars{"Base.MetalBar"}else{"Base.SheetMetal"};
                let i=w.create_item(ty)?.ok_or("missing original metal material script")?;
                if bars && !matches!(w.items[i].kind,Kind::WindowTool){return Err("returned MetalBar codec not admitted".into());}
                let condition=if bars{
                    // IsoBarricade.removeMetalBar uses MIN, not MAX, and
                    // nominal health 3000 even when addMetalBar used 5000.
                    (w.items[i].condition_max as f32*(b.metal_bar_health as f32/3000.0).min(1.0)).min(1.0) as i32
                }else{
                    (w.items[i].condition_max as f32*(b.metal_health as f32/5000.0).min(1.0)).max(1.0) as i32
                };
                w.set_condition(i,condition)?;
                if w.add_item(root,i)?!=i{return Err("returned metal ID collision".into());}
                if bars {
                    // ISUnbarricadeAction.complete creates two further bars
                    // and copies the first returned bar's condition.
                    let condition=w.items[i].condition;
                    for _ in 0..2 {
                        let j=w.create_item(ty)?.ok_or("missing original MetalBar script")?;
                        if !matches!(w.items[j].kind,Kind::WindowTool){return Err("returned MetalBar codec not admitted".into());}
                        w.set_condition(j,condition)?;
                        if w.add_item(root,j)?!=j{return Err("returned metal bar ID collision".into());}
                    }
                }
                m
            }
        };
        w.use_item(torch)?;
        Ok(m)
    }
    pub fn apply_metal_barricade_unrebuilt(&mut self,m:MetalBarricadeMutation)->Result<(),String>{
        self.validate_metal_barricade(m)?;
        let t=m.target;
        let side=t.span.0;
        let dir=direction(t);
        let st=self.state.as_mut().ok_or("player world unavailable")?;
        let sprite=if m.health>0{Some(*st.world.sprites.named_map.get(&sprite_name(dir,m.bars,m.health)).ok_or("missing metal sprite")?)}else{None};
        let ci=st.chunk(side.0,side.1).ok_or("barricade chunk not resident")?;
        let sq=st.chunks[ci].get_grid_square_mut(side.0.rem_euclid(8),side.1.rem_euclid(8),side.2).ok_or("barricade square not resident")?;
        // ISBarricadeAction/ISUnbarricadeAction -> buildUtil.setHaveConstruction:
        // mark the object's square's original zone, not the actor's side.
        if let Some(save)=st.stream.as_mut().and_then(|s|s.save.as_mut()).or(st.fixed_save.as_mut()){
            if let Some(zones)=save.construction_zones.as_mut().map_err(|e|e.clone())?{
                zones.mark(&st.world.meta_grid,t.square)?;
            }
        }
        if let Some(old)=t.barricade{
            sq.remove_object(old.object_index);
        }else{
            let mut obj=IsoObject::new(ObjectKind::IsoBarricade(IsoBarricade{direction:dir,plank_health:[0;4],metal_health:if m.bars{0}else{m.health},metal_bar_health:if m.bars{m.health}else{0}}),sprite);
            obj.special=true;
            let index=if side==t.square{t.object_index+1}
                else if let Some(c)=t.curtain.filter(|c|c.square==side){c.object_index}
                else{sq.objects.iter().rposition(|o|o.has_property(&st.world.sprites,IsoFlagType::solidfloor)).map_or(sq.objects.len(),|i|i+1)};
            sq.insert_object(index,obj);
        }
        sq.recalc_properties(&st.world.sprites);
        self.touch_window_square(side);
        Ok(())
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn original_sprite_variants(){
        assert_eq!(sprite_name(IsoDirections::N,false,2501),"constructedobjects_01_25");
        assert_eq!(sprite_name(IsoDirections::N,false,2500),"constructedobjects_01_27");
        assert_eq!(sprite_name(IsoDirections::E,true,5000),"constructedobjects_01_52");
        assert_eq!(metal_strength(1,10),1.5);
        assert_eq!(metal_strength(2,10),1.1);
    }
    #[test]
    #[ignore="requires installed game and original MetalBarricadeFixtureProbe output"]
    fn original_metal_sheet_native_roundtrip()->anyhow::Result<()>{
        original_metal_native_roundtrip(false)
    }
    #[test]
    #[ignore="requires installed game and original MetalBarricadeFixtureProbe output"]
    fn original_metal_bars_native_roundtrip()->anyhow::Result<()>{
        original_metal_native_roundtrip(true)
    }
    fn original_metal_native_roundtrip(bars:bool)->anyhow::Result<()>{
        use zomboid_engine::zombie::iso::{iso_chunk::IsoChunk,chunk_save::SaveLoadContext};
        use zomboid_engine::zombie::inventory::{runtime::Scripts,inventory_item_factory::InventoryItemFactory};
        use zomboid_engine::zombie::sandbox_options::SandboxOptions;
        use zomboid_engine::zombie::core::random::rand_abstract::RandAbstract;
        let root=std::path::PathBuf::from(std::env::var("DEADOXIDE_GAME_ROOT")?);
        let dir=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(if bars {"../../target/oracle/bars-player-probe/pz-oracle-bars-player/Saves/Multiplayer/oracle"} else {"../../target/oracle/metal-barricade-probe/pz-oracle-metal-barricade/Saves/Multiplayer/oracle"});
        let save=super::super::SaveFiles::open(&root,&dir)?;
        let mut scene=super::super::load_streaming(&root,None,8283.5,11667.5,4,false)?;
        let factory=InventoryItemFactory::new(&save.dictionary,&save.scripts,save.recorded_media.clone(),&save.recorded_media_lua);
        let mut rng=RandAbstract::new(zomboid_engine::java::Random::new(0));
        let mut load=|st:&mut super::super::SceneState,name:&str|->anyhow::Result<IsoChunk>{
            let mut ctx=SaveLoadContext{sprites:&mut st.world.sprites,alias:&st.world.alias,dictionary:&save.dictionary,items:&factory,meta_grid:&mut st.world.meta_grid,rand:&mut rng,has_lot_header:false};
            let ch=IsoChunk::load_from_buffer(&std::fs::read(dir.join(name))?,1035,1458,&mut ctx).map_err(anyhow::Error::msg)?;
            let meta=ch.save.as_ref().unwrap();
            assert!(!meta.crc_mismatch&&!meta.length_mismatch);
            Ok(ch)
        };
        let st=scene.state.as_mut().unwrap();
        let before=if bars {None} else {Some(load(st,"fixture_before.bin")?)};
        let original=load(st,if bars{"fixture_bars.bin"}else{"fixture_sheet.bin"})?;
        let removed=load(st,if bars{"fixture_bars_removed.bin"}else{"fixture_removed.bin"})?;
        if let Some(before)=before {
            assert_eq!(before.get_grid_square(3,3,0).unwrap().objects.len(),
                removed.get_grid_square(3,3,0).unwrap().objects.len());
        }
        if bars {
            assert!(!removed.get_grid_square(3,3,0).unwrap().objects.iter().any(|o|matches!(o.kind,ObjectKind::IsoBarricade(_))));
        }
        let expected=original.get_grid_square(3,3,0).unwrap().objects.iter()
            .find(|o|matches!(o.kind,ObjectKind::IsoBarricade(_))).unwrap();
        // Use an admitted actual authored window, not the unsupported saved
        // window geometry in the controlled Java chunk. Compare the exact
        // resulting original native barricade class and sprite independently.
        let (_,_,t)=scene.find_window_aux_fixture().expect("authored window with clear adjacent floors");
        let (x,y,z)=t.span.0;
        let (lx,ly)=(x.rem_euclid(8),y.rem_euclid(8));
        let st=scene.state.as_ref().unwrap();
        let ci=st.chunk(x,y).unwrap();
        let count=st.chunks[ci].get_grid_square(lx,ly,z).unwrap().objects.len();
        eprintln!("metal sheet authored fixture {t:?}");
        let scripts=Scripts::from_dictionary(&save.scripts,&save.dictionary);
        let mut w=World::new(&scripts,SandboxOptions::default(),1.0,42);
        if bars{
            use zomboid_engine::java_nio::{ByteBuffer,ByteBufferWriter};
            let mut check=World::new(&scripts,SandboxOptions::default(),1.0,42);
            let raw=std::fs::read(dir.join("fixture_bar_modified.bin"))?;
            let mut frame=ByteBufferWriter::new();frame.put_int(raw.len() as i32);frame.put_bytes(&raw);
            assert!(check.load_item(&mut ByteBuffer::wrap(frame.bytes()),249).is_err(),"modified weapon fields silently accepted");
        }
        let inv=w.new_container("inventory",50);
        let torch=w.add_item_type(inv,"Base.BlowTorch").map_err(anyhow::Error::msg)?.unwrap();
        let ty=if bars{"Base.MetalBar"}else{"Base.SheetMetal"};
        let first=w.add_item_type(inv,ty).map_err(anyhow::Error::msg)?.unwrap();
        let material=w.add_item_type(inv,ty).map_err(anyhow::Error::msg)?.unwrap();
        let uses=w.items[torch].uses;
        let cond=w.items[material].condition_max/2;
        if bars {assert_eq!((cond,w.items[material].condition_max),(4,8));}
        w.set_condition(material,cond).map_err(anyhow::Error::msg)?;
        assert!(scene.prepare_metal_barricade(t,&mut w,inv,MetalBarricadeAction::Sheet{torch:first,material},1.0).is_err());
        assert_eq!(w.items[torch].uses,uses);
        let a=if bars{MetalBarricadeAction::Bars{torch,material}}else{MetalBarricadeAction::Sheet{torch,material}};
        if bars {
            w.set_current_uses(torch,0);
            assert!(scene.prepare_metal_barricade(t,&mut w,inv,a,1.0).is_err(),"empty torch admitted");
            w.set_current_uses(torch,uses);
            // Only two root bars: no tool use or inventory mutation.
            let initial=w.containers[inv].items.clone();
            assert!(scene.prepare_metal_barricade(t,&mut w,inv,a,1.0).is_err());
            assert_eq!(w.containers[inv].items,initial);
            assert_eq!(w.items[torch].uses,uses);
            let third=w.add_item_type(inv,ty).map_err(anyhow::Error::msg)?.unwrap();
            let fourth=w.add_item_type(inv,ty).map_err(anyhow::Error::msg)?.unwrap();
            assert!(scene.prepare_metal_barricade(t,&mut w,inv,MetalBarricadeAction::Bars{torch,material:torch},1.0).is_err());
            let m=scene.prepare_metal_barricade(t,&mut w,inv,a,1.0).map_err(anyhow::Error::msg)?;
            assert_eq!(w.items[material].container,None);
            assert_eq!(w.items[third].container,None);
            assert_eq!(w.items[fourth].container,Some(inv));
            assert!(m.bars);
            assert_eq!(m.health,2500);
            // Restore only the scene mutation below, not the inventory.
            assert_eq!(m.health,((cond as f32/w.items[material].condition_max as f32)*5000.0) as i32);
            scene.apply_metal_barricade_unrebuilt(m).map_err(anyhow::Error::msg)?;
            assert!(scene.apply_metal_barricade_unrebuilt(m).is_err());
        }else{
            let m=scene.prepare_metal_barricade(t,&mut w,inv,a,1.0).map_err(anyhow::Error::msg)?;
            assert_eq!(w.items[material].container,Some(inv));
            scene.apply_metal_barricade_unrebuilt(m).map_err(anyhow::Error::msg)?;
            assert!(scene.apply_metal_barricade_unrebuilt(m).is_err());
        }
        assert_eq!(w.items[torch].uses,uses-1);
        assert_eq!(w.items[first].container,None);
        let after=scene.observe_window(t).map_err(anyhow::Error::msg)?;
        let b=after.barricade.unwrap();
        let st=scene.state.as_mut().unwrap();
        let actual=&st.chunks[ci].get_grid_square(lx,ly,z).unwrap().objects[b.object_index];
        let ObjectKind::IsoBarricade(mut expected_kind)=expected.kind.clone() else{unreachable!()};
        // The Java control is north-facing. Transform only the direction
        // using the actual authored edge; health fields must match exactly.
        expected_kind.direction=direction(t);
        assert_eq!(actual.kind,ObjectKind::IsoBarricade(expected_kind.clone()));
        let name=expected_kind.sprite_name().unwrap();
        assert_eq!(actual.sprite.and_then(|r|st.world.sprites.sprite(r).name.as_deref()),Some(name.as_str()));
        let actual_sprite=actual.sprite;
        assert!(actual.special&&expected.special);
        let bytes=st.chunks[ci].save_to_buffer(&st.world.sprites,Some(&save.dictionary)).map_err(anyhow::Error::msg)?;
        let mut ctx=SaveLoadContext{sprites:&mut st.world.sprites,alias:&st.world.alias,dictionary:&save.dictionary,items:&factory,meta_grid:&mut st.world.meta_grid,rand:&mut rng,has_lot_header:false};
        let restored=IsoChunk::load_from_buffer(&bytes,x.div_euclid(8),y.div_euclid(8),&mut ctx).map_err(anyhow::Error::msg)?;
        let reloaded=&restored.get_grid_square(lx,ly,z).unwrap().objects[b.object_index];
        assert_eq!(reloaded.kind,ObjectKind::IsoBarricade(expected_kind));
        assert_eq!(reloaded.sprite,actual_sprite);
        assert!(reloaded.special);
        // Replace the resident chunk with its actual native decoding. All
        // square/object save metadata now exists, as after a restart.
        let mut restored=restored;
        for zz in restored.get_min_level()..=restored.get_max_level() {
            for xx in 0..8 { for yy in 0..8 {
                if let Some(sq)=restored.get_grid_square_mut(xx,yy,zz) {
                    sq.recalc_properties(&st.world.sprites);
                }
            }}
        }
        st.chunks[ci]=restored;
        let after=scene.observe_window(after).map_err(anyhow::Error::msg)?;
        assert_eq!(after.barricade,Some(b));
        assert!(scene.validate_metal_barricade(MetalBarricadeMutation{target:after,health:0,bars:!bars}).is_err());
        let before_count=w.containers[inv].items.len();
        let m=scene.prepare_metal_barricade(after,&mut w,inv,MetalBarricadeAction::Remove{torch},1.0).map_err(anyhow::Error::msg)?;
        assert_eq!(m.bars,bars);
        assert_eq!(w.items[torch].uses,uses-2);
        let returned=*w.containers[inv].items.last().unwrap();
        assert_ne!(returned,material);
        assert_eq!(w.items[returned].full_type,ty);
        if bars {
            assert_eq!(w.containers[inv].items.len(),before_count+3);
            for &j in &w.containers[inv].items[before_count..] {
                assert_eq!(w.items[j].full_type,ty);
                assert_eq!(w.items[j].condition,1);
                assert_eq!(w.items[j].condition,(w.items[j].condition_max as f32*(b.metal_bar_health as f32/3000.0).min(1.0)).min(1.0) as i32);
            }
        }else{
            assert_eq!(w.items[returned].condition,cond.max(1));
        }
        scene.apply_metal_barricade_unrebuilt(m).map_err(anyhow::Error::msg)?;
        assert!(scene.observe_window(after).map_err(anyhow::Error::msg)?.barricade.is_none());
        let st=scene.state.as_ref().unwrap();
        assert_eq!(st.chunks[ci].get_grid_square(lx,ly,z).unwrap().objects.len(),count);
        Ok(())
    }

}

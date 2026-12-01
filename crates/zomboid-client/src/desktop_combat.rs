//! Standing blunt-weapon combat bridge. The original actor is constructed
//! lazily for a hit marker, and owns damage, stagger and death state. The
//! marker population/renderer is still diagnostic, not a full zombie manager.
use super::DesktopPlayer;
use std::rc::Rc;
use zomboid_engine::{java::Random,zombie::{
    characters::{
        action::action_group::ActionGroups,
        iso_zombie::{IsoZombie,Lore,ZombieWorld,ZombieAnimAssets,ZombieState},
        iso_zombie_sp::{SinglePlayerWorld,PlayerStandIn},
        iso_zombie_hit::{HitModifiers,HitWielder},
        survivor_factory::SurvivorFactory,
        player_combat::{self,MeleeWeapon,MeleeCritFacts,ShoveOwner,ShoveTarget,ShoveDamageInput},
        player_controller::{MeleeRequest,MeleeContact},
        stats::CharacterStat,
    },
    core::{random::rand_abstract::RandAbstract,translator::Translator,
        skinnedmodel::{advancedanimation::animation_set::AnimationSets,population::outfit_rng::OutfitRng}},
    scripting::objects::moodle_type::MoodleType,
    sandbox_options::Value,
    zomboid_file_system::ZomboidFileSystem,
}};
use zomboid_scene::{scene::{Scene,Mover},sim::Zombie};

#[derive(Default)]
pub(super) struct DesktopCombat {
    world:Option<ZombieWorld>,
    actors:Vec<Option<IsoZombie>>,
}

impl DesktopPlayer {
    fn equipped_melee(&self,scene:&Scene)->Option<(usize,i32,f32,bool,MeleeWeapon)>{
        let inv=&self.controller.player.inventory;
        let i=inv.equipment().primary()?;
        let item=inv.items().get(i)?;
        if item.container!=Some(inv.root)||!inv.containers().get(inv.root)?.items.contains(&i)||item.condition<=0{return None;}
        let scripts=self.inventory_ui.scripts(scene).ok()?;
        let weapon=MeleeWeapon::from_item(scripts.item(item.script)).ok()?;
        Some((i,item.id,item.actual_weight,inv.equipment().secondary()==Some(i),weapon))
    }
    fn melee_targets(&self,scene:&Scene,zombies:&[Zombie],forward:[f32;2])->(ShoveOwner,Vec<ShoveTarget>){
        let pos=self.collision.position();
        let owner=ShoveOwner{position:[pos.x,pos.y,pos.z],forward};
        let targets=zombies.iter().enumerate().filter(|(_,z)|
            z.z==pos.z.floor() as i32&&(z.x-pos.x).abs()<=3.0&&(z.y-pos.y).abs()<=3.0
        ).map(|(id,z)|ShoveTarget{
            id,position:[z.x,z.y,z.z as f32],head:None,pelvis:None,standing:!z.combat_prone,
            shootable:!z.combat_dead,dead:z.combat_dead,fake_dead:false,grapple_only:false,
            lunging_at_owner:false,resident:scene.current_square(z.x,z.y,z.z as f32).is_some(),
            blocked:!scene.ordinary_shove_path(pos,Mover{x:z.x,y:z.y,z:z.z as f32}),
        }).collect();
        (owner,targets)
    }
    pub(super) fn prepare_melee_request(&mut self,scene:&Scene,zombies:&[Zombie],aim:Option<zomboid_engine::zombie::iso::vector2::Vector2>,attack:bool){
        if !attack||self.controller.melee_active(){return;}
        let Some(mut aim)=aim else{return;};
        aim.normalize();
        let Some((item,native_id,_,both_hands,weapon))=self.equipped_melee(scene) else{return;};
        let (owner,targets)=self.melee_targets(scene,zombies,[aim.x,aim.y]);
        let p=&self.controller.player;
        let blunt=p.perk_level("Blunt");
        let skill=weapon.skill_level(blunt,p.perk_level("SmallBlunt"));
        let hits=weapon.select(owner,&targets,blunt,false);
        // Automatic close-target shove and floor attacks are not admitted by
        // the standing weapon bridge.
        if hits.first().is_some_and(|h|h.dist_sq<weapon.min_range*weapon.min_range){return;}
        let chance=hits.first().map(|h|{
            let z=&zombies[h.id];
            let dx=z.x-owner.position[0];let dy=z.y-owner.position[1];
            let len=(dx*dx+dy*dy).sqrt();
            let behind=len>0.0&&(dx*z.heading.cos()+dy*z.heading.sin())/len>0.6;
            weapon.critical(MeleeCritFacts{both_hands,charge_time:p.charge_time,skill,
                endurance:p.moodles.get_moodle_level(MoodleType::Endurance),
                heavy_load:p.moodles.get_moodle_level(MoodleType::HeavyLoad),panic:p.moodles.get_moodle_level(MoodleType::Panic),
                toughness:self.assets.inventory_sandbox().get_int("ZombieLore.Toughness").unwrap_or(2),from_behind:behind})
        });
        self.controller.set_melee_request(Some(MeleeRequest{item,native_id,skill,
            base_speed:weapon.base_speed*if weapon.hit.two_hand_weapon&&!both_hands{0.77}else{1.0},
            speed_multiplier:1.0,critical_chance:chance}));
    }
    fn init_combat_world(&mut self,scene:&Scene)->Result<(),String>{
        if self.combat.world.is_some(){return Ok(());}
        let st=scene.state.as_ref().ok_or("no native combat scene")?;
        let root=&self.equipment_root;
        let fs=ZomboidFileSystem::init(root)?;
        let mut tr=Translator::new(root);
        tr.languages.init(root);
        tr.load_files().map_err(|e|format!("combat translation: {e:?}"))?;
        let lua=std::fs::read_to_string(root.join("media/lua/shared/NPCs/MainCreationMethods.lua")).map_err(|e|e.to_string())?;
        let survivors=SurvivorFactory::from_main_creation_methods(&lua,&mut |k|tr.get_text(k,&[]))?;
        let mut groups=ActionGroups::default();
        let mut sets=AnimationSets::default();
        let anim_assets=ZombieAnimAssets{
            action_group:groups.get_action_group_rc(&fs,"zombie"),
            anim_set:sets.get_animation_set_rc(&fs,"zombie",false)?,
            clips:self.assets.clips.clone(),motion_scale:self.assets.motion_scale,rotation_scale:self.assets.rotation_scale,
        };
        let pos=self.collision.position();
        let mut outfit_rng=OutfitRng::default();
        outfit_rng.set_seed(0x434f4d424154);
        let sandbox=self.assets.inventory_sandbox();
        self.combat.world=Some(ZombieWorld{
            rand:RandAbstract::new(Random::new(0x434f4d424154)),
            outfit_rng,lore:Lore::from_sandbox(sandbox)?,survivors,survivor_id_count:0,multiplier:1.6,raining:false,
            anim_assets:Some(anim_assets),
            sp:Some(SinglePlayerWorld{
                player:PlayerStandIn{x:pos.x,y:pos.y,z:pos.z,width:0.24,health:1.0,critical_hit:false},
                loaded_chunks:st.chunks.iter().map(|c|(c.wx,c.wy)).collect(),
                alias:Rc::new(st.world.alias.clone()),sprites:Rc::new(st.world.sprites.clone()),
                zombie_object_id:1,game_sounds:Some(Rc::new(st.world.scripts.game_sounds.clone())),
                blood_level:sandbox.get_int("BloodLevel").ok_or("missing BloodLevel")?,corpses:Vec::new(),
            }),
        });
        Ok(())
    }
    fn sync_combat_world(&mut self,scene:&Scene,critical:bool){
        if let Some(sp)=self.combat.world.as_mut().and_then(|w|w.sp.as_mut()){
            let pos=self.collision.position();
            sp.player.x=pos.x;sp.player.y=pos.y;sp.player.z=pos.z;sp.player.critical_hit=critical;
            if let Some(st)=scene.state.as_ref(){sp.loaded_chunks=st.chunks.iter().map(|c|(c.wx,c.wy)).collect();}
        }
    }
    pub(super) fn resolve_melee_contact(&mut self,scene:&Scene,zombies:&mut[Zombie],contact:MeleeContact)->Result<(),String>{
        let Some((item,native_id,weight,both_hands,weapon))=self.equipped_melee(scene) else{return Ok(());};
        if item!=contact.item||native_id!=contact.native_id{return Ok(());}
        let dir=self.controller.player.base.forward_direction;
        let (owner,targets)=self.melee_targets(scene,zombies,[dir.x,dir.y]);
        let p=&mut self.controller.player;
        let blunt=p.perk_level("Blunt");
        let skill=weapon.skill_level(blunt,p.perk_level("SmallBlunt"));
        let fitness=p.perk_level("Fitness");
        let asthmatic=if p.has_trait("Asthmatic"){1.2}else{1.0};
        p.stats.remove(CharacterStat::Endurance,weapon.endurance_cost(weight,fitness,blunt,both_hands,true)*asthmatic);
        let multihit=matches!(self.assets.inventory_sandbox().get("MultiHitZombies"),Some(Value::Boolean(true)));
        let hits=weapon.select(owner,&targets,blunt,multihit);
        if hits.is_empty(){return Ok(());}
        self.init_combat_world(scene)?;
        self.sync_combat_world(scene,contact.critical);
        let st=scene.state.as_ref().ok_or("no native combat scene")?;
        let severity=self.assets.inventory_sandbox().get_int("InjurySeverity").ok_or("missing InjurySeverity")?;
        for (hit_index,hit) in hits.iter().enumerate(){
            let target=targets.iter().find(|t|t.id==hit.id).ok_or("melee target lost")?;
            let marker=&mut zombies[hit.id];
            if self.combat.actors.len()<=hit.id{self.combat.actors.resize_with(hit.id+1,||None);}
            let world=self.combat.world.as_mut().ok_or("missing combat world")?;
            let slot=&mut self.combat.actors[hit.id];
            if let Some(sp)=world.sp.as_mut(){sp.zombie_object_id=(hit.id+1) as i32;}
            if slot.is_none(){*slot=Some(IsoZombie::new(world)?);}
            let actor=slot.as_mut().unwrap();
            actor.place(marker.x,marker.y,marker.z as f32);
            actor.sp.current=Some((marker.x.floor() as i32,marker.y.floor() as i32,marker.z));
            actor.character.set_forward_direction(marker.heading.cos(),marker.heading.sin())?;
            if actor.current_state.is_none(){actor.tick_sp(world,st)?;}
            let p=&mut self.controller.player;
            let moodle=|m|p.moodles.get_moodle_level(m);
            let _hit_roll=self.rng.next(100);
            let rolled_damage=self.rng.next_float(weapon.damage.0,weapon.damage.1);
            if self.rng.next(3)!=0{let _=self.rng.next(7);}
            let _part=self.rng.next_range(0,10);
            let split=weapon.damage_split(ShoveDamageInput{
                rolled_damage,strength:p.perk_level("Strength"),
                arms_pain:p.body_damage.body_parts.iter().take(6).map(|b|b.get_pain(severity)).sum(),
                trait_damage_modifier:[("Underweight",0.8),("Very Underweight",0.6),("Emaciated",0.4)].into_iter().filter(|(n,_)|p.has_trait(n)).map(|(_,v)|v).product(),
                panic_level:moodle(MoodleType::Panic),stress_level:moodle(MoodleType::Stress),endurance_level:moodle(MoodleType::Endurance),
                tired_level:moodle(MoodleType::Tired),total_defense:0.0,
            },blunt,both_hands,hit_index);
            let before=actor.character.health;
            let modifiers=HitModifiers{mod_delta:weapon.range_delta(owner,target,blunt),wielder:HitWielder{
                shoving_mod:player_combat::strength_modifier(p.perk_level("Strength")),endurance:p.stats.get(CharacterStat::Endurance),
                strong:p.has_trait("Strong"),weak:p.has_trait("Weak"),weapon_level:skill,both_hands,forward:(dir.x,dir.y),
            },..Default::default()};
            // The native oracle's ordinary stagger reaction is used here;
            // the full named animation hit-reaction graph is not ported.
            let damage=actor.hit_live_sp(world,st,&weapon.hit,split,modifiers)?;
            marker.combat_health=Some(actor.character.health);
            marker.combat_prone=actor.on_floor||actor.sp.knocked_down;
            marker.combat_dead=actor.is_dead();
            marker.combat_reacting=true;
            marker.pending_move=Some([0.0,0.0]);
            let ratio=if damage<=0.0{1.0}else{(damage.min(actor.character.health)/weapon.damage.1.max(f32::EPSILON)).clamp(0.0,1.0)};
            p.stats.remove(CharacterStat::Endurance,weapon.endurance_cost(weight,fitness,blunt,both_hands,false)*ratio);
            if actor.is_dead(){p.stats.remove(CharacterStat::Stress,0.02);}
            log::info!("melee {} -> zombie {}: health {:.3} -> {:.3}, critical={}, requested reaction={}",weapon.hit.full_name,hit.id,before,actor.character.health,contact.critical,contact.reaction);
        }
        Ok(())
    }
    pub(super) fn tick_combat_reactions(&mut self,scene:&Scene,zombies:&mut[Zombie])->Result<(),String>{
        self.sync_combat_world(scene,false);
        let Some(world)=self.combat.world.as_mut()else{return Ok(());};
        let st=scene.state.as_ref().ok_or("no native combat scene")?;
        for (id,(slot,marker)) in self.combat.actors.iter_mut().zip(zombies).enumerate(){
            if !marker.combat_reacting{continue;}
            let Some(actor)=slot.as_mut()else{continue;};
            if scene.current_square(marker.x,marker.y,marker.z as f32).is_none(){continue;}
            if let Some(sp)=world.sp.as_mut(){sp.zombie_object_id=(id+1) as i32;}
            actor.tick_sp(world,st)?;
            marker.combat_health=Some(actor.character.health);
            marker.combat_dead=actor.is_dead();
            marker.combat_prone=actor.on_floor||actor.sp.knocked_down;
            marker.x=actor.character.moving.x;marker.y=actor.character.moving.y;
            marker.heading=actor.character.forward_direction.y.atan2(actor.character.forward_direction.x);
            marker.combat_reacting=if marker.combat_dead{!actor.sp.died_body}else{marker.combat_prone||matches!(actor.current_state,Some(ZombieState::StaggerBack|ZombieState::FallDown|ZombieState::GetUp|ZombieState::OnGround))};
        }
        Ok(())
    }
}

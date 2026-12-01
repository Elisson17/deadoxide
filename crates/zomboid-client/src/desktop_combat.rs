//! Native melee and floor-stomp combat bridge. The original actor is constructed
//! lazily for a hit marker, and owns damage, stagger and death state. The
//! marker population/renderer is still diagnostic, not a full zombie manager.
use super::DesktopPlayer;
use std::rc::Rc;
use zomboid_engine::{java::Random,zombie::{
    characters::{
        action::action_group::ActionGroups,
        iso_zombie::{IsoZombie,Lore,ZombieWorld,ZombieAnimAssets,ZombieState},
        iso_zombie_sp::{SinglePlayerWorld,PlayerStandIn},
        iso_zombie_hit::{HitModifiers,HitWielder,HitWeapon,FloorHit},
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
        let weapon=MeleeWeapon::from_item(scene.state.as_ref()?.world.scripts.items.get(item.script)?).ok()?;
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
        let skill=p.perk_level(weapon.skill_perk());
        let blunt=skill;
        let hits=weapon.select(owner,&targets,blunt,false);
        // Close-target shove is selected by the input bridge before this
        // request is submitted; floor weapon attacks remain unported.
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

    /// CombatManager.calculateAttackVars: the original treats an aimed attack
    /// with bare hands, or an ordinary swing inside MinRange, as a shove.
    pub(super) fn attack_requests_shove(&self,scene:&Scene,zombies:&[Zombie],aim:Option<zomboid_engine::zombie::iso::vector2::Vector2>,attack:bool,weapon_type:&str)->bool {
        if !attack||self.controller.melee_active()||self.controller.stomp_active(){return false;}
        let Some(mut dir)=aim else{return false;};
        if weapon_type.is_empty()||weapon_type=="unarmed" {return true;}
        dir.normalize();
        let Some((_,_,_,_,weapon))=self.equipped_melee(scene) else{return false;};
        let (owner,targets)=self.melee_targets(scene,zombies,[dir.x,dir.y]);
        weapon.needs_close_shove(owner,&targets,self.controller.player.perk_level(weapon.skill_perk()))
    }
    pub(crate) fn init_combat_world(&mut self,scene:&Scene)->Result<(),String>{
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
    /// IsoZombie.Hit / IsoGameCharacter.Hit: ordinary standing shove sets
    /// ignoreDamage and multiplies the range delta by 1.5. Use the same
    /// native actor and reaction graph as a weapon hit, including knockdown.
    pub(super) fn resolve_native_shove(&mut self,scene:&Scene,marker:&mut Zombie,owner:ShoveOwner,target:ShoveTarget,split:f32,critical:bool)->Result<f32,String>{
        self.init_combat_world(scene)?;
        self.sync_combat_world(scene,critical);
        let st=scene.state.as_ref().ok_or("no native combat scene")?;
        let bare=st.world.scripts.items.iter().find(|i|i.module=="Base"&&i.name=="BareHands").ok_or("missing Base.BareHands")?;
        let weapon=HitWeapon::from_item(bare)?;
        let id=target.id;
        if self.combat.actors.len()<=id{self.combat.actors.resize_with(id+1,||None);}
        let world=self.combat.world.as_mut().ok_or("missing combat world")?;
        let slot=&mut self.combat.actors[id];
        if let Some(sp)=world.sp.as_mut(){sp.zombie_object_id=(id+1) as i32;}
        // Diagnostic traces can replace a marker with a fresh Zombie at the
        // same index. Do not transfer the old actor's health/fall state.
        if slot.is_none()||marker.combat_health.is_none(){*slot=Some(IsoZombie::new(world)?);}
        let actor=slot.as_mut().ok_or("missing native shove actor")?;
        actor.place(marker.x,marker.y,marker.z as f32);
        actor.sp.current=Some((marker.x.floor() as i32,marker.y.floor() as i32,marker.z));
        actor.character.set_forward_direction(marker.heading.cos(),marker.heading.sin())?;
        if actor.current_state.is_none(){actor.tick_sp(world,st)?;}
        let p=&self.controller.player;
        let mods=HitModifiers{ignore_damage:true,mod_delta:player_combat::shove_range_delta(owner,self.shove_weapon,&target)*1.5,
            wielder:HitWielder{shoving_mod:player_combat::strength_modifier(p.perk_level("Strength")),endurance:p.stats.get(CharacterStat::Endurance),
                strong:p.has_trait("Strong"),weak:p.has_trait("Weak"),weapon_level:0,both_hands:false,forward:(owner.forward[0],owner.forward[1])},..Default::default()};
        let damage=actor.hit_live_sp(world,st,&weapon,split,mods)?;
        marker.combat_health=Some(actor.character.health);
        marker.combat_prone=actor.on_floor||actor.sp.knocked_down;
        marker.combat_dead=actor.is_dead();
        marker.combat_reacting=true;
        marker.pending_move=Some([0.0,0.0]);
        Ok(damage)
    }
    pub(super) fn resolve_melee_contact(&mut self,scene:&Scene,zombies:&mut[Zombie],contact:MeleeContact)->Result<(),String>{
        let Some((item,native_id,weight,both_hands,weapon))=self.equipped_melee(scene) else{return Ok(());};
        if item!=contact.item||native_id!=contact.native_id{return Ok(());}
        let dir=self.controller.player.base.forward_direction;
        let (owner,targets)=self.melee_targets(scene,zombies,[dir.x,dir.y]);
        let p=&mut self.controller.player;
        let skill=p.perk_level(weapon.skill_perk());
        let blunt=skill;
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
            if slot.is_none()||marker.combat_health.is_none(){*slot=Some(IsoZombie::new(world)?);}
            let actor=slot.as_mut().ok_or("missing native melee actor")?;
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
    /// Evaluate the original animation's current skeleton, not invented floor offsets.
    fn stomp_bones(&mut self,id:usize)->Result<Option<[[f32;2];6]>,String>{
        let Some(actor)=self.combat.actors.get_mut(id).and_then(Option::as_mut) else{return Ok(None);};
        if actor.is_dead()||!actor.on_floor||actor.current_state!=Some(ZombieState::OnGround){return Ok(None);}
        let Some(anim)=actor.anim.as_ref()else{return Ok(None);};
        let Some(player)=actor.sp.anim_player.as_mut()else{return Ok(None);};
        player.set_counter_rotation_bone("Bip01");
        let angle=player.get_rendered_angle();
        let skin=self.assets.skinning();
        let pose=player.update_standard_pose_from_clips(&self.assets.clips,anim.animator.tracks(),true)?;
        let mut bones=[[0.0;2];6];
        let (sin,cos)=(angle as f64).sin_cos();
        let pos=&actor.character.moving;
        for (i,name) in ["Bip01_Head","Bip01_Spine","Bip01_L_Calf","Bip01_R_Calf","Bip01_L_Foot","Bip01_R_Foot"].iter().enumerate(){
            let index=*skin.bone_indices.get(name).ok_or_else(||format!("stomp bone missing: {name}"))? as usize;
            let m=pose.model_transforms.get(index).ok_or("stomp pose bone missing")?;
            // Model.vectorToWorldCoords: flip model X, rotate Y, swap Y/Z,
            // scale the horizontal axes by 1.5, then add world position.
            let x=-m.m03 as f64;let z=m.m23 as f64;
            bones[i]=[pos.x+((x*cos-z*sin) as f32)*1.5,pos.y+((x*sin+z*cos) as f32)*1.5];
        }
        Ok(Some(bones))
    }
    pub(super) fn prepare_stomp_request(&mut self,scene:&Scene,zombies:&[Zombie],aim:Option<zomboid_engine::zombie::iso::vector2::Vector2>,melee:bool)->Result<(),String>{
        self.controller.set_stomp_request(None);
        if !melee||self.controller.stomp_active()||self.controller.melee_active(){return Ok(());}
        let dir=aim.unwrap_or(self.controller.player.base.forward_direction);
        let (owner,mut targets)=self.melee_targets(scene,zombies,[dir.x,dir.y]);
        for t in &mut targets{
            if !t.standing {
                if let Some(bones)=self.stomp_bones(t.id)? {
                    t.head=Some([bones[0][0],bones[0][1],t.position[2]]);
                    t.pelvis=Some([bones[1][0],bones[1][1],t.position[2]]);
                }else{t.shootable=false;}
            }
        }
        if let Some(hit)=player_combat::select_stomp_target(owner,self.shove_weapon,&targets){
            self.controller.set_stomp_request(Some(hit.id));
        }
        Ok(())
    }
    pub(super) fn resolve_stomp_contact(&mut self,scene:&Scene,zombies:&mut[Zombie],id:usize)->Result<(),String>{
        let dir=self.controller.player.base.forward_direction;
        let (owner,targets)=self.melee_targets(scene,zombies,[dir.x,dir.y]);
        let Some(target)=targets.iter().find(|t|t.id==id&&!t.standing&&t.resident&&!t.blocked&&!t.dead)else{return Ok(());};
        let p=&mut self.controller.player;
        let fitness=[1.0,0.95,0.92,0.89,0.87,0.85,0.83,0.81,0.79,0.77,0.75]
            .get(p.perk_level("Fitness") as usize).copied().unwrap_or(1.0);
        let loss=self.shove_weight*0.18*fitness*self.shove_endurance_mod*0.3*0.04;
        if self.shove_uses_endurance {p.stats.remove(CharacterStat::Endurance,loss*if p.has_trait("Asthmatic"){1.2}else{1.0});}
        let Some(bones)=self.stomp_bones(id)?else{return Ok(());};
        let Some(bone)=player_combat::stomp_bone_hit(owner,bones)else{return Ok(());};
        let scripts=self.inventory_ui.scripts(scene)?;
        let bare=scripts.item(scripts.find_item("Base.BareHands").ok_or("missing Base.BareHands")?);
        let weapon=HitWeapon::from_item(bare)?;
        self.sync_combat_world(scene,false);
        let p=&mut self.controller.player;
        let moodle=|m|p.moodles.get_moodle_level(m);
        let shoes=zomboid_engine::zombie::scripting::objects::resource_location::ResourceLocation::of("Shoes")?;
        let shoe_power=p.inventory.equipment().worn_item(&shoes).and_then(|i|p.inventory.items()[i].clothing()).map_or(0.5,|c|c.stomp_power);
        let location=match bone{0=>FloorHit::Head(self.rng.next(3)+1),1=>FloorHit::Body,_=>FloorHit::Legs};
        let split=player_combat::stomp_damage(self.rng.next_float(0.7,1.0),p.perk_level("Strength"),shoe_power,
            moodle(MoodleType::Endurance),moodle(MoodleType::Tired),bone);
        let mods=HitModifiers{floor_stomp:Some(location),mod_delta:player_combat::shove_range_delta(owner,self.shove_weapon,target),
            wielder:HitWielder{shoving_mod:player_combat::strength_modifier(p.perk_level("Strength")),endurance:p.stats.get(CharacterStat::Endurance),
                strong:p.has_trait("Strong"),weak:p.has_trait("Weak"),weapon_level:0,both_hands:false,forward:(dir.x,dir.y)},..Default::default()};
        let world=self.combat.world.as_mut().ok_or("stomp missing combat world")?;
        if let Some(sp)=world.sp.as_mut(){sp.zombie_object_id=(id+1) as i32;}
        let actor=self.combat.actors[id].as_mut().ok_or("stomp missing native actor")?;
        let before=actor.character.health;
        let damage=actor.hit_live_sp(world,scene.state.as_ref().ok_or("no native scene")?,&weapon,split,mods)?;
        let marker=&mut zombies[id];
        marker.combat_health=Some(actor.character.health);
        marker.combat_dead=actor.is_dead();marker.combat_prone=true;marker.combat_reacting=true;
        marker.pending_move=Some([0.0,0.0]);
        if self.shove_uses_endurance{
            let ratio=if damage<=0.0{1.0}else{(damage.min(actor.character.health)/self.shove_damage_bounds.1).clamp(0.0,1.0)};
            p.stats.remove(CharacterStat::Endurance,loss*2.0*ratio);
        }
        if actor.is_dead(){p.stats.remove(CharacterStat::Stress,0.02);}
        log::info!("stomp zombie {id}: {location:?}, health {before:.3} -> {:.3}",actor.character.health);
        Ok(())
    }
    /// Headless regression: the fixture's first critical hammer contact
    /// creates the actual native floor state; all subsequent stomp contacts
    /// come from the player's original animation graph.
    pub(crate) fn trace_stomp(root:&std::path::Path,scene:&Scene,spawn:zomboid_scene::sim::Player,dir:zomboid_engine::zombie::iso::iso_directions::IsoDirections,clock:Option<&zomboid_scene::sim::GameClock>)->Result<(),String>{
        use zomboid_engine::zombie::{characters::worn_items::body_locations::BodyLocationGroup,iso::vector2::Vector2,lua::inventory_ui::EquipmentAction};
        let mut p=Self::new(root,scene,spawn,clock)?;
        p.seed_equipment_demo(scene,clock)?;
        let group=BodyLocationGroup::new("Human").map_err(|e|format!("{e:?}"))?;
        let inv=&p.controller.player.inventory;
        let handle=inv.containers()[inv.root].items.iter().copied().find(|&i|inv.items()[i].full_type=="Base.Hammer").ok_or("missing fixture hammer")?;
        p.complete_equipment(scene,clock,&group,handle,EquipmentAction::Primary)?;
        let aim=Vector2::new(dir.dx() as f32,dir.dy() as f32);
        p.controller.player.base.set_forward_iso_direction(dir)?;
        let mut targets=[Zombie::new(spawn.x+aim.x*0.95,spawn.y+aim.y*0.95,0,0.0)];
        let (_,native_id,_,_,_)=p.equipped_melee(scene).ok_or("hammer not equipped")?;
        p.resolve_melee_contact(scene,&mut targets,MeleeContact{item:handle,native_id,critical:true,reaction:"HeadLeft"})?;
        for _ in 0..180{
            targets[0].pending_move=Some([0.0,0.0]);
            if p.combat.actors[0].as_ref().is_some_and(|a|a.current_state==Some(ZombieState::OnGround)&&!a.is_dead()){break;}
            p.tick_with_combat(scene,[false;4],false,false,false,None,false,false,clock,&mut targets,|_,_|{})?;
        }
        let bones=p.stomp_bones(0)?.ok_or("critical hammer fixture did not yield a living grounded actor")?;
        // Position the fixture through the same collision resolver at an
        // actual spine sample. This is setup, not a substitute for stomp motion.
        let dest=[bones[1][0]-aim.x*0.22,bones[1][1]-aim.y*0.22];
        for _ in 0..80 {
            let pos=p.position();
            let mut d=Vector2::new(dest[0]-pos.x,dest[1]-pos.y);
            if d.get_length()<0.015{break;}
            if d.get_length()>0.05{d.set_length(0.05);}
            p.collision.resolve(scene,d)?;
            p.collision.sync(&mut p.controller.player);
        }
        p.controller.player.base.set_forward_direction(aim.x,aim.y)?;
        let before=targets[0].combat_health.ok_or("missing fixture zombie health")?;
        let mut clips=std::collections::BTreeSet::new();
        let mut reaction=false;
        for tick in 0..150{
            targets[0].pending_move=Some([0.0,0.0]);
            p.tick_with_combat(scene,[false;4],false,false,false,None,tick==0,false,clock,&mut targets,|_,_|{})?;
            if p.controller.stomp_active(){clips.extend(p.controller.active_root_animations());}
            reaction|=p.combat.actors[0].as_ref().is_some_and(|a|a.current_state==Some(ZombieState::FloorHitReaction));
            if targets[0].combat_health.is_some_and(|h|h<before)&&!p.controller.stomp_active()&&(reaction||targets[0].combat_dead){break;}
        }
        let after=targets[0].combat_health.ok_or("lost grounded actor")?;
        if after>=before||!clips.iter().any(|c|c.starts_with("Bob_AttackFloorStamp"))||p.controller.stomp_active()||(!reaction&&!targets[0].combat_dead){
            return Err(format!("stomp fixture failed: {before} -> {after}, clips={clips:?}, floor reaction={reaction}, active={}",p.controller.stomp_active()));
        }
        println!("STOMP OK native actor {before} -> {after}, clips={clips:?}, floor reaction={reaction}");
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
            marker.combat_reacting=if marker.combat_dead{!actor.sp.died_body}else{marker.combat_prone||matches!(actor.current_state,Some(ZombieState::StaggerBack|ZombieState::FallDown|ZombieState::GetUp|ZombieState::OnGround|ZombieState::FloorHitReaction))};
            // The marker's old standalone timer must not run after the
            // native stagger completes (the harness skips reacting actors).
            marker.stagger_delay=if actor.current_state==Some(ZombieState::StaggerBack){actor.character.moving.state_event_delay_timer.max(0.0)}else{0.0};
        }
        Ok(())
    }
}

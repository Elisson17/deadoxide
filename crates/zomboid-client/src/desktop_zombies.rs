//! Native single-player zombie bridge. DesktopCombat remains the owner of
//! the IsoZombie instances, including those receiving hits. Scene markers are
//! projections of these actors, not a second movement or health simulation.
use std::{collections::HashMap, path::{Path, PathBuf}, rc::Rc};
use crate::character_renderer::{CharacterRenderer, CharacterView};
use crate::zombie_outfit_visual::ZombieOutfitVisualLoader;
use zomboid_engine::zombie::core::skinnedmodel::{population::zombie_outfits::ZombieOutfits,visual::{item_visual::ItemVisual,human_visual::HumanVisual}};
use zomboid_engine::{native::assimp, zombie::{
    characters::iso_zombie::{IsoZombie, ZombieState, ZombieWorld},
    core::skinnedmodel::{
        animation::animation_clips::AnimationClips,
        model::{jassimp::{imported_skinned_mesh::ImportedSkinnedMesh,
            processed_ai_scene::{ProcessedAiScene, ProcessedAiSceneParams}}, skinning_data::SkinningData},
    },
    iso::iso_grid_square::GetSquare,
}};
use zomboid_scene::{scene::SceneState, sim::Zombie};

/// Create a native actor at a resident marker once. A fresh diagnostic spawn
/// uses world age zero; saved-world appearance can provide its actual age via
/// prepare_live_actor_with_age. Never reconstruct an actor on every tick.
pub fn prepare_live_actor(world: &mut ZombieWorld, st: &SceneState, marker: &Zombie, id: usize) -> Result<IsoZombie, String> {
    prepare_live_actor_with_age(world, st, marker, id, 0)
}

pub fn prepare_live_actor_with_age(world: &mut ZombieWorld, st: &SceneState, marker: &Zombie, id: usize, world_age_days: i32) -> Result<IsoZombie, String> {
    let square = (marker.x.floor() as i32, marker.y.floor() as i32, marker.z);
    if st.get_grid_square(square.0, square.1, square.2).is_none() {
        return Err("native zombie spawn square is not resident".into());
    }
    world.sp.as_mut().ok_or("missing single-player zombie world")?.zombie_object_id = i32::try_from(id + 1).map_err(|_| "zombie id overflow")?;
    let mut actor = IsoZombie::new(world)?;
    actor.place(marker.x, marker.y, marker.z as f32);
    actor.sp.current = Some(square);
    actor.character.set_forward_direction(marker.heading.cos(), marker.heading.sin())?;
    initialize_body_skin(&mut actor, world, world_age_days);
    Ok(actor)
}

/// Resolve the original authored outfit once per live actor.
pub fn dress_live_actor(actor:&mut IsoZombie,world:&mut ZombieWorld,st:&SceneState,outfits:&mut ZombieOutfits,no_black:bool)->Result<(),String>{
    let room=actor.sp.current.and_then(|(x,y,z)|st.world.meta_grid.get_room_at(x,y,z)).map(|r|st.world.meta_grid.room(r).name.as_str());
    let outfit=outfits.dress_default(actor.character.female,room,no_black,&mut world.rand,&mut world.outfit_rng)?;
    let visual=&mut actor.character.human_visual;
    visual.hair_color=Some(outfit.hair_color);
    visual.beard_color=Some(outfit.hair_color);
    visual.hair_model=Some(outfit.hair_model.clone());
    visual.beard_model=outfit.beard_model.clone();
    actor.sp.live_outfit=Some(outfit);
    Ok(())
}

/// zombie.core.skinnedmodel.visual.HumanVisual.pickRandomZombieRotStage /
/// getSkinTexture; population template lists four variants per stage/sex.
/// Body appearance is initialized once using OutfitRNG, independently of the
/// combat Rand. Hair meshes are outside this slice; native blood and damage
/// visuals are supplied separately to the original-asset outfit compositor.
fn initialize_body_skin(actor: &mut IsoZombie, world: &mut ZombieWorld, world_age_days: i32) {
    let v = &mut actor.character.human_visual;
    if v.skin_texture_name.is_some() { return; }
    if !(1..=3).contains(&v.zombie_rot_stage) {
        let days = world_age_days.max(0) as f32;
        let delta = ((days - 20.0) / 70.0).clamp(0.0, 1.0);
        let (end1, end2) = if days >= 180.0 {(0.0, 10.0)} else {(20.0, 30.0)};
        let chance1 = 100.0 + (end1 - 100.0) * delta;
        let chance2 = 10.0 + (end2 - 10.0) * delta;
        let roll = world.outfit_rng.next(100) as f32;
        v.zombie_rot_stage = if roll < chance1 {1} else if roll < chance1 + chance2 {2} else {3};
    }
    if v.skin_texture == 4 { v.skin_texture -= 1; }
    else if !(0..4).contains(&v.skin_texture) { v.skin_texture = world.outfit_rng.next(4); }
    let sex = if actor.character.female {"F"} else {"M"};
    v.skin_texture_name = Some(format!("{sex}_ZedBody0{}_level{}", v.skin_texture + 1, v.zombie_rot_stage));
}

/// Project native state for selection, separation, combat and diagnostics.
/// Call after the actor's one tick and after a native hit. The pending zero
/// movement prevents a second marker chase; World::step must also skip native
/// ownership (combat_health.is_some()) rather than resolving it again.
pub fn sync_live_marker(actor: &IsoZombie, marker: &mut Zombie) {
    marker.x = actor.character.moving.x;
    marker.y = actor.character.moving.y;
    marker.z = actor.character.moving.z.floor() as i32;
    let dir = actor.character.forward_direction;
    marker.heading = dir.y.atan2(dir.x);
    marker.combat_health = Some(actor.character.health);
    marker.combat_dead = actor.is_dead();
    marker.combat_prone = actor.is_prone();
    marker.combat_reacting = if marker.combat_dead {!actor.sp.died_body} else {
        marker.combat_prone || matches!(actor.current_state, Some(ZombieState::StaggerBack | ZombieState::FallDown | ZombieState::GetUp | ZombieState::OnGround | ZombieState::FloorHitReaction | ZombieState::HitReaction))
    };
    marker.stagger_delay = if actor.current_state == Some(ZombieState::StaggerBack) {actor.character.moving.state_event_delay_timer.max(0.0)} else {0.0};
    marker.pending_move = Some([0.0, 0.0]);
}

/// One native update. The host supplies a positive observation only when it
/// has actually admitted the target. This is the existing oracle's forced
/// target input, not an implementation of spottedNew's light/sneak/vision RNG.
/// A missing observation does not forget the existing target: the native
/// timeSinceSeenFlesh and memory path controls that.
pub fn tick_live_actor(actor: &mut IsoZombie, world: &mut ZombieWorld, st: &SceneState, marker: &mut Zombie, id: usize, observed_target: bool) -> Result<(), String> {
    if actor.sp.died_body { sync_live_marker(actor, marker); return Ok(()); }
    let sp = world.sp.as_mut().ok_or("missing single-player zombie world")?;
    sp.zombie_object_id = i32::try_from(id + 1).map_err(|_| "zombie id overflow")?;
    if observed_target && !actor.is_dead() && actor.current_state != Some(ZombieState::StaggerBack) {
        actor.sp.target = true;
        actor.time_since_seen_flesh = 0.0;
        actor.sp.last_target_seen_x = sp.player.x.floor() as i32;
        actor.sp.vector_to_target.x = sp.player.x - actor.character.moving.x;
        actor.sp.vector_to_target.y = sp.player.y - actor.character.moving.y;
    }
    // Original IsoGameCharacter.updateAnimationTimeDelta only skips invisible
    // animations below alpha .03; this desktop slice renders admitted actors.
    actor.tick_live_visual_sp(world, st, 1.0)?;
    sync_live_marker(actor, marker);
    Ok(())
}

/// IsoZombie.closeSneakBonusCoeff: the original temporary sprite tables,
/// transcribed from the pinned Java source. Preserve object traversal order.
fn shelter_for_sprite(name:&str,dir:char)->Option<f32>{
    let (directions,value)=match name{
        "trashcontainers_01_08"=>("NWSE",100.0f32),
        "trashcontainers_01_09"=>("NWSE",100.0f32),
        "trashcontainers_01_10"=>("NWSE",100.0f32),
        "trashcontainers_01_11"=>("NWSE",100.0f32),
        "trashcontainers_01_12"=>("NWSE",100.0f32),
        "trashcontainers_01_13"=>("NWSE",100.0f32),
        "trashcontainers_01_14"=>("NWSE",100.0f32),
        "trashcontainers_01_15"=>("NWSE",100.0f32),
        "f_bushes_1_96"=>("NWSE",100.0f32),
        "f_bushes_1_97"=>("NWSE",100.0f32),
        "f_bushes_1_98"=>("NWSE",100.0f32),
        "f_bushes_1_99"=>("NWSE",100.0f32),
        "f_bushes_1_100"=>("NWSE",100.0f32),
        "f_bushes_1_101"=>("NWSE",100.0f32),
        "f_bushes_1_102"=>("NWSE",100.0f32),
        "f_bushes_1_103"=>("NWSE",100.0f32),
        "f_bushes_1_104"=>("NWSE",100.0f32),
        "f_bushes_1_105"=>("NWSE",100.0f32),
        "f_bushes_1_106"=>("NWSE",100.0f32),
        "f_bushes_1_107"=>("NWSE",100.0f32),
        "f_bushes_1_108"=>("NWSE",100.0f32),
        "f_bushes_1_109"=>("NWSE",100.0f32),
        "f_bushes_1_110"=>("NWSE",100.0f32),
        "f_bushes_1_111"=>("NWSE",100.0f32),
        "f_bushes_2_0"=>("NWSE",100.0f32),
        "f_bushes_2_1"=>("NWSE",100.0f32),
        "f_bushes_2_2"=>("NWSE",100.0f32),
        "f_bushes_2_3"=>("NWSE",100.0f32),
        "f_bushes_2_4"=>("NWSE",100.0f32),
        "f_bushes_2_5"=>("NWSE",100.0f32),
        "f_bushes_2_6"=>("NWSE",100.0f32),
        "f_bushes_2_7"=>("NWSE",100.0f32),
        "f_bushes_2_10"=>("NWSE",100.0f32),
        "f_bushes_2_11"=>("NWSE",100.0f32),
        "f_bushes_2_12"=>("NWSE",100.0f32),
        "f_bushes_2_13"=>("NWSE",100.0f32),
        "f_bushes_2_14"=>("NWSE",100.0f32),
        "f_bushes_2_15"=>("NWSE",100.0f32),
        "f_bushes_2_16"=>("NWSE",100.0f32),
        "f_bushes_2_17"=>("NWSE",100.0f32),
        "vegetation_ornamental_01_0"=>("NWSE",100.0f32),
        "vegetation_ornamental_01_1"=>("NWSE",100.0f32),
        "vegetation_ornamental_01_2"=>("NWSE",100.0f32),
        "vegetation_ornamental_01_3"=>("NWSE",100.0f32),
        "vegetation_ornamental_01_4"=>("NWSE",100.0f32),
        "vegetation_ornamental_01_5"=>("NWSE",100.0f32),
        "vegetation_ornamental_01_6"=>("NWSE",100.0f32),
        "vegetation_ornamental_01_7"=>("NWSE",100.0f32),
        "vegetation_ornamental_01_10"=>("NWSE",100.0f32),
        "vegetation_ornamental_01_11"=>("NWSE",100.0f32),
        "vegetation_ornamental_01_12"=>("NWSE",100.0f32),
        "vegetation_ornamental_01_13"=>("NWSE",100.0f32),
        "fencing_01_96"=>("NWSE",100.0f32),
        "fencing_01_98"=>("NWSE",100.0f32),
        "fencing_01_100"=>("NWSE",100.0f32),
        "fencing_01_102"=>("NWSE",100.0f32),
        "fencing_01_32"=>("N",100.0f32),
        "fencing_01_33"=>("N",100.0f32),
        "fencing_01_34"=>("W",100.0f32),
        "fencing_01_35"=>("W",100.0f32),
        "fencing_01_36"=>("NW",100.0f32),
        "fencing_01_4"=>("W",60.0f32),
        "fencing_01_5"=>("N",60.0f32),
        "fencing_01_6"=>("NW",60.0f32),
        "carpentry_02_40"=>("W",100.0f32),
        "carpentry_02_41"=>("N",100.0f32),
        "carpentry_02_42"=>("NW",100.0f32),
        "carpentry_02_44"=>("W",100.0f32),
        "carpentry_02_45"=>("N",100.0f32),
        "carpentry_02_46"=>("NW",100.0f32),
        "carpentry_02_48"=>("W",100.0f32),
        "carpentry_02_49"=>("N",100.0f32),
        "carpentry_02_50"=>("NW",100.0f32),
        "fixtures_doors_fences_01_104"=>("W",100.0f32),
        "fixtures_doors_fences_01_105"=>("W",100.0f32),
        "fixtures_doors_fences_01_96"=>("W",100.0f32),
        "fixtures_doors_fences_01_97"=>("W",100.0f32),
        "fixtures_doors_fences_01_48"=>("W",100.0f32),
        "fixtures_doors_fences_01_49"=>("W",100.0f32),
        "fixtures_doors_fences_01_56"=>("W",100.0f32),
        "fixtures_doors_fences_01_57"=>("W",100.0f32),
        "fixtures_doors_fences_01_98"=>("N",100.0f32),
        "fixtures_doors_fences_01_99"=>("N",100.0f32),
        "fixtures_doors_fences_01_106"=>("N",100.0f32),
        "fixtures_doors_fences_01_107"=>("N",100.0f32),
        "fixtures_doors_fences_01_50"=>("N",100.0f32),
        "fixtures_doors_fences_01_51"=>("N",100.0f32),
        "fixtures_doors_fences_01_58"=>("N",100.0f32),
        "fixtures_doors_fences_01_59"=>("N",100.0f32),
        "fixtures_doors_fences_01_8"=>("W",100.0f32),
        "fixtures_doors_fences_01_9"=>("N",100.0f32),
        "fixtures_doors_fences_01_12"=>("W",100.0f32),
        "fixtures_doors_fences_01_13"=>("N",100.0f32),
        "fixtures_doors_fences_01_4"=>("W",100.0f32),
        "fixtures_doors_fences_01_5"=>("N",100.0f32),
        _=>return None,
    };
    directions.contains(dir).then_some(value/100.0)
}
pub fn sneak_shelter(st:&SceneState,p:(i32,i32,i32),z:(i32,i32,i32))->f32{
    let (dx,dy)=(z.0-p.0,z.1-p.1);
    let (dir,next,opposite)=if dx.abs()>dy.abs(){
        if dx>0{('E',(p.0+1,p.1,p.2),'W')}else{('W',(p.0-1,p.1,p.2),'E')}
    }else if dy>0{('S',(p.0,p.1+1,p.2),'N')}else{('N',(p.0,p.1-1,p.2),'S')};
    let coeff=|sq:(i32,i32,i32),d:char|st.get_grid_square(sq.0,sq.1,sq.2).and_then(|s|{
        s.objects.iter().find_map(|o|o.sprite.and_then(|r|st.world.sprites.sprite(r).name.as_deref())
            .and_then(|n|shelter_for_sprite(n,d)))
    });
    1.0-coeff(p,dir).or_else(||coeff(next,opposite)).unwrap_or(0.0)
}

/// Original male and female body mesh/texture assets. Each live actor has its
/// own mutable vertex/uniform buffers: queue.write_buffer followed by multiple
/// draws in one encoder must not overwrite another actor's pose or transform.
pub struct ZombieRenderers {
    root: PathBuf,
    clips: Rc<AnimationClips>,
    female: Option<(ImportedSkinnedMesh, SkinningData)>,
    outfit_loader: ZombieOutfitVisualLoader,
    actors: HashMap<usize, (HumanVisual, bool, Vec<ItemVisual>, CharacterRenderer)>,
}

/// The original actor owns both ordinary worn garments and damage visuals.
/// Body damage is not worn clothing and must not be inserted into the
/// BodyLocationGroup mask traversal, which would conceal unrelated garments.
fn native_render_visuals(actor:&IsoZombie)->Result<(HumanVisual,Vec<ItemVisual>),String>{
    let human=actor.character.human_visual.clone();
    let items=actor.sp.live_outfit.as_ref().ok_or("missing live zombie outfit")?
        .garments.iter().map(|g|g.visual.clone()).collect();
    Ok((human,items))
}

impl ZombieRenderers {
    pub fn new(root: &Path, clips: Rc<AnimationClips>) -> Result<Self, String> {
        if clips.skinning_data().is_none() || clips.skinned_mesh().is_none() {return Err("missing native Human mesh/skeleton".into());}
        Ok(Self {root:root.to_owned(), clips, female:None, outfit_loader:ZombieOutfitVisualLoader::new(root)?, actors:HashMap::new()})
    }

    fn load_female(root: &Path) -> Result<(ImportedSkinnedMesh, SkinningData), String> {
        // Base.FemaleBody in scripts/generated/models_characters.txt.
        let path = root.join("media/models_X/Skinned/FemaleBody.x");
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let imported = assimp::import_file(&path.to_string_lossy(), &bytes, "mesh")?;
        let processed = ProcessedAiScene::process(&ProcessedAiSceneParams::create(&imported))?;
        let mesh = processed.skinned_mesh.ok_or("missing original female body mesh")?;
        let s = processed.skeleton.ok_or("missing original female body skeleton")?;
        let skin = SkinningData::new(s.clips, s.bind_pose, s.inv_bind_pose, &s.skin_offset_matrices, s.skeleton_hierarchy, s.bone_indices)?;
        Ok((mesh, skin))
    }

    /// Draw into the same world depth attachment as the player and terrain.
    /// Dead actors' final poses are only available until native becomeCorpse;
    /// corpse world registration/rendering is a separate missing slice.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView, format: wgpu::TextureFormat, depth: &wgpu::TextureView,
        actor: &IsoZombie, id: usize, mut view: CharacterView, depth_center: [f32;2]) -> Result<(), String> {
        // The original corpse leaves the live animated population. Do not
        // retain its old GPU equipment and skin allocation indefinitely.
        // Corpse meshes are a separate (still unsupported) render pipeline.
        if actor.sp.died_body { self.actors.remove(&id); return Ok(()); }
        let Some(pose) = actor.live_visual_pose() else { return Ok(()); };
        let angle = actor.live_visual_angle().ok_or("missing native zombie angle")?;
        let female = actor.character.female;
        let (human,items)=native_render_visuals(actor)?;
        if human.skin_texture_name.is_none(){return Err("native zombie appearance not initialized".into());}
        if female && self.female.is_none() {self.female = Some(Self::load_female(&self.root)?);}
        let source = self.clips.skinning_data().ok_or("missing native zombie skinning")?;
        let (mesh, skin) = if female {
            let (mesh, skin) = self.female.as_ref().ok_or("missing female body assets")?;
            (mesh, skin)
        } else { (self.clips.skinned_mesh().ok_or("missing native male body")?, source) };
        if self.actors.get(&id).is_none_or(|(old, sex, old_items, _)| old != &human || *sex != female || *old_items!=items) {
            let visual=self.outfit_loader.load_with_human(female,&human,&items,source)?;
            for omitted in &visual.omitted {log::warn!("zombie {id} outfit: {omitted}");}
            let mut renderer=CharacterRenderer::new(device,queue,format,mesh,&visual.rgba,visual.size)?;
            renderer.set_equipment(device,queue,format,&visual.equipment)?;
            self.actors.insert(id,(human,female,items,renderer));
        }
        let palette = pose.skin_transforms(source, skin)?;
        let p = &actor.character.moving;
        view.position = [p.x, p.y, p.z];
        view.rendered_angle = angle;
        view.square_depth = Some(crate::world_depth::square_depth(depth_center, view.position));
        let (_, _, _, renderer) = self.actors.get_mut(&id).ok_or("missing zombie renderer")?;
        renderer.render_equipped(device, queue, encoder, target, &palette, view, Some(depth),pose,source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zomboid_engine::{java::Random, zombie::{
        characters::{action::action_group::ActionGroups, iso_zombie::{Lore, ZombieAnimAssets},
            iso_zombie_sp::{PlayerStandIn, SinglePlayerWorld}, survivor_factory::SurvivorFactory},
        core::{random::rand_abstract::RandAbstract, skinnedmodel::{
            advancedanimation::{advanced_animator::load_defaults, animation_set::AnimationSets},
            population::outfit_rng::OutfitRng}},
        zomboid_file_system::ZomboidFileSystem,
    }};

    #[test]
    #[ignore = "requires installed Project Zomboid 42.21 (PZ_ROOT)"]
    fn real_live_zombie_pose_and_root_motion() -> Result<(), String> {
        let root = PathBuf::from(std::env::var_os("PZ_ROOT").ok_or("PZ_ROOT")?);
        let fs = ZomboidFileSystem::init(&root)?;
        let (clips, _) = AnimationClips::load_with_keyframes(&fs, "Human")?;
        let clips = Rc::new(clips);
        let (motion_scale, rotation_scale) = load_defaults(&fs)?;
        let mut groups = ActionGroups::default();
        let mut sets = AnimationSets::default();
        let anim_assets = ZombieAnimAssets {action_group:groups.get_action_group_rc(&fs,"zombie"),
            anim_set:sets.get_animation_set_rc(&fs,"zombie",false)?,
            crawler_action_group:groups.get_action_group_rc(&fs,"zombie-crawler"),
            crawler_anim_set:sets.get_animation_set_rc(&fs,"zombie-crawler",false)?,
            clips:clips.clone(), motion_scale, rotation_scale};
        // Same ordinary outdoor start as the independent zombieai oracle.
        let scene = zomboid_scene::scene::load_streaming(&root,None,8280.5,11670.5,2,false).map_err(|e|e.to_string())?;
        let st = scene.state.as_ref().ok_or("missing native scene")?;
        let mut outfit_rng = OutfitRng::default();
        outfit_rng.set_seed(12345);
        let mut world = ZombieWorld {player_combat:None,rand:RandAbstract::new(Random::new(12345)), outfit_rng,
            lore:Lore{speed:2,sprinter_percentage:33,strength:2,cognition:3,door_opening_percentage:33,
                crawl_under_vehicle:5,memory:2,sight:2,hearing:2,active_only:1},
            survivors:SurvivorFactory{female_forenames:vec!["Test".into()],male_forenames:vec!["Test".into()],surnames:vec!["Fixture".into()]},
            survivor_id_count:0,multiplier:1.6,raining:false,anim_assets:Some(anim_assets),
            sp:Some(SinglePlayerWorld{player:PlayerStandIn{x:8282.5,y:11670.5,z:0.,width:0.24,health:1.,critical_hit:false,dead:Default::default()},
                bodies:Vec::new(),could_see:false,sound_disabled:false,damage_assets:Default::default(),clothing_degradation:3,
                loaded_chunks:st.chunks.iter().map(|c|(c.wx,c.wy)).collect(),alias:Rc::new(st.world.alias.clone()),sprites:Rc::new(st.world.sprites.clone()),
                zombie_object_id:1,game_sounds:Some(Rc::new(st.world.scripts.game_sounds.clone())),blood_level:3,corpses:Vec::new(),
                thump:Default::default(),thump_no_chasing:false,trigger_house_alarm:false,zombies_fence_lunge:true,
                fence_thumpers_required:3,bent_fence_tiles:Some(Rc::new(Default::default())),crowd:Vec::new(),dropped_items:None})};
        let mut marker = Zombie::new(8280.5,11670.5,0,0.);
        let mut actor = prepare_live_actor(&mut world,st,&marker,0)?;
        actor.enable_live_pathfinding();
        tick_live_actor(&mut actor,&mut world,st,&mut marker,0,false)?;
        let initial = actor.live_visual_pose().ok_or("visible zombie did not produce a pose on first tick")?.model_transforms.clone();
        let texture = actor.character.human_visual.skin_texture_name.as_deref().ok_or("missing body texture")?;
        crate::character_renderer::load_body_texture(&root,texture)?;
        let skin = clips.skinning_data().ok_or("missing source skeleton")?;
        let (_,female) = ZombieRenderers::load_female(&root)?;
        assert_eq!(actor.live_visual_pose().ok_or("missing pose")?.skin_transforms(skin,&female)?.len(),female.num_bones());
        let start = marker.x;
        let mut saw_locomotion = false;
        let mut changed_pose = false;
        // Controlled visibility input for this animation regression. Use the
        // native path API; do not accidentally exercise the headless stub.
        actor.sp.target=true;
        actor.sp.can_see_target=true;
        actor.request_live_player_path(&world,st,[8282.5,11670.5,0.])?;
        for tick in 0..90 {
            tick_live_actor(&mut actor,&mut world,st,&mut marker,0,true)?;
            if tick < 10 || tick % 20 == 0 {
                let tracks = actor.anim.as_ref().map(|a| a.animator.tracks().iter().map(|t| (t.name.clone(),t.get_current_track_time(),t.get_blend_weight(),t.get_deferred_movement_bone_idx(),t.get_deferred_movement_diff(),t.get_deferred_bone_weight())).collect::<Vec<_>>());
                let motion = actor.sp.anim_player.as_mut().map(|p| p.get_deferred_movement(false));
                eprintln!("tick={tick} pos=({}, {}) state={:?} motion={motion:?} tracks={tracks:?}",marker.x,marker.y,actor.current_state);
            }
            saw_locomotion |= matches!(actor.current_state,Some(ZombieState::Lunge|ZombieState::WalkToward));
            changed_pose |= actor.live_visual_pose().ok_or("missing live pose")?.model_transforms != initial;
            if saw_locomotion && changed_pose && (marker.x-start).abs()>0.01 {break;}
        }
        assert!(saw_locomotion && changed_pose && (marker.x-start).abs()>0.01,"native graph did not move: state={:?}, x={}",actor.current_state,marker.x);
        assert_eq!(marker.x,actor.character.moving.x);
        assert_eq!(marker.y,actor.character.moving.y);
        assert_eq!(marker.combat_health,Some(actor.character.health));
        Ok(())
    }
}

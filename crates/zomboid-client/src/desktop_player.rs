//! Desktop integration of the controlled, naked local human. Saved-player rows
//! supply only spawn coordinates; no save writer, clothing, Lua lifecycle or
//! complete character restoration is implied.
use crate::{
    character_renderer::{load_body_texture, CharacterRenderer},
    desktop_inventory::{DesktopInventory, InventoryColumn},
    player_scene::PlayerCollision,
};
use std::path::Path;
use zomboid_engine::{
    java::Random,
    org::uncommons::maths::random::cellular_automaton_rng::CellularAutomatonRng,
    org::lwjgl::util::vector::matrix4f::Matrix4f,
    zombie::{
        characters::{
            player_controller::{PlayerController, PlayerFrameTime, PlayerLocomotionAssets},
            player_collision::CharacterContact,
            player_context::{ContextKey, ContextAction, intact_window_context},
            player_window::{WindowMutation, WindowAuxAction},
            player_runtime::{BareHandsIdentity, FootInjuryInputs, LocalPlayer, LocalPlayerInput, LocalPlayerSpawn},
            survivor_desc::SurvivorDesc,
        },
        core::{
            random::rand_abstract::RandAbstract, skinnedmodel::visual::human_visual::HumanVisual,
        },
        game_time::GameTime,
        inventory::runtime::world::Scripts,
        iso::{iso_directions::IsoDirections, iso_grid_square::GetSquare},
        zomboid_file_system::ZomboidFileSystem,
    },
};
use zomboid_scene::{
    scene::{FloorGlassTarget, Mover, Scene, WindowTarget},
    sim::{GameClock, Player, Zombie, TICK_HZ},
};

/// Bounded world menu actions. The original menu widget owns selection;
/// the host validates a resident adjacent object and exact inventory handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowMenuAction {
    Toggle, Climb, Smash, RemoveGlass, ToggleCurtain, AddSheet, RemoveSheet, Barricade, Unbarricade,
}
#[derive(Clone, Debug, Default)]
struct WindowMaterials {
    required: Vec<usize>,
    consume: Vec<usize>,
    returned: Option<(&'static str, Option<i32>)>,
}

pub struct DesktopPlayer {
    pub controller: PlayerController,
    pub inventory_ui: DesktopInventory,
    assets: PlayerLocomotionAssets,
    pub collision: PlayerCollision,
    rng: RandAbstract<Random>,
    texture: (Vec<u8>, u32, u32),
    previous_run: bool,
    auto_drink: bool,
    context_key: ContextKey,
    window_target: Option<WindowTarget>,
    window_waiting: Option<(WindowTarget,WindowMutation)>,
    window_materials: WindowMaterials,
    floor_glass_target: Option<FloorGlassTarget>,
    floor_glass_waiting: Option<(FloorGlassTarget,usize)>,
    // Independent original Lua generator for the native hosted pickup action.
    // The controlled runtime is deterministically seeded, not a full world RNG snapshot.
    pickup_lua_rng: Option<RandAbstract<CellularAutomatonRng>>,
    collision_tick:u64,
    last_bump_tick:Option<u64>,
}

impl DesktopPlayer {
    pub fn new(root: &Path, scene: &Scene, spawn: Player, world_clock: Option<&GameClock>) -> Result<Self, String> {
        let fs = ZomboidFileSystem::init(root)?;
        let assets = PlayerLocomotionAssets::load(&fs)?;
        // Controlled empty male descriptor and skin index 0. PopTemplateManager.init
        // populates MaleBody01..05; HumanVisual.getSkinTexture appends no body-hair
        // suffix when bodyHair == -1. No random outfit or character-creation UI yet.
        let skin_name = "MaleBody01";
        let texture = load_body_texture(root, skin_name)?;
        let scripts = Scripts::new(
            &scene
                .state
                .as_ref()
                .ok_or("missing engine world")?
                .world
                .scripts,
        );
        let registry_id = scripts.registry_id("Base.BareHands");
        let index = scripts
            .find_item("Base.BareHands")
            .ok_or("missing Base.BareHands script")?;
        if !scripts.item(index).components.is_empty() {
            return Err("Base.BareHands has unsupported components".into());
        }
        let mut rng = RandAbstract::new(Random::new(1));
        let mut player = LocalPlayer::new(
            &mut rng,
            LocalPlayerSpawn {
                x: spawn.x.floor() as i32,
                y: spawn.y.floor() as i32,
                z: spawn.z,
                descriptor: Some(SurvivorDesc {
                    female: false,
                    ..Default::default()
                }),
                last_stand: false,
            },
            &mut 0,
            |r| BareHandsIdentity::create_plain(r, registry_id, None),
            |_, _| {
                Ok(HumanVisual {
                    skin_texture: 0,
                    skin_texture_name: Some(skin_name.into()),
                    ..Default::default()
                })
            },
            |_, _| Ok(()),
        )?;
        let square = scene
            .current_square(spawn.x, spawn.y, spawn.z as f32)
            .ok_or("player spawn has no resident square")?;
        player.set_resolved_position(spawn.x, spawn.y, spawn.z as f32, Some(square));
        let mut controller = PlayerController::new(player, &assets)?;
        let collision = PlayerCollision::new(scene, &controller.player)?;
        // GameTime.getMultiplier is 1.6 at normal speed and 30 Hz; use the ported
        // calculation rather than multiplying the root displacement by frame time.
        let time = Self::frame_time(&assets, world_clock)?;
        // Prime the idle animation at the actual spawn.
        let rates = collision.rates(scene, &controller.player)?;
        let delta = controller.begin_tick(LocalPlayerInput::default(), &rates, time)?;
        if delta.get_length_squared() != 0.0 {
            return Err("unexpected deferred motion before first animation update".into());
        }
        controller.finish_tick(time, rates.in_room, &mut rng)?;
        Ok(Self {
            controller,
            inventory_ui: DesktopInventory::new(None, false)?,
            assets,
            collision,
            rng,
            texture,
            previous_run: false,
            auto_drink: true,
            context_key: ContextKey::default(),
            window_target: None,
            window_waiting: None,
            window_materials: WindowMaterials::default(),
            floor_glass_target: None,
            floor_glass_waiting: None,
            pickup_lua_rng: None,
            collision_tick:0,
            last_bump_tick:None,
        })
    }

    pub fn renderer(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Result<CharacterRenderer, String> {
        let (rgba, w, h) = &self.texture;
        CharacterRenderer::new(device, queue, format, self.assets.mesh(), rgba, (*w, *h))
    }

    pub fn palette(&self) -> Result<Vec<Matrix4f>, String> {
        self.controller.skin_palette(self.assets.skinning())
    }

    pub fn angle(&self) -> f32 {
        self.controller.rendered_angle()
    }
    pub fn position(&self) -> Mover {
        self.collision.position()
    }
    pub fn mirror(&self) -> Player {
        self.collision.mirror()
    }

    pub fn configure_inventory(&mut self, save_dir: Option<&Path>, demo: bool) -> Result<(), String> {
        self.inventory_ui = DesktopInventory::new(save_dir, demo)?;
        Ok(())
    }

    fn frame_time(assets: &PlayerLocomotionAssets, clock: Option<&GameClock>) -> Result<PlayerFrameTime, String> {
        let mut time = Self::inventory_clock(clock);
        if clock.is_none() {
            // SandboxOptions.getDayLengthMinutes, using the loaded Apocalypse preset.
            let option = assets.inventory_sandbox().get_int("DayLength").ok_or("missing DayLength")?;
            time.minutes_per_day = u8::try_from(option).ok()
                .and_then(zomboid_content::sandbox::day_length_minutes)
                .ok_or("unsupported DayLength")? as f32;
        }
        Ok(PlayerFrameTime::from_game_time(&time, 1.0 / TICK_HZ))
    }

    pub(crate) fn inventory_clock(clock: Option<&GameClock>) -> GameTime {
        let mut time = GameTime { fps_multiplier: 60.0 / TICK_HZ, ..Default::default() };
        if let Some(c) = clock {
            time.time_of_day = c.time;
            time.year = c.year;
            time.month = i32::from(c.month);
            time.day = i32::from(c.day);
            time.minutes_per_day = c.minutes_per_day;
            time.nights_survived = c.nights_survived;
            time.set_minutes_stamp();
        }
        time
    }

    pub fn refresh_inventory(&mut self, scene: &Scene, clock: Option<&GameClock>) -> Result<(), String> {
        self.inventory_ui.refresh(scene, &mut self.controller.player, &mut self.rng,
            self.assets.inventory_sandbox(), &Self::inventory_clock(clock), self.assets.equipped_encumbrance_multiplier())
    }

    pub fn transfer_inventory(&mut self, scene: &Scene, clock: Option<&GameClock>) -> Result<zomboid_engine::zombie::characters::player_inventory::TransferOutcome, String> {
        if self.window_action_busy() {return Err("window action owns inventory materials".into());}
        self.inventory_ui.transfer_selected(scene, &mut self.controller.player, &mut self.rng,
            self.assets.inventory_sandbox(), &Self::inventory_clock(clock), self.assets.equipped_encumbrance_multiplier())
    }

    pub fn inventory_snapshot(&mut self, scene: &Scene, clock: Option<&GameClock>) -> Result<zomboid_engine::zombie::lua::inventory_ui::InventorySnapshot, String> {
        self.inventory_ui.lua_snapshot(scene, &mut self.controller.player,
            self.assets.inventory_sandbox(), &Self::inventory_clock(clock), self.assets.equipped_encumbrance_multiplier())
    }

    pub fn transfer_inventory_handle(&mut self, scene: &Scene, clock: Option<&GameClock>, item: usize, source: usize, destination: usize) -> Result<zomboid_engine::zombie::characters::player_inventory::TransferOutcome, String> {
        if self.window_action_busy() {return Err("window action owns inventory materials".into());}
        if self.controller.player.inventory.items().get(item).and_then(|it| it.container) != Some(source) {
            return Err("stale Lua transfer source".into());
        }
        self.inventory_ui.select_transfer_handle(&self.controller.player, item, destination)?;
        self.transfer_inventory(scene, clock)
    }

    pub fn seed_food_demo(&mut self, scene: &Scene, clock: Option<&GameClock>) -> Result<(), String> {
        self.inventory_ui.seed_food_demo(scene, &mut self.controller.player, self.assets.inventory_sandbox(),
            &Self::inventory_clock(clock), self.assets.equipped_encumbrance_multiplier(), &mut self.rng)
    }

    pub fn consume_food_handle(&mut self, scene: &Scene, clock: Option<&GameClock>, item: usize, portion: f32) -> Result<zomboid_engine::zombie::characters::player_consumption::ConsumptionOutcome, String> {
        self.inventory_ui.consume_food(scene, &mut self.controller.player, self.assets.inventory_sandbox(),
            &Self::inventory_clock(clock), self.assets.equipped_encumbrance_multiplier(), item, portion)
    }

    pub fn seed_water_demo(&mut self, scene: &Scene, clock: Option<&GameClock>) -> Result<(), String> {
        self.inventory_ui.seed_water_demo(scene, &mut self.controller.player, self.assets.inventory_sandbox(),
            &Self::inventory_clock(clock), self.assets.equipped_encumbrance_multiplier(), &mut self.rng)
    }

    pub fn drink_water_handle(&mut self, scene: &Scene, clock: Option<&GameClock>, item: usize, portion: f32) -> Result<zomboid_engine::zombie::inventory::runtime::FluidConsume, String> {
        self.inventory_ui.drink_water(scene, &mut self.controller.player, self.assets.inventory_sandbox(),
            &Self::inventory_clock(clock), self.assets.equipped_encumbrance_multiplier(), item, portion)
    }

    /// Core.optionAutoDrink defaults to true; tests can explicitly disable it.
    pub fn set_auto_drink(&mut self, enabled: bool) { self.auto_drink = enabled; }

    pub fn auto_drink_enabled(&self) -> bool { self.auto_drink }

    pub fn select_inventory_column(&mut self, other: bool) {
        self.inventory_ui.select_column(if other { InventoryColumn::Other } else { InventoryColumn::Player });
    }

    /// Keyboard sampling uses the actual CharacterInputComponent conversion.
    pub fn tick(
        &mut self,
        scene: &Scene,
        keys: [bool; 4],
        run: bool,
        sprint: bool,
        clock: Option<&GameClock>,
        prioritize: impl FnOnce((i32, i32), (f32, f32)),
    ) -> Result<(), String> {
        self.tick_with_crouch(scene, keys, run, sprint, false, clock, prioritize)
    }

    /// Keyboard Crouch is sampled as raw key-down state; the player input
    /// component owns the rising-edge toggle, not the window event handler.
    pub fn tick_with_crouch(
        &mut self,
        scene: &Scene,
        keys: [bool; 4],
        run: bool,
        sprint: bool,
        crouch: bool,
        clock: Option<&GameClock>,
        prioritize: impl FnOnce((i32, i32), (f32, f32)),
    ) -> Result<(), String> {
        self.tick_with_controls(scene, keys, run, sprint, crouch, None, clock, prioritize)
    }

    /// The optional target is the original normalized mouse direction at chest
    /// height. None means the effective aim key is not down.
    pub fn tick_with_controls(
        &mut self,
        scene: &Scene,
        keys: [bool; 4],
        run: bool,
        sprint: bool,
        crouch: bool,
        aim: Option<zomboid_engine::zombie::iso::vector2::Vector2>,
        clock: Option<&GameClock>,
        prioritize: impl FnOnce((i32, i32), (f32, f32)),
    ) -> Result<(), String> {
        self.tick_with_contacts(scene,keys,run,sprint,crouch,aim,clock,&mut [],prioritize)
    }

    pub fn tick_with_contacts(
        &mut self, scene:&Scene, keys:[bool;4],run:bool,sprint:bool,crouch:bool,
        aim:Option<zomboid_engine::zombie::iso::vector2::Vector2>,clock:Option<&GameClock>,
        zombies:&mut [Zombie],prioritize:impl FnOnce((i32,i32),(f32,f32)),
    )->Result<(),String>{
        self.collision_tick+=1;
        if let Some((target,item))=self.floor_glass_waiting {
            if scene.floor_glass_pickup_observed(target)? {
                self.complete_floor_glass_pickup(scene,clock,item)?;
                self.floor_glass_waiting=None;
            }
        }
        if let Some(target)=self.floor_glass_target {
            if self.controller.window_action_pending_or_active() {
                scene.validate_floor_glass_pickup(target)?;
                scene.floor_glass_pickup_context(self.collision.position(),target)?;
            } else {
                self.floor_glass_target=None;
            }
        }
        if let Some((before,mutation)) = self.window_waiting {
            let after=scene.observe_window(before)?;
            if before.mutation_observed(mutation,after) {
                self.complete_window_materials(scene,clock)?;
                self.window_waiting=None;
            } else if after!=before {
                return Err("unexpected window mutation acknowledgement".into());
            }
        }
        if let Some(target) = self.window_target {
            if self.controller.window_action_pending_or_active() {
                if scene.observe_window(target)? != target {
                    return Err("window changed during active action".into());
                }
            } else {
                self.window_target = None;
                self.window_materials=WindowMaterials::default();
            }
        }
        let mut rates = self.collision.rates(scene, &self.controller.player)?;
        if self.collision.square().is_some_and(|sq| scene.has_floor_glass(sq)) {
            // The controlled local character has no footwear. Only the glass
            // branch is connected; terrain wear requires additional scene facts.
            rates.foot_injury = Some(FootInjuryInputs { barefoot: true, broken_glass: true, terrain_modifier: 0, lock_fps: TICK_HZ as i32 });
        }
        let input = LocalPlayerInput {
            move_vector: LocalPlayerInput::keyboard_move_vector(
                keys[0], keys[1], keys[2], keys[3], run, true,
            ),
            run_button: run,
            sprint_button: sprint,
            crouch_button: crouch,
            aim_button: aim.is_some(),
            aim_vector: aim.unwrap_or_default(),
            previous_run_button: self.previous_run,
            ..Default::default()
        };
        self.previous_run = run;
        let time = Self::frame_time(&self.assets, clock)?;
        let inventory_ui = &self.inventory_ui;
        let sandbox = self.assets.inventory_sandbox();
        let multiplier = self.assets.equipped_encumbrance_multiplier();
        let inventory_clock = Self::inventory_clock(clock);
        let auto_drink = self.auto_drink;
        let p = self.collision.position();
        let recent_bump=self.last_bump_tick.is_some_and(|t|(self.collision_tick-t)*1000 < 1500*TICK_HZ as u64);
        let (root,bumps)=self.controller.begin_tick_with_contacts(input,&rates,time,&mut self.rng,|player|{
            if auto_drink { inventory_ui.auto_drink(scene,player,sandbox,&inventory_clock,multiplier)?; }
            Ok(())
        },|player,root|{
            // The original separate() occurs before tree downgrade and stats.
            if zombies.is_empty()||player.on_floor{return Ok((root,Vec::new()));}
            let separated=scene.separate_player_zombies(p,[root.x,root.y],zombies,true)?;
            let contacts=separated.contacts.into_iter().map(|contact|{
                let mut toward=zomboid_engine::zombie::iso::vector2::Vector2::new(contact.position.x-p.x,contact.position.y-p.y);
                toward.normalize();
                let from_behind=toward.x*contact.heading.cos()+toward.y*contact.heading.sin()>0.6;
                CharacterContact{id:contact.zombie_index as u64,x:contact.position.x,y:contact.position.y,
                    from_behind,npc_player:false,reanimated_grapple_only:false,recent_bump}
            }).collect();
            Ok((zomboid_engine::zombie::iso::vector2::Vector2::new(separated.delta[0],separated.delta[1]),contacts))
        })?;
        if !bumps.is_empty(){
            self.last_bump_tick=Some(self.collision_tick);
            // Harness zombies have no animator. The target-side response is
            // available as contact facts, not an invented zombie AI action.
            for bump in bumps{log::trace!("player character bump: {bump:?}");}
        }
        if let Some(chunk) = scene.stream_pending_move_chunk(&p, root.x, root.y) {
            prioritize(chunk, (p.x, p.y));
        }
        self.collision.resolve_traversal(scene, root,
            self.controller.collision_ignore_span(), self.controller.climb_movement_correction())?;
        let dir=self.controller.player.base.forward_iso_direction();
        self.controller.apply_wall_contact(self.collision.wall_contact(scene,dir))?;
        self.collision.sync(&mut self.controller.player);
        let in_room = self
            .collision
            .square()
            .and_then(|sq| scene.player_terrain(sq))
            .ok_or("player's resolved square has no terrain")?
            .in_room;
        self.controller
            .finish_tick(time, in_room, &mut self.rng)?;
        // The original event is produced, including its RNG draw; the
        // desktop's placeholder zombie AI has no WorldSoundManager bridge yet.
        for footstep in self.controller.take_footsteps() {
            log::trace!("player footstep: {:?}", footstep);
        }
        Ok(())
    }

    pub fn clear_context_key(&mut self) { self.context_key.clear(); }

    pub fn window_action_busy(&self)->bool {
        self.controller.window_action_pending_or_active() || self.window_waiting.is_some() || self.floor_glass_waiting.is_some()
    }

    /// Actual window sprite alpha hit test, restricted to cardinal adjacent windows.
    /// This is not the complete original IsoObjectPicker (occlusion/pathfinding).
    pub fn pick_adjacent_window(&self, scene:&Scene, world_pixel:[f32;2])->Option<WindowTarget>{
        let start=self.controller.player.current_square?;
        let mut hits=Vec::new();
        for dir in [IsoDirections::N,IsoDirections::W,IsoDirections::S,IsoDirections::E] {
            let Ok(Some(target))=scene.window_in_direction(start,dir) else {continue;};
            let mut objects=vec![(target.square,target.object_index)];
            if let Some(c)=target.curtain {objects.push((c.square,c.object_index));}
            if let Some(b)=target.barricade {objects.push((b.square,b.object_index));}
            if let Some(b)=target.opposite_barricade {objects.push((b.square,b.object_index));}
            let hit=objects.into_iter().any(|(square,index)| Self::sprite_hit(scene,square,index,world_pixel));
            if hit {hits.push(target);}
        }
        // Do not guess between overlapping distinct window sprites.
        (hits.len()==1).then(||hits[0])
    }

    fn sprite_hit(scene:&Scene,square:(i32,i32,i32),index:usize,world_pixel:[f32;2])->bool {
                let Some(st)=scene.state.as_ref() else {return false;};
                let Some(obj)=st.get_grid_square(square.0,square.1,square.2).and_then(|s|s.objects.get(index)) else {return false;};
                let Some(sprite)=obj.sprite.and_then(|r|st.world.sprites.sprite(r).name.as_ref()).and_then(|n|scene.atlas.sprites.get(n)) else {return false;};
                let pos=zomboid_scene::scene::iso(square.0 as f32,square.1 as f32,square.2);
                let x=pos[0]-(sprite.orig_w/2) as f32+sprite.off_x as f32;
                let y=pos[1]+zomboid_scene::scene::TILE_H as f32-sprite.orig_h as f32+sprite.off_y as f32-obj.render_y_offset*2.0;
                let (u,v)=(world_pixel[0]-x,world_pixel[1]-y);
                if u<0.0 || v<0.0 || u>=sprite.w as f32 || v>=sprite.h as f32 {return false;}
                let offset=((sprite.layer as usize*scene.atlas.height as usize+sprite.ay as usize+v as usize)*scene.atlas.width as usize+sprite.ax as usize+u as usize)*4;
                scene.atlas.rgba.get(offset+3).is_some_and(|a|*a>0)
    }

    pub fn pick_adjacent_floor_glass(&self,scene:&Scene,world_pixel:[f32;2])->Option<FloorGlassTarget>{
        let (x,y,z)=self.controller.player.current_square?;
        let mut hit=None;
        for square in [(x,y,z),(x-1,y,z),(x+1,y,z),(x,y-1,z),(x,y+1,z)] {
            let Ok(Some(t))=scene.floor_glass_target(square) else {continue;};
            if scene.floor_glass_pickup_context(self.collision.position(),t).is_ok()
                && Self::sprite_hit(scene,t.square,t.object_index,world_pixel) {
                if hit.is_some(){return None;}
                hit=Some(t);
            }
        }
        hit
    }

    pub fn request_floor_glass_pickup(&mut self,scene:&Scene,target:FloorGlassTarget)->Result<(),String>{
        if self.window_action_busy() || self.controller.fence_climb_pending_or_active(){return Err("player is busy".into());}
        scene.floor_glass_pickup_context(self.collision.position(),target)?;
        let start=self.controller.player.current_square.ok_or("no pickup approach square")?;
        // Validate factory support without advancing the controlled RNG.
        let scripts=Scripts::new(&scene.state.as_ref().ok_or("missing scene")?.world.scripts);
        let mut check=zomboid_engine::zombie::inventory::runtime::World::new(
            &scripts,self.assets.inventory_sandbox().clone(),self.assets.equipped_encumbrance_multiplier(),0);
        check.create_floor_glass_item(target.variant)?;
        self.controller.request_floor_glass_pickup(start,target.square)?;
        self.floor_glass_target=Some(target);
        Ok(())
    }

    /// Stage an actual Moveable before allowing the scene to delete anything.
    pub fn take_floor_glass_pickup(&mut self,scene:&Scene,clock:Option<&GameClock>)->Result<Option<(FloorGlassTarget,usize)>,String>{
        let Some((start,end))=self.controller.take_floor_glass_pickup() else {return Ok(None);};
        let target=self.floor_glass_target.take().ok_or("pickup event without selected object")?;
        if end!=target.square || self.controller.player.current_square!=Some(start) {return Err("stale floor glass action approach".into());}
        scene.floor_glass_pickup_context(self.collision.position(),target)?;
        let scripts=Scripts::new(&scene.state.as_ref().ok_or("missing scene")?.world.scripts);
        let inv=&mut self.controller.player.inventory;
        let root=inv.root;
        let item=inv.with_world_rng(&scripts,self.assets.inventory_sandbox(),&Self::inventory_clock(clock),
            self.assets.equipped_encumbrance_multiplier(),&mut self.rng,|w|{
            let id=w.create_floor_glass_item(target.variant)?;
            if w.contains_id(root,w.items[id].id){return Err("duplicate floor glass inventory id".into());}
            Ok(id)
        })?;
        Ok(Some((target,item)))
    }

    pub fn await_floor_glass_pickup(&mut self,target:FloorGlassTarget,item:usize){
        self.floor_glass_waiting=Some((target,item));
    }

    pub fn complete_floor_glass_pickup(&mut self,scene:&Scene,clock:Option<&GameClock>,item:usize)->Result<(),String>{
        let scripts=Scripts::new(&scene.state.as_ref().ok_or("missing scene")?.world.scripts);
        let inv=&mut self.controller.player.inventory;
        let root=inv.root;
        inv.with_world_rng(&scripts,self.assets.inventory_sandbox(),&Self::inventory_clock(clock),
            self.assets.equipped_encumbrance_multiplier(),&mut self.rng,|w|{
            if !matches!(w.items.get(item).map(|i|&i.kind),Some(zomboid_engine::zombie::inventory::runtime::item::Kind::BrokenGlass(_))){
                return Err("invalid staged glass item".into());
            }
            if w.add_item(root,item)?!=item{return Err("duplicate floor glass inventory id".into());}
            Ok(())
        })?;
        let severity=self.assets.inventory_sandbox().get_int("InjurySeverity").ok_or("missing InjurySeverity")?;
        let lua_rng=self.pickup_lua_rng.get_or_insert_with(||RandAbstract::new(CellularAutomatonRng::new(
            zomboid_engine::zombie::game_window::RAND_LUA_SEED)));
        self.controller.player.apply_floor_glass_pickup_injury(false,severity,&mut self.rng,lua_rng)?;
        Ok(())
    }

    fn available_items(&self, full_type:&str)->Vec<usize>{
        let inv=&self.controller.player.inventory;
        inv.containers()[inv.root].items.iter().copied().filter(|&id|{
            let it=&inv.items()[id];it.full_type==full_type && !it.broken && it.condition>0 && it.tool_head.as_ref().is_none_or(|h| h.condition>0)
        }).collect()
    }

    pub fn window_menu_options(&self,scene:&Scene,t:WindowTarget)->Vec<(WindowMenuAction,&'static str,bool)>{
        use WindowMenuAction as A;
        let mut opts=Vec::new();
        let clear=t.barricade.is_none() && t.opposite_barricade.is_none();
        if !t.smashed {
            opts.push((A::Toggle,if t.open {"Close window"}else{"Open window"},t.barricade.is_none() && !(t.open&&t.perma_locked)));
            if !t.open {opts.push((A::Smash,"Smash window",clear && scene.window_smash_spawns_glass(t).is_ok()));}
        }
        if t.open || t.smashed {opts.push((A::Climb,"Climb through",scene.window_climb_span(t).is_ok()));}
        if t.smashed && !t.glass_removed {opts.push((A::RemoveGlass,"Remove broken glass",clear && scene.validate_window_mutation(t,WindowMutation::RemoveGlass).is_ok()));}
        if let Some(c)=t.curtain {
            let local=c.square==t.span.0;
            opts.push((A::ToggleCurtain,if c.open {"Close curtains"}else{"Open curtains"},local && scene.validate_window_mutation(t,WindowMutation::ToggleCurtain).is_ok()));
            opts.push((A::RemoveSheet,"Remove curtains",local && scene.validate_window_mutation(t,WindowMutation::RemoveSheet).is_ok()));
        } else {
            opts.push((A::AddSheet,"Add sheet",!self.available_items("Base.Sheet").is_empty() && scene.validate_window_mutation(t,WindowMutation::AddSheet).is_ok()));
        }
        let count=t.barricade.map_or(0,|b|b.num_planks());
        if count<4 {opts.push((A::Barricade,"Barricade (planks)",!self.available_items("Base.Hammer").is_empty()
            && !self.available_items("Base.Plank").is_empty() && self.available_items("Base.Nails").len()>=2 && scene.validate_window_mutation(t,WindowMutation::Barricade{plank_health:1000}).is_ok()));}
        if count>0 {opts.push((A::Unbarricade,"Unbarricade",(!self.available_items("Base.Hammer").is_empty() || !self.available_items("Base.Crowbar").is_empty()) && scene.validate_window_mutation(t,WindowMutation::Unbarricade).is_ok()));}
        opts
    }

    /// Request one original adjacent action. Materials are reserved by stable
    /// arena handle until the scene has acknowledged the actual completion.
    pub fn request_window_menu_action(&mut self,scene:&Scene,t:WindowTarget,action:WindowMenuAction)
        ->Result<Option<WindowMutation>,String>{
        use WindowMenuAction as A;
        if self.window_action_busy() || self.controller.fence_climb_pending_or_active()
            || self.controller.player.current_square!=Some(t.span.0)
            || scene.observe_window(t)?!=t {
            return Err("stale or busy adjacent window context".into());
        }
        if !self.window_menu_options(scene,t).iter().any(|(a,_,enabled)|*a==action&&*enabled){
            return Err("window action requirements not met".into());
        }
        if let Some(name) = match action {
            A::RemoveSheet => Some("Base.Sheet"),
            A::Unbarricade => Some("Base.Plank"),
            _ => None,
        } {
            let scripts = Scripts::new(&scene.state.as_ref().ok_or("missing scene")?.world.scripts);
            let mut check = zomboid_engine::zombie::inventory::runtime::World::new(
                &scripts, self.assets.inventory_sandbox().clone(), self.assets.equipped_encumbrance_multiplier(), 0);
            check.create_item(name)?.ok_or("missing returned window material script")?;
        }
        let (start,end)=t.span;
        let mut materials=WindowMaterials::default();
        let request=match action {
            A::Toggle=>self.controller.request_window_toggle_with_lock(start,end,!t.open,t.locked,t.perma_locked,t.exterior),
            A::Climb=>self.controller.request_window_climb_with_glass(start,end,t.smashed&&!t.glass_removed),
            A::Smash=>self.controller.request_window_smash_with_floor_glass(start,end,scene.window_smash_spawns_glass(t)?),
            A::RemoveGlass=>self.controller.request_window_remove_glass(start,end),
            A::ToggleCurtain=>return Ok(Some(WindowMutation::ToggleCurtain)),
            A::AddSheet=>{
                let sheet=self.available_items("Base.Sheet")[0];
                materials.required.push(sheet);materials.consume.push(sheet);
                self.controller.request_window_aux(start,end,WindowAuxAction::AddSheet)
            }
            A::RemoveSheet=>{
                materials.returned=Some(("Base.Sheet",None));
                self.controller.request_window_aux(start,end,WindowAuxAction::RemoveSheet)
            }
            A::Barricade=>{
                let hammer=self.available_items("Base.Hammer")[0];
                let plank=self.available_items("Base.Plank")[0];
                let nails=self.available_items("Base.Nails");
                materials.required.extend([hammer,plank,nails[0],nails[1]]);
                materials.consume.extend([plank,nails[0],nails[1]]);
                let p=&self.controller.player.inventory.items()[plank];
                let modif=match self.controller.player.perk_level("Woodwork"){
                    2=>1.1,3=>1.14,4=>1.18,5=>1.22,6=>1.26,7=>1.3,8=>1.34,9=>1.4,10=>1.5,_=>1.0
                };
                let plank_health=(((p.condition as f32/p.condition_max as f32*1000.0) as i32) as f32*modif) as i32;
                scene.validate_window_mutation(t,WindowMutation::Barricade{plank_health})?;
                self.controller.request_window_aux(start,end,WindowAuxAction::Barricade{plank_health})
            }
            A::Unbarricade=>{
                let crowbars=self.available_items("Base.Crowbar");
                let crowbar=!crowbars.is_empty();
                let tool=if crowbar {crowbars[0]}else{self.available_items("Base.Hammer")[0]};
                materials.required.push(tool);
                let barricade=t.barricade.ok_or("missing barricade")?;
                // Original removePlank returns a new plank; condition computed
                // from its actual script maximum when factory creates it.
                materials.returned=Some(("Base.Plank",barricade.last_plank_health()));
                self.controller.request_window_aux(start,end,WindowAuxAction::Unbarricade{crowbar,high:barricade.num_planks()%2==0})
            }
        };
        request?;
        self.window_target=Some(t);
        self.window_materials=materials;
        Ok(None)
    }

    pub fn seed_window_demo(&mut self,scene:&Scene,clock:Option<&GameClock>)->Result<(),String>{
        let scripts=Scripts::new(&scene.state.as_ref().ok_or("missing scene")?.world.scripts);
        let inv=&mut self.controller.player.inventory;
        let root=inv.root;
        inv.with_world_rng(&scripts,self.assets.inventory_sandbox(),&Self::inventory_clock(clock),
            self.assets.equipped_encumbrance_multiplier(),&mut self.rng,|w|{
                for name in ["Base.Hammer","Base.Crowbar","Base.Plank","Base.Plank","Base.Sheet","Base.Nails","Base.Nails","Base.Nails","Base.Nails"] {
                    // Explicit demo items use the original script factory.
                    w.add_item_type(root,name)?.ok_or_else(||format!("missing fixture item {name}"))?;
                }
                Ok(())
            })
    }

    fn validate_window_materials(&self)->Result<(),String>{
        let inv=&self.controller.player.inventory;
        for &id in &self.window_materials.required {
            let item=inv.items().get(id).ok_or("window material removed")?;
            if item.container!=Some(inv.root) || item.condition<=0 || item.broken || item.tool_head.as_ref().is_some_and(|h| h.condition<=0) ||
                !inv.containers()[inv.root].items.contains(&id) {return Err("window material no longer available".into());}
        }
        Ok(())
    }

    pub fn complete_window_materials(&mut self,scene:&Scene,clock:Option<&GameClock>)->Result<(),String>{
        self.validate_window_materials()?;
        let materials=self.window_materials.clone();
        if materials.consume.is_empty() && materials.returned.is_none(){self.window_materials=WindowMaterials::default();return Ok(());}
        let scripts=Scripts::new(&scene.state.as_ref().ok_or("missing scene")?.world.scripts);
        let inv=&mut self.controller.player.inventory;
        let root=inv.root;
        inv.with_world_rng(&scripts,self.assets.inventory_sandbox(),&Self::inventory_clock(clock),
            self.assets.equipped_encumbrance_multiplier(),&mut self.rng,|w|{
                if let Some((name,health))=materials.returned {
                    let id=w.add_item_type(root,name)?.ok_or("missing returned window material")?;
                    if let Some(health)=health{
                        let max=w.items[id].condition_max;
                        w.items[id].set_condition_no_sound((max as f32*(health as f32/1000.0).min(1.0)).max(1.0) as i32);
                    }
                }
                for id in materials.consume {w.remove_item(root,id)?;}
                Ok(())
            })?;
        self.window_materials=WindowMaterials::default();
        Ok(())
    }

    /// Drain the one-shot animation event while preserving the selected object identity.
    pub fn take_window_mutation(&mut self) -> Result<Option<(WindowTarget,WindowMutation)>, String> {
        let Some((start,end,mutation)) = self.controller.take_window_mutation() else { return Ok(None); };
        self.validate_window_materials()?;
        let target = self.window_target.take().ok_or("window event without selected object")?;
        if target.span != (start,end) || matches!(mutation,WindowMutation::Toggle {open} if target.open==open) {
            return Err("window animation event does not match selected object".into());
        }
        Ok(Some((target,mutation)))
    }

    pub fn expected_window_mutation(mut target: WindowTarget, mutation: WindowMutation) -> WindowTarget {
        match mutation {
            WindowMutation::Toggle {open} => {target.open=open;target.locked=false;}
            WindowMutation::BreakLock => target.perma_locked=true,
            _ => {}
        }
        target
    }

    pub fn await_window_mutation(&mut self, target: WindowTarget, mutation: WindowMutation) {
        self.window_waiting = Some((target,mutation));
    }

    pub fn window_mutation_pending(&self) -> bool { self.window_waiting.is_some() }


    /// Shift+Interact follows the original curtain-only window context branch.
    pub fn update_curtain_context_key(&mut self,scene:&Scene,down:bool,allow:bool)->Result<Option<WindowTarget>,String>{
        if !allow || self.window_action_busy() || self.controller.fence_climb_pending_or_active(){
            self.context_key.clear();
            return Ok(None);
        }
        let f=self.controller.player.base.forward_direction;
        let dir=IsoDirections::from_angle_xy(f.x,f.y);
        let pos=self.collision.position();
        let mut result=Ok(None);
        self.context_key.update(down,1.0/TICK_HZ,true,true,|_|{
            match scene.player_window_context(pos,dir){
                Ok(Some(t)) if scene.validate_window_mutation(t,WindowMutation::ToggleCurtain).is_ok()=>{
                    result=Ok(Some(t));true
                }
                Err(e)=>{result=Err(e);false}
                _=>false,
            }
        });
        result
    }

    /// Original use-key timing and scoped directional window/door/fence
    /// selection. Return true only for an immediate directional door request.
    pub fn update_context_key(&mut self, scene: &Scene, down: bool, allow: bool) -> Result<bool,String> {
        let mut door_fallback = false;
        let mut result = Ok(());
        let p = self.collision.position();
        let forward = self.controller.player.base.forward_direction;
        let facing = IsoDirections::from_angle_xy(forward.x, forward.y);
        let controller = &mut self.controller;
        if !allow || controller.fence_climb_pending_or_active() || controller.window_action_pending_or_active() || self.window_waiting.is_some() || self.floor_glass_waiting.is_some() {
            // This bounded host action cannot be queued while another
            // interaction or movement owns the player.
            self.context_key.clear();
            return Ok(false);
        }
        self.context_key.update(down, 1.0/TICK_HZ, true, true, |seconds| {
            match scene.player_window_context(p, facing) {
                Ok(Some(target)) => {
                    let climb = scene.window_climb_span(target).is_ok();
                    let action = if target.smashed {
                        // The scene admits only clear same-level floors; this also
                        // establishes isSafeToClimbOver for a glass-removed portal.
                        ((target.glass_removed || seconds>=0.5) && climb).then_some(ContextAction::ClimbThroughWindow)
                    } else {
                        if target.barricade.is_some() || (seconds>=0.5 && target.opposite_barricade.is_some()) {None}
                        else {intact_window_context(target.open,target.perma_locked,seconds,climb)}
                    };
                    let request = match action {
                        Some(ContextAction::ClimbThroughWindow) => controller.request_window_climb_with_glass(target.span.0,target.span.1,target.smashed&&!target.glass_removed),
                        Some(ContextAction::ToggleWindow) => controller.request_window_toggle_with_lock(target.span.0,target.span.1,!target.open,target.locked,target.perma_locked,target.exterior),
                        _ => return false,
                    };
                    match request {
                        Ok(()) => { self.window_target = Some(target); return true; }
                        Err(e) => { result = Err(e); return false; }
                    }
                }
                Ok(None) => {}
                Err(e) => { result = Err(e); return false; }
            }
            match scene.player_door_context(p,facing) {
                Ok(Some(_)) => { door_fallback = true; return true; }
                Ok(None) => {}
                Err(e) => { result = Err(e); return false; }
            }
            match scene.player_low_fence_context(p, facing) {
                Ok(Some((start,end))) => {
                    // An ineligible initiation is not a door interaction.
                    controller.request_low_fence_climb(start,end).is_ok()
                }
                Ok(None) => false,
                Err(e) => { result = Err(e); false }
            }
        });
        result.map(|()| door_fallback)
    }
}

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
    org::lwjgl::util::vector::matrix4f::Matrix4f,
    zombie::{
        characters::{
            player_controller::{PlayerController, PlayerFrameTime, PlayerLocomotionAssets},
            player_runtime::{BareHandsIdentity, LocalPlayer, LocalPlayerInput, LocalPlayerSpawn},
            survivor_desc::SurvivorDesc,
        },
        core::{
            random::rand_abstract::RandAbstract, skinnedmodel::visual::human_visual::HumanVisual,
        },
        game_time::GameTime,
        inventory::runtime::world::Scripts,
        zomboid_file_system::ZomboidFileSystem,
    },
};
use zomboid_scene::{
    scene::{Mover, Scene},
    sim::{GameClock, Player, TICK_HZ},
};

pub struct DesktopPlayer {
    pub controller: PlayerController,
    pub inventory_ui: DesktopInventory,
    assets: PlayerLocomotionAssets,
    pub collision: PlayerCollision,
    rng: RandAbstract<Random>,
    texture: (Vec<u8>, u32, u32),
    previous_run: bool,
    auto_drink: bool,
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
        self.inventory_ui.transfer_selected(scene, &mut self.controller.player, &mut self.rng,
            self.assets.inventory_sandbox(), &Self::inventory_clock(clock), self.assets.equipped_encumbrance_multiplier())
    }

    pub fn inventory_snapshot(&mut self, scene: &Scene, clock: Option<&GameClock>) -> Result<zomboid_engine::zombie::lua::inventory_ui::InventorySnapshot, String> {
        self.inventory_ui.lua_snapshot(scene, &mut self.controller.player,
            self.assets.inventory_sandbox(), &Self::inventory_clock(clock), self.assets.equipped_encumbrance_multiplier())
    }

    pub fn transfer_inventory_handle(&mut self, scene: &Scene, clock: Option<&GameClock>, item: usize, source: usize, destination: usize) -> Result<zomboid_engine::zombie::characters::player_inventory::TransferOutcome, String> {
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
        let rates = self.collision.rates(scene, &self.controller.player)?;
        let input = LocalPlayerInput {
            move_vector: LocalPlayerInput::keyboard_move_vector(
                keys[0], keys[1], keys[2], keys[3], run, true,
            ),
            run_button: run,
            sprint_button: sprint,
            crouch_button: crouch,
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
        let root = self.controller.begin_tick_with_auto_drink(input, &rates, time, |player| {
            if auto_drink { inventory_ui.auto_drink(scene, player, sandbox, &inventory_clock, multiplier)?; }
            Ok(())
        })?;
        let p = self.collision.position();
        if let Some(chunk) = scene.stream_pending_move_chunk(&p, root.x, root.y) {
            prioritize(chunk, (p.x, p.y));
        }
        self.collision.resolve(scene, root)?;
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
}

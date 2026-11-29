//! Desktop integration of the controlled, naked local human. Saved-player rows
//! supply only spawn coordinates; no save writer, clothing, Lua lifecycle or
//! complete character restoration is implied.
use crate::{
    character_renderer::{load_body_texture, CharacterRenderer},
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
    sim::{Player, TICK_HZ},
};

pub struct DesktopPlayer {
    pub controller: PlayerController,
    assets: PlayerLocomotionAssets,
    pub collision: PlayerCollision,
    rng: RandAbstract<Random>,
    time: PlayerFrameTime,
    texture: (Vec<u8>, u32, u32),
    previous_run: bool,
}

impl DesktopPlayer {
    pub fn new(root: &Path, scene: &Scene, spawn: Player) -> Result<Self, String> {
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
        let clock = GameTime {
            fps_multiplier: 60.0 / TICK_HZ,
            ..Default::default()
        };
        let time = PlayerFrameTime::from_game_time(&clock, 1.0 / TICK_HZ);
        // Prime the idle animation at the actual spawn.
        let rates = collision.rates(scene, &controller.player)?;
        let delta = controller.begin_tick(LocalPlayerInput::default(), &rates, time)?;
        if delta.get_length_squared() != 0.0 {
            return Err("unexpected deferred motion before first animation update".into());
        }
        controller.finish_tick(time, rates.in_room, &mut rng)?;
        Ok(Self {
            controller,
            assets,
            collision,
            rng,
            time,
            texture,
            previous_run: false,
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

    /// Keyboard sampling uses the actual CharacterInputComponent conversion.
    pub fn tick(
        &mut self,
        scene: &Scene,
        keys: [bool; 4],
        run: bool,
        sprint: bool,
        prioritize: impl FnOnce((i32, i32), (f32, f32)),
    ) -> Result<(), String> {
        let rates = self.collision.rates(scene, &self.controller.player)?;
        let input = LocalPlayerInput {
            move_vector: LocalPlayerInput::keyboard_move_vector(
                keys[0], keys[1], keys[2], keys[3], run, true,
            ),
            run_button: run,
            sprint_button: sprint,
            previous_run_button: self.previous_run,
            ..Default::default()
        };
        self.previous_run = run;
        let root = self.controller.begin_tick(input, &rates, self.time)?;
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
            .finish_tick(self.time, in_room, &mut self.rng)?;
        // The original event is produced, including its RNG draw; the
        // desktop's placeholder zombie AI has no WorldSoundManager bridge yet.
        for footstep in self.controller.take_footsteps() {
            log::trace!("player footstep: {:?}", footstep);
        }
        Ok(())
    }
}

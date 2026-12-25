//! The vehicles between the world scene and the menu session: the session holds them (they are Lua's objects), the scene
//! holds the chunks. For the session's frame the scene lends its `SceneState`, then follows what the vehicles did.
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError};

use winit::application::ApplicationHandler;
use zomboid_engine::zombie::iso::chunk_physics::update_physics_for_level;
use zomboid_engine::zombie::iso::vector2::Vector2;
use zomboid_engine::zombie::lua::client_boot::MenuSession;
use zomboid_engine::zombie::lua::vehicles::car_controller::DrivingKeys;
use zomboid_engine::zombie::lua::vehicles::host::{ChunkShape, VehicleFrame, VehicleHost};
use zomboid_engine::zombie::lua::vehicles::stats::LootRequest;
use zomboid_engine::zombie::lua::vehicles::Ground;
use zomboid_scene::new_chunk_loot::vehicles::{FilledContainers, VehicleLoot};
use zomboid_scene::scene::SceneState;
use zomboid_scene::vehicle_ground::SceneGround;

use crate::session_ui::SessionInput;

/// The world scene of a game started from the menu.
pub trait WorldScene: ApplicationHandler {
    /// The chunks for the session's frame, with what is new in them. None: the vehicles wait.
    fn lend(&mut self, seen: &mut SeenChunks) -> Option<(SceneState, VehicleFrame)>;
    /// The loot of a new vehicle, drawn where the tables are.
    fn vehicle_loot(&mut self, loot: VehicleLoot) -> Option<Receiver<FilledContainers>>;
    /// The chunks come back, with what the vehicles did.
    fn give_back(&mut self, state: SceneState, did: Option<VehicleNews>);
}

/// The chunks the session's vehicles know, by the revision their shapes were made from.
#[derive(Default)]
pub struct SeenChunks {
    revisions: HashMap<(i32, i32), u64>,
    /// The chunks whose new vehicles were handed over: a parked chunk comes back with the same list
    spawned: HashSet<(i32, i32)>,
}

/// What the vehicles did in a frame that the scene follows.
#[derive(Debug, Default)]
pub struct VehicleNews {
    /// The player sits in a vehicle, and looks this way
    pub seated: Option<[f32; 2]>,
    /// IsoMovingObject.setX, setY, setZ of the player by a vehicle
    pub player_at: Option<[f32; 3]>,
    /// IsoGameCharacter.setForwardDirection of the player by a vehicle
    pub player_facing: Option<[f32; 2]>,
    /// WorldSoundManager.addSound: place, radius, volume
    pub sounds: Vec<([i32; 3], i32, i32)>,
}

#[derive(Default)]
pub struct DesktopVehicles {
    host: Option<VehicleHost>,
    ground: Rc<SceneGround>,
    seen: SeenChunks,
    frame: Option<VehicleFrame>,
    /// The new vehicles whose loot is being drawn
    waiting: Vec<(LootRequest, Option<Receiver<FilledContainers>>)>,
    /// The host's lines already printed
    printed: usize,
}

impl DesktopVehicles {
    /// Before the session's frame.
    pub fn before(&mut self, w: &mut dyn WorldScene) {
        if let Some((state, frame)) = w.lend(&mut self.seen) {
            *self.ground.0.borrow_mut() = Some(state);
            self.frame = Some(frame);
        }
    }

    /// The vehicles' step inside the session's frame.
    pub fn step(
        &mut self,
        session: &mut MenuSession,
        root: &Path,
        input: &SessionInput,
        now_ms: i64,
    ) {
        let Some(mut f) = self.frame.take() else {
            return;
        };
        let world = Rc::clone(&session.lm.statics);
        let world = &world.state.vehicles;
        if world.ground.borrow().is_none() {
            let ground: Rc<dyn Ground> = self.ground.clone();
            *world.ground.borrow_mut() = Some(ground);
        }
        f.now_ms = now_ms;
        f.paused = input.paused || input.menu_open;
        let maps = session.key_maps();
        let down = |name: &str| {
            let held = |k: i32| usize::try_from(k).is_ok_and(|k| input.keys.contains(&k));
            maps.which_key_down(name, held) != 0
        };
        f.keys = DrivingKeys {
            left: down("Left"),
            right: down("Right"),
            forward: down("Forward"),
            backward: down("Backward"),
            brake: down("Brake"),
            cruise_control: down("CruiseControl"),
        };
        let host = self.host.get_or_insert_with(|| {
            let save = GameLoadingHost::current_save_dir(session);
            VehicleHost::new(root, Path::new(&save))
        });
        host.step(session, f);
        // an answer that will not come any more is an empty one
        let ready = |r: &Option<Receiver<_>>| match r.as_ref().map(Receiver::try_recv) {
            Some(Ok(filled)) => Some(filled),
            Some(Err(TryRecvError::Empty)) => None,
            Some(Err(TryRecvError::Disconnected)) | None => Some(Vec::new()),
        };
        self.waiting.retain(|(request, answer)| {
            let filled = ready(answer);
            if let Some(filled) = &filled {
                host.fill(session, request, filled);
            }
            filled.is_none()
        });
        let log = std::mem::take(&mut *world.log.borrow_mut());
        for line in log {
            self.printed += 1;
            if self.printed <= 200 {
                eprintln!("vehicles: {line}");
            }
        }
    }

    /// After the session's frame.
    pub fn after(&mut self, w: &mut dyn WorldScene, session: &MenuSession) {
        let state = self.ground.0.borrow_mut().take();
        let Some(state) = state else {
            return;
        };
        let world = &session.lm.statics.state.vehicles;
        let vehicle = world.player_vehicle.borrow().clone();
        let news = VehicleNews {
            seated: vehicle.map(|v| {
                let f = v.get_forward_vector();
                [f.x, f.z]
            }),
            player_at: world.player_moved.take(),
            player_facing: world.player_facing.take(),
            sounds: world
                .world_sounds
                .take()
                .iter()
                .map(|s| (s.at, s.radius, s.volume))
                .collect(),
        };
        // NOT PORTED: what a vehicle breaks in the world, and the vehicles' own sounds
        world.object_hits.borrow_mut().clear();
        world.sounds.borrow_mut().clear();
        for request in world.loot.take() {
            let answer = w.vehicle_loot(VehicleLoot {
                script_type: request.script_type.clone(),
                skin: request.skin,
                special_loot_chance: request.special_loot_chance,
                at: request.vehicle.square_at(),
                containers: request.containers(),
            });
            self.waiting.push((request, answer));
        }
        w.give_back(state, self.host.is_some().then_some(news));
    }
}

/// zombie.iso.IsoChunkMap.CalcChunkWidth for the window's size
fn chunk_grid_width((w, h): (u32, u32)) -> i32 {
    let del = (w as f32 / 1920.0).max(h as f32 / 1080.0).min(1.0);
    let mut width = (f64::from(13.0 * del) * 1.5) as i32;
    if width / 2 * 2 == width {
        width += 1;
    }
    width.min(19)
}

impl WorldScene for crate::App {
    fn lend(&mut self, seen: &mut SeenChunks) -> Option<(SceneState, VehicleFrame)> {
        let player = self.real_player.as_ref()?.position();
        let size = self.live.as_ref().map(|l| (l.config.width, l.config.height))?;
        let mut st = self.scene.state.take()?;
        let mut f = VehicleFrame::default();
        let grid = &st.world.meta_grid;
        f.bounds = [grid.min_x, grid.min_y, grid.max_x, grid.max_y];
        let width = chunk_grid_width(size);
        let at = |v: f32| (v / 8.0).floor() as i32 - width / 2;
        f.window = [at(player.x), at(player.y), width];
        let here: HashSet<_> = st.chunks.iter().map(|c| (c.wx, c.wy)).collect();
        let gone = seen.revisions.keys().filter(|c| !here.contains(c));
        f.unloaded = gone.copied().collect();
        for c in &f.unloaded {
            seen.revisions.remove(c);
        }
        // the shapes of the levels: no meshes are known to the library yet
        let meshes = HashMap::new();
        for c in &mut st.chunks {
            let at = (c.wx, c.wy);
            if !c.vehicles.is_empty() {
                let new = std::mem::take(&mut c.vehicles);
                if seen.spawned.insert(at) {
                    f.spawned.push((at, new));
                }
            }
            let revision = self.scene.fbo_chunk_revision(at.0, at.1);
            let before = seen.revisions.insert(at, revision);
            if before.is_none() {
                f.loaded.push(at);
            }
            if before == Some(revision) {
                continue;
            }
            let levels = (c.get_min_level(), c.get_max_level());
            for level in levels.0..=levels.1 {
                let (sprites, alias) = (&st.world.sprites, &st.world.alias);
                f.shapes.push(ChunkShape {
                    chunk: at,
                    levels,
                    level,
                    command: update_physics_for_level(c, level, sprites, alias, &meshes),
                });
            }
        }
        Some((st, f))
    }

    fn vehicle_loot(&mut self, loot: VehicleLoot) -> Option<Receiver<FilledContainers>> {
        let answer = self.async_stream.as_ref()?.vehicle_loot(loot);
        answer.inspect_err(|e| log::error!("{e}")).ok()
    }

    fn give_back(&mut self, state: SceneState, did: Option<VehicleNews>) {
        self.scene.state = Some(state);
        let (Some(p), Some(did)) = (&mut self.real_player, did) else {
            return;
        };
        p.seated = did.seated.map(|[x, y]| Vector2::new(x, y));
        if let Some(at) = did.player_at {
            p.collision.place(&self.scene, at);
            p.collision.sync(&mut p.controller.player);
        }
        if let Some([x, y]) = did.player_facing {
            p.controller.player.base.forward_direction = Vector2::new(x, y);
        }
        for (at, radius, volume) in did.sounds {
            p.vehicle_noise(at, radius, volume);
        }
    }
}

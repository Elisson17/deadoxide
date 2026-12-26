//! Every vehicle story runs in a session of the game, on a flat street: its cars, items and animals come to the world and
//! nothing of it fails. What each story makes is in `vehicle_story_bodies`, from the original.
//! Needs the installation, its PZBullet64 library and a save of the real game in profile/Saves/Sandbox.
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use zomboid_engine::zombie::iso::zones::zone::Zone;
use zomboid_engine::zombie::lua::client_boot::MenuSession;
use zomboid_engine::zombie::lua::vehicles::host::{VehicleFrame, VehicleHost};
use zomboid_engine::zombie::lua::vehicles::{Ground, GroundSquare, HitObject, NearBuilding};
use zomboid_engine::zombie::randomized_world::registry::{RandomizedWorldRegistry, StoryList};
use zomboid_engine::zombie::randomized_world::story::KindFields;
use zomboid_engine::zombie::randomized_world::vehicle_story::{ReadyStory, StoryChunk};

/// A street without end
struct Street;

impl Ground for Street {
    fn square(&self, _: i32, _: i32, z: i32) -> Option<GroundSquare> {
        (z == 0).then(|| GroundSquare {
            has_floor: true,
            outside: true,
            free: true,
            ..Default::default()
        })
    }
    fn zone_type(&self, _: i32, _: i32, _: i32) -> Option<String> {
        None
    }
    fn zones(&self, _: i32, _: i32) -> Vec<(String, Option<String>)> {
        // the cars of RVSRegionalProfessionVehicle are those of a region
        vec![("Region".into(), Some("Louisville".into()))]
    }
    fn vehicle_zone_name(&self, _: i32, _: i32, _: i32) -> Option<String> {
        None
    }
    fn nearest_building(&self, _: f32, _: f32) -> Option<NearBuilding> {
        None
    }
    fn is_valid_chunk(&self, _: i32, _: i32) -> bool {
        true
    }
    fn hit_objects(&self, _: (i32, i32, i32), _: &mut Vec<HitObject>) {}
    fn road_material(&self, _: i32, _: i32, _: i32) -> f32 {
        0.0
    }
    fn line_clear_collide(&self, _: [f32; 2], _: [f32; 2], _: i32, _: i32) -> Result<bool, String> {
        Ok(false)
    }
}

/// The first save of the real game, copied to `cache` as the latest one, without its cars.
fn copy_save(root: &Path, cache: &Path) -> Option<PathBuf> {
    let saves = root.join("project_zomboid_rust/profile/Saves/Sandbox");
    let mut saves: Vec<_> = std::fs::read_dir(saves)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("map_ver.bin").is_file() && p.join("players.db").is_file())
        .collect();
    saves.sort();
    let to = cache.join("Saves/Sandbox/R");
    std::fs::create_dir_all(&to).expect("save dir");
    let files = std::fs::read_dir(saves.first()?).expect("the save");
    for e in files.flatten().filter(|e| e.path().is_file()) {
        if e.file_name() != "vehicles.db" {
            std::fs::copy(e.path(), to.join(e.file_name())).expect("copy");
        }
    }
    std::fs::write(cache.join("latestSave.ini"), "R\nSandbox\n").expect("latestSave.ini");
    Some(to)
}

/// The story, and the fewest vehicles it leaves on an empty street
const STORIES: [(&str, usize); 23] = [
    ("RVSUtilityVehicle", 1),
    ("RVSConstructionSite", 1),
    ("RVSBurntCar", 1),
    ("RVSPoliceBlockadeShooting", 2),
    ("RVSPoliceBlockade", 2),
    ("RVSCarCrash", 2),
    ("RVSAmbulanceCrash", 2),
    ("RVSCarCrashCorpse", 1),
    ("RVSChangingTire", 1),
    ("RVSFlippedCrash", 1),
    ("RVSBanditRoad", 2),
    ("RVSTrailerCrash", 2),
    ("RVSCrashHorde", 1),
    ("RVSCarCrashDeer", 1),
    ("RVSDeadEnd", 1),
    ("RVSRegionalProfessionVehicle", 1),
    ("RVSRoadKill", 0),
    ("RVSRoadKillSmall", 0),
    ("RVSAnimalOnRoad", 0),
    ("RVSHerdOnRoad", 0),
    ("RVSAnimalTrailerOnRoad", 1),
    ("RVSRichJerk", 1),
    ("RVSPlonkies", 1),
];

/// The stories that leave an animal, alive or dead
const ANIMALS: [&str; 6] = [
    "RVSCarCrashDeer",
    "RVSRoadKill",
    "RVSRoadKillSmall",
    "RVSAnimalOnRoad",
    "RVSHerdOnRoad",
    "RVSAnimalTrailerOnRoad",
];

#[test]
fn every_vehicle_story_comes_to_the_world() {
    let root = std::env::var_os("PZ_ROOT").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."),
        PathBuf::from,
    );
    let cache = std::env::temp_dir().join(format!("pz-vehicle-stories-{}", std::process::id()));
    let save = root
        .join("media/lua")
        .is_dir()
        .then(|| copy_save(&root, &cache));
    let Some(save) = save.flatten() else {
        eprintln!("skipped: no game install or no save of the real game in profile/Saves/Sandbox");
        return;
    };
    let mut s = MenuSession::boot(&root, &cache.to_string_lossy(), 0, true).expect("boot");
    {
        let mut game = s.lm.statics.state.game.borrow_mut();
        game.game_mode = "Sandbox".into();
        game.game_save_world = "R".into();
    }
    s.start_loading();
    for _ in 0..4 {
        s.frame(false).expect("queue, then loading");
    }
    let player = s.world_load.player0.clone().expect("players[0]");
    let (cx, cy) = {
        let p = player.player.borrow();
        let m = &p.character.moving;
        ((m.x as i32).div_euclid(8), (m.y as i32).div_euclid(8))
    };
    let statics = Rc::clone(&s.lm.statics);
    let world = &statics.state.vehicles;
    *world.ground.borrow_mut() = Some(Rc::new(Street));
    let window = [cx - 6, cy - 6, 13];
    let bounds = [
        cx.div_euclid(32) - 1,
        cy.div_euclid(32) - 1,
        cx.div_euclid(32) + 1,
        cy.div_euclid(32) + 1,
    ];
    let mut host = VehicleHost::new(&root, &save, false);
    let mut now_ms = 1_000_000;
    let mut step = |host: &mut VehicleHost, s: &mut MenuSession, first: VehicleFrame| {
        now_ms += 17;
        let frame = VehicleFrame {
            window,
            bounds,
            now_ms,
            seat_clips: [0.5, 0.5],
            ..first
        };
        host.step(s, frame);
        s.tick_animals();
    };
    let first = VehicleFrame {
        loaded: (0..13 * 13)
            .map(|i| (window[0] + i % 13, window[1] + i / 13))
            .collect(),
        ..Default::default()
    };
    step(&mut host, &mut s, first);

    let mut registry = RandomizedWorldRegistry::new();
    for (name, _) in STORIES {
        registry
            .add(StoryList::Vehicle, name)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    let mut wrong = Vec::new();
    for ((name, cars), story) in STORIES
        .into_iter()
        .zip(&registry.randomized_vehicle_story_list)
    {
        let (mut fewest, mut most_animals) = (usize::MAX, 0);
        let animals = || {
            zomboid_engine::zombie::lua::animals::on_all(&statics, |l| {
                l.iter().map(|(k, _)| k).collect::<HashSet<_>>()
            })
            .unwrap_or_default()
        };
        for turn in 0..6 {
            world.log.borrow_mut().clear();
            let before = animals();
            let along_x = turn % 2 == 0;
            let (w, h) = if along_x { (100, 12) } else { (12, 100) };
            // three chunks west of the player, who stands in nobody's way there
            let (wx, wy) = (cx - 3, cy);
            let zone = Zone::new("", "Nav", wx * 8 + 4 - w / 2, wy * 8 + 4 - h / 2, 0, w, h);
            let mut story = story.clone();
            if let KindFields::Vehicle(v) = &mut story.kind {
                v.horizontal_zone = along_x;
                v.zone_width = 12;
            }
            let ready = ReadyStory {
                story,
                zone,
                chunk: StoryChunk {
                    wx,
                    wy,
                    has_vehicles: false,
                    has_water_square: false,
                },
                area: [wx * 8, wy * 8, wx * 8 + 8, wy * 8 + 8],
            };
            let frame = VehicleFrame {
                stories: vec![ready],
                ..Default::default()
            };
            step(&mut host, &mut s, frame);
            // a dead one is a corpse after its update, and those of a trailer go in it
            let new = animals().difference(&before).count();
            most_animals = most_animals.max(new);
            step(&mut host, &mut s, VehicleFrame::default());
            let count = world.vehicles.borrow().len();
            fewest = fewest.min(count);
            let people = world.story_people.take();
            let bags = world.bags.take().len();
            let trouble = statics.state.live_animals.trouble.take();
            println!(
                "{name} {turn}: {count} vehicles, {} zombies, {} corpses, {new} animals, {bags} bags",
                people.zombies.len(),
                people.corpses.len()
            );
            let log = world.log.take();
            wrong.extend(
                log.into_iter()
                    .chain(trouble)
                    .map(|l| format!("{name}: {l}")),
            );
            s.run_lua(
                "local all = getCell():getVehicles() \
                 for i = all:size() - 1, 0, -1 do all:get(i):permanentlyRemove() end",
            )
            .expect("the street is empty again");
            step(&mut host, &mut s, VehicleFrame::default());
        }
        if ANIMALS.contains(&name) && most_animals == 0 {
            wrong.push(format!("{name}: no animal"));
        }
        if fewest < cars {
            wrong.push(format!("{name}: {fewest} vehicles"));
        }
    }
    wrong.sort();
    wrong.dedup();
    let _ = std::fs::remove_dir_all(&cache);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

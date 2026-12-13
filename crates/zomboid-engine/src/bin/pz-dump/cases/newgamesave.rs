//! pz-dump newgamesave: bytes of the original new-game map version file.

use std::fmt::Write as _;
use std::path::Path;
use zomboid_engine::java_nio::ByteBufferWriter;
use zomboid_engine::zombie::characters::body_damage::{fitness::Fitness, nutrition::Nutrition};
use zomboid_engine::zombie::characters::iso_player::player_db;
use zomboid_engine::zombie::game_time::{CorePoisonous, GameTime};
use zomboid_engine::zombie::iso::building_def::BuildingDef;
use zomboid_engine::zombie::iso::iso_meta_cell::IsoMetaCell;
use zomboid_engine::zombie::iso::iso_meta_grid::{BuildingRef, IsoMetaGrid, RoomRef};
use zomboid_engine::zombie::iso::map_meta::MapMeta;
use zomboid_engine::zombie::iso::room_def::RoomDef;
use zomboid_engine::zombie::iso::weather::climate_manager::ClimateManager;
use zomboid_engine::zombie::iso::world_version::write_map_ver;
use zomboid_engine::zombie::network::id::object_id_manager::write_new_game_ids;
use zomboid_engine::zombie::world::dictionary_data::DictionaryData;
use zomboid_engine::zombie::world::world_dictionary::init_new_game_empty;

/// zombie.GameWindow.save(boolean): write and print each `map_ver.bin` fixture in the scratch save.
fn newgamesave(scratch: &Path, source: &Path, source_db: &Path) -> Result<String, String> {
    let cases = [
        ("rosewood", Some("Muldraugh, KY")),
        (
            "map-list",
            Some("Brandenburg, KY;Echo Creek, KY;Muldraugh, KY"),
        ),
        ("empty", Some("")),
        ("null", None),
        ("utf16", Some("Café € 😀")),
    ];
    let mut out = String::new();
    for (label, map) in cases {
        let dir = scratch.join(format!("rust-{label}"));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let bytes = write_map_ver(map);
        std::fs::write(dir.join("map_ver.bin"), &bytes).map_err(|e| e.to_string())?;
        let _ = write!(out, "map_ver {label} {} ", bytes.len());
        for byte in bytes {
            let _ = write!(out, "{byte:02x}");
        }
        out.push('\n');
    }
    for (label, dictionary) in [
        ("empty", DictionaryData::new_empty()),
        (
            "loaded",
            DictionaryData::load_from_byte_buffer(
                &std::fs::read(source).map_err(|e| e.to_string())?,
            )?,
        ),
    ] {
        let dir = scratch.join(format!("rust-dictionary-{label}"));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let bytes = dictionary.save_to_byte_buffer()?;
        std::fs::write(dir.join("WorldDictionary.bin"), &bytes).map_err(|e| e.to_string())?;
        let _ = write!(out, "dictionary {label} {} ", bytes.len());
        for byte in bytes {
            let _ = write!(out, "{byte:02x}");
        }
        out.push('\n');
    }
    let init_dir = scratch.join("rust-init-empty");
    let _ = init_new_game_empty(&init_dir)?;
    let bytes = std::fs::read(init_dir.join("WorldDictionary.bin")).map_err(|e| e.to_string())?;
    let _ = write!(out, "dictionary init-empty {} ", bytes.len());
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out.push('\n');
    let readable =
        std::fs::read(init_dir.join("WorldDictionaryReadable.lua")).map_err(|e| e.to_string())?;
    let _ = write!(out, "dictionary readable-empty {} ", readable.len());
    for byte in readable {
        let _ = write!(out, "{byte:02x}");
    }
    out.push('\n');
    let _ = writeln!(
        out,
        "dictionary transient-empty {} {}",
        init_dir.join("WorldDictionary.tmp").exists(),
        init_dir.join("WorldDictionaryLog.lua").exists()
    );
    let player_db_file = scratch.join("rust-playerdb/players.db");
    if player_db_file.try_exists().map_err(|e| e.to_string())? {
        std::fs::remove_file(&player_db_file).map_err(|e| e.to_string())?;
    }
    let player = player_db::load_local_players(source_db)?
        .into_iter()
        .find(|row| row.sql_id == 1)
        .ok_or("source player missing")?;
    player_db::write_local_player(&player_db_file, &player)?;
    let bytes = std::fs::read(player_db_file).map_err(|e| e.to_string())?;
    let _ = write!(out, "playerdb file {} ", bytes.len());
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out.push('\n');
    let id_dir = scratch.join("rust-id-manager");
    let bytes = write_new_game_ids(&id_dir)?;
    let _ = write!(out, "id_manager new {} ", bytes.len());
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out.push('\n');
    let mut grid = IsoMetaGrid::default();
    grid.create_step1(Path::new("."), &[], (0, 0, 1, 1))?;
    let mut buffer = ByteBufferWriter::new();
    grid.save_single_player(&MapMeta::default(), &mut buffer)?;
    let bytes = buffer.bytes();
    let meta_dir = scratch.join("rust-mapmeta-empty");
    std::fs::create_dir_all(&meta_dir).map_err(|e| e.to_string())?;
    std::fs::write(meta_dir.join("map_meta.bin"), bytes).map_err(|e| e.to_string())?;
    let _ = write!(out, "map_meta empty {} ", bytes.len());
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out.push('\n');
    let mut cell = IsoMetaCell::new(0, 0, Some(0));
    let mut room = RoomDef::new(1, "kitchen".into());
    room.meta_id = 0x123456789;
    room.explored = true;
    room.lights_active = true;
    room.roof_fixed = true;
    grid.room_defs.push(room);
    cell.room_list.push(RoomRef(0));
    let mut transient_room = RoomDef::new(2, "temporary".into());
    transient_room.user_defined = true;
    grid.room_defs.push(transient_room);
    cell.room_list.push(RoomRef(1));
    let building = BuildingDef {
        meta_id: 0x23456789a,
        alarmed: true,
        key_id: 44123,
        seen: true,
        has_been_visited: true,
        loot_respawn_hour: 18,
        alarm_decay: 77,
        ..Default::default()
    };
    grid.building_defs.push(building);
    cell.buildings.push(BuildingRef(0));
    grid.building_defs.push(BuildingDef {
        user_defined: true,
        ..Default::default()
    });
    cell.buildings.push(BuildingRef(1));
    grid.set_cell(0, cell);
    let mut buffer = ByteBufferWriter::new();
    grid.save_single_player(&MapMeta::default(), &mut buffer)?;
    let bytes = buffer.bytes();
    let meta_dir = scratch.join("rust-mapmeta-populated");
    std::fs::create_dir_all(&meta_dir).map_err(|e| e.to_string())?;
    std::fs::write(meta_dir.join("map_meta.bin"), bytes).map_err(|e| e.to_string())?;
    let _ = write!(out, "map_meta populated {} ", bytes.len());
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out.push('\n');
    let mut time = GameTime {
        multiplier: 1.25,
        nights_survived: 2,
        target_zombies: 743,
        last_time_of_day: 8.5,
        time_of_day: 9.75,
        day: 12,
        month: 6,
        year: 1993,
        helicopter_day1: 7,
        helicopter_time1_start: 15,
        helicopter_time1_end: 18,
        ..GameTime::default()
    };
    time.table = None;
    let core = CorePoisonous {
        poisonous_berry: Some("Base.Berry".into()),
        poisonous_mushroom: Some("Base.Mushroom".into()),
    };
    let mut climate = ClimateManager::default();
    climate.simplex_offset_a = 123.0;
    climate.simplex_offset_b = 8123.0;
    climate.simplex_offset_c = -456.0;
    climate.simplex_offset_d = -8765.0;
    let bytes = time.save_single_player(&core, &climate)?;
    let time_dir = scratch.join("rust-maptime");
    std::fs::create_dir_all(&time_dir).map_err(|e| e.to_string())?;
    std::fs::write(time_dir.join("map_t.bin"), &bytes).map_err(|e| e.to_string())?;
    let _ = write!(out, "map_t new {} ", bytes.len());
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out.push('\n');
    let nutrition = Nutrition {
        calories: 1234.5,
        proteins: -12.25,
        lipids: 44.5,
        carbohydrates: 9.75,
        weight: 72.25,
        ..Nutrition::new()
    };
    let mut buffer = ByteBufferWriter::new();
    nutrition.save(&mut buffer);
    let bytes = buffer.bytes();
    let _ = write!(out, "player nutrition {} ", bytes.len());
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out.push('\n');
    let mut fitness = Fitness::default();
    fitness.stiffness_inc_map.insert("arms".into(), 1.5);
    fitness.stiffness_inc_map.insert("legs".into(), 2.25);
    fitness.stiffness_timer_map.insert("arms".into(), 11);
    fitness.regularity_map.insert("pushups".into(), 0.375);
    fitness.bodypart_to_inc_stiffness = vec!["arms".into(), "legs".into()];
    fitness.exe_timer.insert("pushups".into(), 123456789);
    let mut buffer = ByteBufferWriter::new();
    fitness.save(&mut buffer);
    let bytes = buffer.bytes();
    let _ = write!(out, "player fitness {} ", bytes.len());
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out.push('\n');
    Ok(out)
}

pub fn route(a: &[String]) -> Option<Result<String, String>> {
    Some(match a.get(1).map(String::as_str) {
        Some("newgamesave") if a.len() == 6 => {
            newgamesave(Path::new(&a[3]), Path::new(&a[4]), Path::new(&a[5]))
        }
        _ => return None,
    })
}

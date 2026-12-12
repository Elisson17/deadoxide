//! pz-dump newgamesave: bytes of the original new-game map version file.

use std::fmt::Write as _;
use std::path::Path;
use zomboid_engine::zombie::characters::iso_player::player_db;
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

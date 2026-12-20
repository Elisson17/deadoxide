//! A player row the real game wrote, loaded and saved again with its own inventory bytes, is the same row.
use std::path::Path;
use zomboid_engine::zombie::characters::iso_player::player_db;
use zomboid_engine::zombie::scripting::script_manager::ScriptManager;
use zomboid_engine::zombie::world::dictionary_data::DictionaryData;

#[test]
fn a_loaded_player_saves_back_to_the_same_bytes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let saves = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../profile/Saves253");
    let mut checked = 0;
    let modes = std::fs::read_dir(&saves).into_iter().flatten().flatten();
    for save in modes.flat_map(|m| std::fs::read_dir(m.path()).into_iter().flatten().flatten()) {
        let (dir, db) = (save.path(), save.path().join("players.db"));
        let Ok(rows) = player_db::load_local_players(&db) else {
            continue;
        };
        let scripts = ScriptManager::load(&root).expect("scripts");
        let dictionary = DictionaryData::load_from_byte_buffer(
            &std::fs::read(dir.join("WorldDictionary.bin")).expect("dictionary"),
        )
        .expect("dictionary");
        for row in rows {
            println!("{} version {}", dir.display(), row.world_version);
            if row.world_version != 253 {
                continue;
            }
            let player =
                player_db::load_saved_player(&root, &db, row.sql_id, &scripts).expect("player");
            let blob = player.loaded_inventory_blob();
            let data = player.save_with(&dictionary, Some(&blob)).expect("save");
            // the perks' experience is a HashMap over keys without a hashCode: its order changes from run to run
            let differs = |(a, b): (&u8, &u8)| a != b;
            let first = data.iter().zip(&row.data).position(differs).unwrap_or(0);
            let last = data.iter().zip(&row.data).rposition(differs).unwrap_or(0);
            let sorted = |bytes: &[u8]| {
                let mut v = bytes.to_vec();
                v.sort_unstable();
                v
            };
            assert_eq!(data.len(), row.data.len(), "{}", dir.display());
            assert!(last - first < 64, "{first}..{last} {}", dir.display());
            assert_eq!(sorted(&data), sorted(&row.data), "{}", dir.display());
            checked += 1;
        }
    }
    if checked == 0 {
        eprintln!("skipped: no save of this version in profile/Saves253 (<mode>/<save>, written by 42.23)");
    }
}

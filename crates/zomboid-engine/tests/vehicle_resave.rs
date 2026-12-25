//! Every vehicle row the real game wrote, loaded and saved again, is the same row.
use std::path::Path;
use zomboid_engine::zombie::inventory::inventory_item_factory::InventoryItemFactory;
use zomboid_engine::zombie::iso::chunk_save::WORLD_VERSION;
use zomboid_engine::zombie::radio::media::recorded_media::RecordedMedia;
use zomboid_engine::zombie::scripting::script_manager::ScriptManager;
use zomboid_engine::zombie::vehicles::vehicles_db2::SqlStore;
use zomboid_engine::zombie::world::dictionary_data::DictionaryData;

#[test]
fn a_loaded_vehicle_saves_back_to_the_same_bytes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let saves = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../profile/Saves253");
    let mut checked = 0;
    let modes = std::fs::read_dir(&saves).into_iter().flatten().flatten();
    for save in modes.flat_map(|m| std::fs::read_dir(m.path()).into_iter().flatten().flatten()) {
        let dir = save.path();
        if !dir.join("vehicles.db").exists() {
            continue;
        }
        let store = SqlStore::open(&dir.join("vehicles.db")).expect("vehicles.db");
        let scripts = ScriptManager::load(&root).expect("scripts");
        let dictionary = DictionaryData::load_from_byte_buffer(
            &std::fs::read(dir.join("WorldDictionary.bin")).expect("dictionary"),
        )
        .expect("dictionary");
        let factory =
            InventoryItemFactory::new(&dictionary, &scripts, RecordedMedia::default(), "");
        for (wx, wy) in store.chunks().expect("chunks") {
            for row in store.load_chunk(wx, wy).expect("rows") {
                if row.world_version != WORLD_VERSION {
                    continue;
                }
                let vehicle = row.load_vehicle(&factory).expect("vehicle");
                let mut not_written = Vec::new();
                let bytes = vehicle.save(&factory, &mut not_written).expect("saved");
                assert_eq!(not_written, Vec::<String>::new(), "row {}", row.id);
                assert_eq!(bytes, row.bb, "row {} of {}", row.id, dir.display());
                checked += 1;
            }
        }
    }
    println!("{checked} vehicles");
    if checked == 0 {
        eprintln!("skipped: no save of this version in profile/Saves253 (<mode>/<save>, written by 42.23)");
    }
}

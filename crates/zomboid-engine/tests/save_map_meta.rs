//! A continued game's GameWindow.save over a copy of a save the ORIGINAL wrote: what is in its `map_meta.bin` stays.
use std::path::{Path, PathBuf};
use zomboid_engine::java_nio::{read_string, ByteBuffer};
use zomboid_engine::zombie::iso::map_meta::world_lists_start;
use zomboid_engine::zombie::lua::client_boot::MenuSession;

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("folder");
    for e in std::fs::read_dir(from).expect("folder") {
        let e = e.expect("entry");
        let dest = to.join(e.file_name());
        if e.path().is_dir() {
            copy(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).expect("copy");
        }
    }
}

/// Continue the copy at `<cache>/Saves/Sandbox/T` and save it; its `map_meta.bin` afterwards.
fn resave(root: &Path, cache: &Path) -> Vec<u8> {
    std::fs::write(cache.join("latestSave.ini"), "T\nSandbox\n").expect("latestSave.ini");
    let mut s = MenuSession::boot(root, &cache.to_string_lossy(), 0, true).expect("boot");
    {
        let mut game = s.lm.statics.state.game.borrow_mut();
        game.game_mode = "Sandbox".into();
        game.game_save_world = "T".into();
    }
    s.start_loading();
    for _ in 0..4 {
        s.frame(false).expect("loading");
    }
    assert!(s.world_load.map_meta.is_some(), "map_meta.bin was read");
    let errors = s.save_game();
    assert!(errors.is_empty(), "{errors:?}");
    std::fs::read(cache.join("Saves/Sandbox/T/map_meta.bin")).expect("map_meta.bin")
}

#[test]
fn a_continued_game_keeps_the_worlds_lists() {
    let root = std::env::var_os("PZ_ROOT").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."),
        PathBuf::from,
    );
    let save = std::env::var_os("PZ_SAVE").map_or_else(
        || {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../profile/Saves/Sandbox/2026-11-28_18-31-51")
        },
        PathBuf::from,
    );
    if !root.join("media/lua").is_dir() || !save.join("map_meta.bin").is_file() {
        eprintln!("skipped: no game install or original save");
        return;
    }
    let cache = Path::new(env!("CARGO_TARGET_TMPDIR")).join("save-map-meta");
    let _ = std::fs::remove_dir_all(&cache);
    let copied = cache.join("Saves/Sandbox/T");
    copy(&save, &copied);

    // The save is of an older map, so its rooms and buildings change once, in the original too (oracle mapmetasave);
    // the ones it does not know keep what they drew.
    let old = std::fs::read(save.join("map_meta.bin")).expect("map_meta.bin");
    let (_, old_start) = world_lists_start(&old).expect("map_meta.bin");
    let original = resave(&root, &cache);
    let (_, start) = world_lists_start(&original).expect("map_meta.bin");
    assert!(original[start..] == old[old_start..], "the world's lists");
    assert!(resave(&root, &cache) == original, "a second continued game");

    // the port's own files of before 2026-12-24: empty lists and no stash block
    let mut broken = original[..start].to_vec();
    broken.extend([0; 20]);
    std::fs::write(copied.join("map_meta.bin"), broken).expect("map_meta.bin");
    let healed = resave(&root, &cache);
    assert!(healed[..start] == original[..start], "rooms and buildings");
    let mut lists = ByteBuffer::wrap(&healed[start..]);
    for list in ["safehouses", "non-PvP zones", "factions", "zones"] {
        assert_eq!(lists.get_int().expect(list), 0, "{list}");
    }
    // StashSystem.init: one possible stash per entry of the Lua's StashDescriptions
    let possible = lists.get_int().expect("possibleStashes");
    assert!(possible > 0);
    for _ in 0..possible {
        assert!(!read_string(&mut lists).expect("stashName").is_empty());
        lists.get_long().expect("buildingX, buildingY");
    }
    for list in ["buildingsToDo", "alreadyReadMap", "uniqueRDSSpawned"] {
        assert_eq!(lists.get_int().expect(list), 0, "{list}");
    }
    assert_eq!(lists.remaining(), 0);
    let _ = std::fs::remove_dir_all(&cache);
}

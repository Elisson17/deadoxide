//! MenuSession's MainScreenState over the player's install: enter, update and exit through the GameStateMachine.
use std::path::Path;
use zomboid_engine::zombie::lua::client_boot::{MenuSession, MenuState};

#[test]
fn main_screen_enters_updates_and_exits_through_the_machine() {
    // the game folder as tools/oracle.sh finds it: PZ_ROOT, else the parent of the repo
    let root = std::env::var_os("PZ_ROOT").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."),
        std::path::PathBuf::from,
    );
    if !root.join("media/lua").is_dir() {
        eprintln!("skipped: no game install above the repo");
        return;
    }
    let cache = std::env::temp_dir().join(format!("pz-menu-session-{}", std::process::id()));
    std::fs::create_dir_all(&cache).expect("cache dir");
    let mut s = MenuSession::boot(&root, &cache.to_string_lossy(), 0, true).expect("boot");
    s.states.states = vec![MenuState::MainScreen];
    s.states.loop_to_state = 0;
    s.frame(false).expect("enter and update");
    let logo = s.main_screen_state.logo.expect("PZ_Logo element");
    assert!(s.main_screen_state.elements[logo].tex_width > 0);
    // enter sets 100, the frame's update counts one down
    assert_eq!(s.main_screen_state.restart_debounce_click_timer, 99);

    s.states.force_next_state(Some(MenuState::TermsOfService));
    s.frame(false).expect("exit");
    assert_eq!(s.main_screen_state.fade_alpha, 1.0);
    assert!(s.main_screen_state.video_tex.is_none());
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn start_loading_reaches_the_loading_screen_and_waits_for_the_click() {
    let root = std::env::var_os("PZ_ROOT").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."),
        std::path::PathBuf::from,
    );
    if !root.join("media/lua").is_dir() {
        eprintln!("skipped: no game install above the repo");
        return;
    }
    let cache = std::env::temp_dir().join(format!("pz-loading-session-{}", std::process::id()));
    std::fs::create_dir_all(&cache).expect("cache dir");
    let mut s = MenuSession::boot(&root, &cache.to_string_lossy(), 0, true).expect("boot");
    s.start_loading();
    for _ in 0..4 {
        s.frame(false).expect("queue, then loading");
    }
    assert_eq!(s.states.current, Some(MenuState::GameLoading));
    assert!(!s.loading.game.unexpected_error);
    // the loading thread ran to its end over the stubs
    assert!(s.loading.game.done && s.loading.game.player_created);
    assert!(s.loading.not_ported.contains("iso.IsoWorld.init"));
    // the loading screen queues the black quad and text
    assert!(s.sprites().num_sprites > 1);

    // a new game: click to skip comes after the 33 seconds of intro, 1/60 s a frame
    for _ in 0..2100 {
        s.frame(false).expect("intro");
    }
    assert!(s.loading.game.showed_click_to_skip);
    assert!(!s.loading.not_ported.contains("gameStates.IngameState"));
    s.mouse(0, 0, [true, false, false, false, false, false, false, false], 100);
    s.frame(false).expect("click");
    assert!(s.loading.not_ported.contains("gameStates.IngameState"));
    assert_eq!(s.states.current, Some(MenuState::GameLoading));
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn clicking_continue_reaches_the_loading_screen() {
    let root = std::env::var_os("PZ_ROOT").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."),
        std::path::PathBuf::from,
    );
    if !root.join("media/lua").is_dir() {
        eprintln!("skipped: no game install above the repo");
        return;
    }
    // a save the menu offers as the latest one: world version 249, no mods, its player alive
    let cache = std::env::temp_dir().join(format!("pz-continue-session-{}", std::process::id()));
    let save = cache.join("Saves/Sandbox/T");
    std::fs::create_dir_all(&save).expect("save dir");
    let mut map_ver = 249i32.to_be_bytes().to_vec();
    map_ver.extend(13i32.to_be_bytes());
    map_ver.extend("Muldraugh, KY".encode_utf16().flat_map(u16::to_be_bytes));
    std::fs::write(save.join("map_ver.bin"), map_ver).expect("map_ver.bin");
    std::fs::write(save.join("mods.txt"), "VERSION = 1,\nmods\n{\n}\n").expect("mods.txt");
    rusqlite::Connection::open(save.join("players.db"))
        .and_then(|db| {
            db.execute_batch(
                "CREATE TABLE localPlayers(id INTEGER PRIMARY KEY, name TEXT, isDead BOOLEAN);
                 INSERT INTO localPlayers VALUES(1, 'Bob', 0)",
            )
        })
        .expect("players.db");
    std::fs::write(cache.join("latestSave.ini"), "T\nSandbox\n").expect("latestSave.ini");

    let mut s = MenuSession::boot(&root, &cache.to_string_lossy(), 0, true).expect("boot");
    s.states.states = vec![MenuState::MainScreen];
    s.states.loop_to_state = 0;
    // the menu ignores clicks until its `delay` has run out
    for i in 0..60 {
        s.mouse(0, 0, [false; 8], i * 100);
        s.frame(true).expect("menu");
    }
    // where the Lua put the "Continue" label, handed out through an error message
    let label = s
        .run_lua(
            "local o = MainScreen.instance.latestSaveOption assert(o:isReallyVisible()) \
             error('@' .. math.floor(o:getAbsoluteX() + o:getWidth() / 2) .. ' ' \
             .. math.floor(o:getAbsoluteY() + o:getHeight() / 2) .. '@')",
        )
        .expect_err("the position");
    let mut at = label.split('@').nth(1).expect("position").split(' ');
    let mut next = || -> i32 { at.next().and_then(|v| v.parse().ok()).expect("number") };
    let (x, y) = (next(), next());

    let down = [true, false, false, false, false, false, false, false];
    for (i, buttons) in [[false; 8], [false; 8], down, [false; 8]].into_iter().enumerate() {
        s.mouse(x, y, buttons, 6000 + 100 * i as i64);
        s.frame(true).expect("click");
    }
    for _ in 0..4 {
        s.frame(false).expect("queue, then loading");
    }
    assert_eq!(s.states.current, Some(MenuState::GameLoading));
    assert!(!s.loading.game.unexpected_error);
    let _ = std::fs::remove_dir_all(&cache);
}

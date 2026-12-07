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

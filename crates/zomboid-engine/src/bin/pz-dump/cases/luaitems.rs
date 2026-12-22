//! pz-dump luaitems: the Lua script LuaItemsProbe.java ran on a loaded player's items, run here in a client session that
//! continued the save the probe wrote. luasprites (LuaSpritesProbe.java) runs its script the same way.

use std::path::Path;
use zomboid_engine::se::krka::kahlua::j2se::kahlua_table_impl::KahluaTableImpl;
use zomboid_engine::se::krka::kahlua::vm::object::Object;
use zomboid_engine::zombie::lua::client_boot::MenuSession;

/// `emit` keeps its lines in a table: the script is the same text on both sides.
const EMIT: &str = "luaitemsOut = {} function emit(s) table.insert(luaitemsOut, s) end";

/// Copies what the probe did not write into its save folder: a folder's files, and those of its folders.
fn copy_missing(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let dest = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_missing(&e.path(), &dest)?;
        } else if !dest.exists() {
            std::fs::copy(e.path(), dest)?;
        }
    }
    Ok(())
}

fn luaitems(root: &Path, scratch: &str, save: &Path, script: &Path) -> Result<String, String> {
    let io = |e: std::io::Error| e.to_string();
    let cache = Path::new(scratch);
    copy_missing(save, &cache.join("Saves/Sandbox/saved-player")).map_err(io)?;
    std::fs::write(cache.join("latestSave.ini"), "saved-player\nSandbox\n").map_err(io)?;
    let script = std::fs::read_to_string(script).map_err(io)?;
    let mut s = MenuSession::boot(root, scratch, 0, true)?;
    {
        let mut game = s.lm.statics.state.game.borrow_mut();
        game.game_mode = "Sandbox".into();
        game.game_save_world = "saved-player".into();
    }
    s.start_loading();
    for _ in 0..4 {
        s.frame(false)?;
    }
    if s.loading.game.unexpected_error {
        return Err("the save did not load".into());
    }
    if s.world_load.player0.is_none() {
        return Err(format!("the player did not load: {:?}", s.world_load.logged));
    }
    s.run_lua(EMIT)?;
    let result = s.run_lua(&script);
    let table = KahluaTableImpl::rawget(&s.lm.env, &Object::str("luaitemsOut"));
    let Ok(Object::Table(t)) = table else {
        return Err("no output table".into());
    };
    let mut out = String::new();
    let mut i = 1.0;
    while let Ok(o @ Object::String(_)) = KahluaTableImpl::rawget(&t, &Object::Number(i)) {
        out.push_str(&o.java_to_string());
        out.push('\n');
        i += 1.0;
    }
    if let Err(e) = result {
        out.push_str(&format!("ERROR {e}\n"));
    }
    Ok(out)
}

pub fn route(a: &[String]) -> Option<Result<String, String>> {
    match a {
        [_, case, root, scratch, save, script]
            if matches!(
                case.as_str(),
                "luaitems" | "luasprites" | "luadoors" | "luabody"
            ) =>
        {
            Some(luaitems(
                Path::new(root),
                scratch,
                Path::new(save),
                Path::new(script),
            ))
        }
        _ => None,
    }
}

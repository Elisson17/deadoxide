//! zombie.world.logger.WorldDictionaryLogger and zombie.world.logger.Log: the `WorldDictionaryLog.lua` a world's first
//! `WorldDictionary.init` appends to its save folder.
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

use super::dictionary_data::DictionaryData;

/// WorldDictionary.init's separator comment, the first log line.
const SEPARATOR: &str = "-------------------------------------------------------";

/// zombie.world.logger.WorldDictionaryLogger.saveLog for a new world: `log = log or {}; table.insert(log, { ... })`
/// with the entries `WorldDictionary.init` logs while it registers a fresh dictionary, in the order it logs them:
/// the separator and time comments, the Info record (`worldVersion` 253 as the original passes), then
/// `Log.RegisterItem` for every item and then every entity (ids ascend in registration order: the load lists are
/// parsed in iteration order and ids are handed out sequentially), `Log.RegisterObject`, `Log.RegisterString` and
/// `Log.RegisterScript`. `time` is `yyyy/MM/dd HH:mm:ss`; `save_world` is `Core.gameSaveWorld`.
/// Only a fresh dictionary is covered: a loaded one also logs reinstated, obsolete, removed and changed entries.
pub fn new_world_log_text(time: &str, save_world: &str, data: &DictionaryData) -> String {
    let eol = crate::java::line_separator();
    let mut out = String::new();
    let _ = write!(out, "log = log or {{}};{eol}table.insert(log, {{{eol}");
    let _ = write!(out, "\t-- {SEPARATOR}{eol}\t-- Time: {time}{eol}");
    let mut mods: Vec<&str> = Vec::new();
    for info in data.items.values().chain(data.entities.values()) {
        if !mods.contains(&info.mod_id.as_str()) {
            mods.push(&info.mod_id);
        }
    }
    let _ = write!(out, "\t{{{eol}\t\ttype = \"info\",{eol}");
    let _ = write!(
        out,
        "\t\ttimeStamp = \"{time}\",{eol}\t\tsaveWorld = \"{save_world}\",{eol}"
    );
    let _ = write!(
        out,
        "\t\tworldVersion = 253,{eol}\t\thasErrored = false,{eol}\t\titemMods = {{{eol}"
    );
    for m in &mods {
        let _ = write!(out, "\t\t\t\"{m}\",{eol}");
    }
    let _ = write!(out, "\t\t}},{eol}\t}},{eol}");
    for (tag, map) in [("item", &data.items), ("entity", &data.entities)] {
        for info in map.values() {
            let _ = write!(
                out,
                "\t{{ type = \"reg_{tag}\", fulltype = \"{}\", registeryID = {}, existsVanilla = {}, isModded = {}, modID = \"{}\", obsolete = {}, removed = {}, isLoaded = true }}{eol}",
                info.full_type, info.registry_id, info.exists_as_vanilla, info.is_modded, info.mod_id, info.obsolete, info.removed
            );
        }
    }
    for (id, name) in &data.object_names {
        let _ = write!(
            out,
            "\t{{ type = \"reg_obj\", id = {id}, obj = \"{name}\" }}{eol}"
        );
    }
    for r in &data.string_registers {
        for info in r.by_id.values() {
            let _ = write!(
                out,
                "\t{{ type = \"reg_str\", register = {}, id = {}, value = \"{}\" }}{eol}",
                r.name, info.registry_id, info.string
            );
        }
    }
    for r in &data.script_registers {
        for info in r.by_id.values() {
            let _ = write!(
                out,
                "\t{{ type = \"reg_script\", name = \"{}\", registeryID = {}, version = {}, isLoaded = {} }}{eol}",
                info.name, info.registry_id, info.version, info.is_loaded
            );
        }
    }
    let _ = write!(out, "}};{eol}");
    out
}

/// zombie.world.logger.WorldDictionaryLogger.saveLog: `new FileWriter(f, true)`, so the text is appended.
pub fn append_log(path: &Path, text: &str) -> Result<(), String> {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(text.as_bytes()).map_err(|e| e.to_string())
}

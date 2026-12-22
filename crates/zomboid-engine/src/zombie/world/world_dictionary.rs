//! zombie.world.WorldDictionary: initialization and save of a new world's registry.

use std::path::Path;

use super::dictionary_data::DictionaryData;
use super::version_hash::VersionHash;
use super::world_dictionary_logger;
use crate::zombie::erosion::erosion_regions::ErosionRegions;
use crate::zombie::erosion::season::erosion_ice_queen::ErosionIceQueen;
use crate::zombie::iso::sprite::iso_sprite_manager::IsoSpriteManager;
use crate::zombie::scripting::script_manager::ScriptManager;

/// zombie.world.WorldDictionary.collectObjectNames: visit ErosionRegions.regions and each
/// category's `getObjectNames` in region and category order, retaining the first occurrence.
pub fn collect_erosion_object_names() -> Vec<String> {
    let mut sprites = IsoSpriteManager::new();
    let mut ice_queen = ErosionIceQueen::default();
    let mut erosion = ErosionRegions::default();
    erosion.init(&mut sprites, &mut ice_queen);
    let mut names = Vec::new();
    for region in &erosion.regions {
        for category in &region.categories {
            for name in category.object_names() {
                if !names.iter().any(|known| known == name) {
                    names.push(name.to_string());
                }
            }
        }
    }
    names
}

/// zombie.world.WorldDictionary.init up to `data.parseObjectNameLoadList`: parse the vanilla item and entity load lists
/// gathered by ScriptManager.Load, then ErosionRegions' object names.
fn register_items_entities_objects(scripts: &ScriptManager) -> Result<DictionaryData, String> {
    let mut data = DictionaryData::new_empty();
    register_items_entities_objects_in(&mut data, scripts)?;
    Ok(data)
}

fn register_items_entities_objects_in(
    data: &mut DictionaryData,
    scripts: &ScriptManager,
) -> Result<(), String> {
    register_vanilla_items(data, scripts)?;
    data.register_entity_load_list(&scripts.entity_parse_order)?;
    data.register_object_name_load_list(&collect_erosion_object_names());
    Ok(())
}

/// StringDictionary.parseRegisters, then ScriptsDictionary.parseRegisters
fn parse_registers(data: &mut DictionaryData, scripts: &ScriptManager) -> Result<(), String> {
    data.register_string_load_list("Generic", &[])?;
    let (sprite_configs, overlay_configs) = script_register_lists(scripts);
    data.register_script_load_list("SpriteConfigs", &sprite_configs)?;
    data.register_script_load_list("SpriteOverlayConfigs", &overlay_configs)
}

/// zombie.world.WorldDictionary.init over a save that has its `WorldDictionary.bin`: loaded, then every list parsed
/// again. The loaded scripts registering nothing new leaves the files as they are (the original writes the same bytes,
/// and logs nothing: `Log.Info` and the comments do not count as changes). `false` when the scripts differ from the
/// dictionary's: writing it back, with its log of new and obsolete entries, is NOT PORTED.
pub fn init_saved(saved: &[u8], scripts: &ScriptManager) -> Result<(DictionaryData, bool), String> {
    let mut data = DictionaryData::load_from_byte_buffer(saved)?;
    let before = data.save_to_byte_buffer()?;
    register_items_entities_objects_in(&mut data, scripts)?;
    parse_registers(&mut data, scripts)?;
    let same = data.save_to_byte_buffer()? == before;
    Ok((data, same))
}

fn write_bin(save_dir: &Path, data: &DictionaryData) -> Result<(), String> {
    std::fs::create_dir_all(save_dir).map_err(|e| e.to_string())?;
    let temp = save_dir.join("WorldDictionary.tmp");
    std::fs::write(&temp, data.save_to_byte_buffer()?).map_err(|e| e.to_string())?;
    std::fs::copy(&temp, save_dir.join("WorldDictionary.bin")).map_err(|e| e.to_string())?;
    std::fs::remove_file(&temp).map_err(|e| e.to_string())
}

/// zombie.world.WorldDictionary.init without the StringDictionary and ScriptsDictionary registers: the item and entity
/// load lists and ErosionRegions' object names, saved as `WorldDictionary.bin`. The dictionaryscripts oracle's
/// partial (115,385-byte) measurement; `init_new_game` is the whole init.
pub fn init_new_game_scripts(
    save_dir: &Path,
    scripts: &ScriptManager,
) -> Result<DictionaryData, String> {
    let data = register_items_entities_objects(scripts)?;
    write_bin(save_dir, &data)?;
    Ok(data)
}

/// A script register's entries: (full type, version hash).
type ScriptVersions = Vec<(String, i64)>;

/// zombie.scripting.entity.components.spriteconfig.SpriteConfigScript.OnScriptsLoaded and SpriteOverlayConfigScript.
/// OnScriptsLoaded (`ScriptsDictionary.registerScript`) for every loaded entity script in `getAllGameEntities` order,
/// then `ScriptRegister.getVersionHash` of each: (SpriteConfigs, SpriteOverlayConfigs) as (full type, version).
fn script_register_lists(scripts: &ScriptManager) -> (ScriptVersions, ScriptVersions) {
    let mut sprite_configs = Vec::new();
    let mut overlay_configs = Vec::new();
    for entity in &scripts.entities {
        let full_type = format!("{}.{}", entity.module, entity.name);
        if let Some(config) = &entity.sprite_config {
            let mut hash = VersionHash::default();
            config.get_version(&entity.name, &mut hash);
            sprite_configs.push((full_type.clone(), hash.get_hash()));
        }
        if let Some(config) = &entity.sprite_overlay_config {
            let mut hash = VersionHash::default();
            config.get_version(&entity.name, &mut hash);
            overlay_configs.push((full_type, hash.get_hash()));
        }
    }
    (sprite_configs, overlay_configs)
}

/// zombie.world.WorldDictionary.init for a new world: the item and entity load lists, ErosionRegions' object names,
/// `StringDictionary.parseRegisters` and `ScriptsDictionary.parseRegisters`, then `data.saveAsText`
/// (`WorldDictionaryReadable.lua`), `data.save` (`WorldDictionary.bin`) and `WorldDictionaryLogger.saveLog`
/// (`WorldDictionaryLog.lua`, appended). `save_world` is `Core.gameSaveWorld` and `time` the `yyyy/MM/dd HH:mm:ss` the
/// original reads from the wall clock (a parameter: the simulation core has no clock).
/// PLACEHOLDER: the `Generic` string register is filled by XuiManager.GetAllLayouts and FluidFilterScript, neither of
/// which is ported; the original's own full init, run over the installed scripts, leaves it empty (measured by the
/// dictionaryscripts oracle). The `ContextMenuConfigs` register is empty there too, as no script registers into it.
pub fn init_new_game(
    save_dir: &Path,
    scripts: &ScriptManager,
    save_world: &str,
    time: &str,
) -> Result<DictionaryData, String> {
    // the world's load made it already (IsoWorld.init) and the save's first write asks for it again
    if let Ok(saved) = std::fs::read(save_dir.join("WorldDictionary.bin")) {
        if let (data, true) = init_saved(&saved, scripts)? {
            return Ok(data);
        }
    }
    let mut data = register_items_entities_objects(scripts)?;
    parse_registers(&mut data, scripts)?;
    std::fs::create_dir_all(save_dir).map_err(|e| e.to_string())?;
    std::fs::write(
        save_dir.join("WorldDictionaryReadable.lua"),
        data.save_as_text(),
    )
    .map_err(|e| e.to_string())?;
    write_bin(save_dir, &data)?;
    world_dictionary_logger::append_log(
        &save_dir.join("WorldDictionaryLog.lua"),
        &world_dictionary_logger::new_world_log_text(time, save_world, &data),
    )?;
    Ok(data)
}

/// zombie.world.WorldDictionary.init: initialize a new dictionary with empty script, object-name and XUI load lists,
/// then use DictionaryData.save's temporary-file, copy and delete sequence. This entry point covers the headless
/// empty-input probe only; the installed script and erosion lists are handled by `init_new_game_scripts`.
pub fn init_new_game_empty(save_dir: &Path) -> Result<DictionaryData, String> {
    std::fs::create_dir_all(save_dir).map_err(|e| e.to_string())?;
    let data = DictionaryData::new_empty();
    std::fs::write(
        save_dir.join("WorldDictionaryReadable.lua"),
        empty_readable_text(),
    )
    .map_err(|e| e.to_string())?;
    let bytes = data.save_to_byte_buffer()?;
    let temp = save_dir.join("WorldDictionary.tmp");
    let final_path = save_dir.join("WorldDictionary.bin");
    std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    std::fs::copy(&temp, &final_path).map_err(|e| e.to_string())?;
    std::fs::remove_file(&temp).map_err(|e| e.to_string())?;
    Ok(data)
}

/// zombie.world.DictionaryData.saveAsText with empty maps, followed by StringDictionary.saveAsText and
/// ScriptsDictionary.saveAsText with their empty registers.
fn empty_readable_text() -> String {
    let eol = crate::java::line_separator();
    [
        "--[[ ---- ITEMS ---- --]]",
        "items = {",
        "}",
        "",
        "--[[ ---- ENTITIES ---- --]]",
        "entities = {",
        "}",
        "",
        "--[[ ---- OBJECTS ---- --]]",
        "objects = {",
        "}",
        "",
        "--[[ ---- SPRITES ---- --]]",
        "sprites = {",
        "}",
        "",
        "--[[ ---- STRINGS ---- --]]",
        "strings = {",
        "\tGeneric = {",
        "\t},",
        "}",
        "",
        "}",
        "--[[ ---- SCRIPTS ---- --]]",
        "scripts = {",
        "\tSpriteConfigs = {",
        "\t},",
        "\tSpriteOverlayConfigs = {",
        "\t},",
        "\tContextMenuConfigs = {",
        "\t},",
        "}",
        "",
    ]
    .join(eol)
}

/// zombie.world.WorldDictionary.init: reconcile vanilla scripts with the saved registry before loading chunks.
pub fn register_vanilla_items(
    data: &mut DictionaryData,
    scripts: &ScriptManager,
) -> Result<(), String> {
    let item_by_name: std::collections::HashSet<_> =
        scripts.items.iter().map(|item| item.full_name()).collect();
    let entries: Vec<_> = scripts
        .item_parse_order
        .iter()
        .filter(|name| item_by_name.contains(*name))
        .map(|name| (name.as_str(), "pz-vanilla", false))
        .collect();
    data.register_item_load_list(&entries)
}

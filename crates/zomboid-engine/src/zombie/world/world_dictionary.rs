//! zombie.world.WorldDictionary: initialization and save of a new world's registry.

use std::path::Path;

use super::dictionary_data::DictionaryData;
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

/// zombie.world.WorldDictionary.init: parse the vanilla item and entity load lists gathered by
/// ScriptManager.Load, then ErosionRegions' object names, and save the registry used by chunk and item writers.
/// StringDictionary and ScriptsDictionary registrations remain PLACEHOLDER until their script callbacks are ported.
pub fn init_new_game_scripts(
    save_dir: &Path,
    scripts: &ScriptManager,
) -> Result<DictionaryData, String> {
    let item_by_name: std::collections::HashSet<_> =
        scripts.items.iter().map(|item| item.full_name()).collect();
    let entries: Vec<_> = scripts
        .item_parse_order
        .iter()
        .filter(|name| item_by_name.contains(*name))
        .map(|name| (name.as_str(), "pz-vanilla", false))
        .collect();
    let mut data = DictionaryData::new_empty();
    data.register_item_load_list(&entries)?;
    data.register_entity_load_list(&scripts.entity_parse_order)?;
    data.register_object_name_load_list(&collect_erosion_object_names());
    std::fs::create_dir_all(save_dir).map_err(|e| e.to_string())?;
    let temp = save_dir.join("WorldDictionary.tmp");
    std::fs::write(&temp, data.save_to_byte_buffer()?).map_err(|e| e.to_string())?;
    std::fs::copy(&temp, save_dir.join("WorldDictionary.bin")).map_err(|e| e.to_string())?;
    std::fs::remove_file(&temp).map_err(|e| e.to_string())?;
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

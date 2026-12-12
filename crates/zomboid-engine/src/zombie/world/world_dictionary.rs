//! zombie.world.WorldDictionary: initialization and save of a new world's registry.

use std::path::Path;

use super::dictionary_data::DictionaryData;

/// zombie.world.WorldDictionary.init: initialize a new dictionary with empty script, object-name and XUI load lists,
/// then use DictionaryData.save's temporary-file, copy and delete sequence. This entry point covers the headless
/// empty-input probe only; gathering a real game's script and erosion lists is still PLACEHOLDER.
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

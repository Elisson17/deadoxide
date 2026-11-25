//! zombie.inventory.InventoryItemFactory: creating an item from its WorldDictionary id and item script, as save
//! loading needs it (`CreateItem(short)`), with the recorded-media table items refer to.
use std::collections::{HashMap, HashSet};

use super::inventory_item::{ItemFactory, ItemTemplate, ItemType};
use crate::java;
use crate::zombie::game_window::ClientStartup;
use crate::zombie::radio::media::recorded_media::RecordedMedia;
use crate::zombie::scripting::item::Value;
use crate::zombie::scripting::script_manager::ScriptManager;
use crate::zombie::world::dictionary_data::DictionaryData;

/// zombie.inventory.InventoryItemFactory.getItem(itemType, true): the item script for `item_type`, or for the type
/// without a trailing `Empty` when that script has a Durability or FluidContainer component. The index of the item
/// in ScriptManager's items.
pub fn get_item(startup: &ClientStartup, item_type: &str) -> Option<usize> {
    let mut script_item = startup.find_item(item_type);
    if script_item.is_none() && item_type.ends_with("Empty") {
        let item_type = &item_type[..item_type.len() - 5];
        script_item = startup.find_item(item_type);
        if let Some(i) = script_item {
            let item = startup.item(i)?;
            if item.contains_component("Durability") {
                // DebugType.Entity.debugln("Durability Component: " + itemType)
            } else if !item.contains_component("FluidContainer") {
                script_item = None;
            }
        }
    }
    script_item
}

/// An item `create_item` made: its script (index in ScriptManager's items), full type and `id`.
#[derive(Clone, Debug, PartialEq)]
pub struct CreatedItem {
    pub script: usize,
    pub full_type: String,
    pub item_type: ItemType,
    pub id: i32,
}

/// zombie.inventory.InventoryItemFactory.CreateItem(String) in a client's startup (`createItemInternal(type, 1.0F,
/// true, true)`): the script (`get_item`; none: logged, null), `Item.InstanceItem(null, true)`, then `item.id =
/// Rand.Next(2146250223) + 1233423`. InstanceItem's only draw for these classes is `OutfitRNG.setSeed(Rand.Next(
/// Integer.MAX_VALUE))` around `synchWithVisual` (measured: BareHands and BaseballBat draw exactly these two), which
/// saves OutfitRNG's `getSeed()` before and `setSeed`s it again after: so OutfitRNG leaves every item creation
/// re-seeded from its own state (zero the first time), whatever synchWithVisual drew. Only
/// `Normal` and `Weapon` scripts without components or `OnCreate` are ported (the others' constructors, palettes,
/// fluid containers or Lua draw more), and `Moveables.*` types; the rest is an `Err`. `ItemConfigurator
/// .ConfigureItemOnCreate` is assumed to draw nothing (UNKNOWN beyond the two measured items); the poisonous berry
/// and mushroom checks compare with Core's null and change nothing; `initialiseItem` does not run (not the game
/// thread).
pub fn create_item<R: crate::java::JavaRandom>(
    startup: &ClientStartup,
    rand: &mut crate::zombie::core::random::rand_abstract::RandAbstract<R>,
    outfit_rng: &mut crate::zombie::core::skinnedmodel::population::outfit_rng::OutfitRng,
    item_type: &str,
) -> Result<Option<CreatedItem>, String> {
    if item_type.starts_with("Moveables.") && !item_type.eq_ignore_ascii_case("Moveables.Moveable")
    {
        return Err(format!(
            "not ported: InventoryItemFactory.CreateItem of a moveable ({item_type})"
        ));
    }
    let Some(script) = get_item(startup, item_type) else {
        return Ok(None);
    };
    let item = startup.item(script).ok_or("no item script")?;
    let class = crate::zombie::inventory::item_picker_roll::script_item_type(item)?;
    if !matches!(class, ItemType::Normal | ItemType::Weapon)
        || item.has_components()
        || crate::zombie::inventory::item_picker_roll::script_str(item, "luaCreate").is_some()
    {
        return Err(format!(
            "not ported: InventoryItemFactory.CreateItem of {} ({class:?})",
            item.full_name()
        ));
    }
    let seed = outfit_rng.get_seed();
    outfit_rng.set_seed(i64::from(rand.next(i32::MAX)));
    // synchWithVisual: whatever it draws is undone by the restore
    outfit_rng.set_seed(seed);
    let id = rand.next(2_146_250_223).wrapping_add(1_233_423);
    Ok(Some(CreatedItem {
        script,
        full_type: item.full_name(),
        item_type: class,
        id,
    }))
}

/// What item creation reads from an item script.
#[derive(Clone, Debug, PartialEq)]
struct ScriptInfo {
    obsolete: bool,
    /// `None`: no base-game `ItemType` (Item.InstanceItem would create nothing).
    item_type: Option<ItemType>,
    condition_max: i32,
    hunger_change: f32,
}

/// zombie.inventory.InventoryItemFactory over a save's dictionary and the loaded item scripts.
pub struct InventoryItemFactory<'a> {
    dictionary: &'a DictionaryData,
    scripts: HashMap<String, ScriptInfo>,
    recorded_media: RecordedMedia,
    /// Ids the Lua `OnInitRecordedMedia` handler registers (`RecMedia["<id>"]` keys of recorded_media.lua).
    media_ids: HashSet<String>,
}

impl<'a> InventoryItemFactory<'a> {
    /// `recorded_media_lua` is media/lua/shared/RecordedMedia/recorded_media.lua; its `RecMedia["<id>"] = {` lines
    /// are the ids ISRecordedMedia.init registers (the Lua is not run).
    pub fn new(
        dictionary: &'a DictionaryData,
        scripts: &ScriptManager,
        recorded_media: RecordedMedia,
        recorded_media_lua: &str,
    ) -> Self {
        let scripts = scripts
            .items
            .iter()
            .map(|i| {
                let item_type = i
                    .unported
                    .iter()
                    .rev()
                    .find(|(k, _)| k == "itemtype")
                    .and_then(|(_, v)| ItemType::from_script(java::trim(v)));
                let condition_max = match i.get("conditionMax") {
                    Some(Value::I32(v)) => *v,
                    _ => 10,
                };
                let hunger_change = match i.get("hungerChange") {
                    Some(Value::F32(v)) => *v,
                    _ => 0.0,
                };
                (
                    i.full_name(),
                    ScriptInfo {
                        obsolete: matches!(i.get("obsolete"), Some(Value::Bool(true))),
                        item_type,
                        condition_max,
                        hunger_change,
                    },
                )
            })
            .collect();
        let media_ids = recorded_media_lua
            .lines()
            .filter_map(|l| {
                l.strip_prefix("RecMedia[\"")?
                    .split('"')
                    .next()
                    .map(str::to_string)
            })
            .collect();
        InventoryItemFactory {
            dictionary,
            scripts,
            recorded_media,
            media_ids,
        }
    }
}

impl ItemFactory for InventoryItemFactory<'_> {
    /// zombie.inventory.InventoryItemFactory.CreateItem (short): a valid dictionary entry whose script exists
    /// (`Moveables.*` types use the `Moveables.Moveable` script).
    fn create_item(&self, registry_id: i16) -> Option<ItemTemplate> {
        let info = self.dictionary.items.get(&registry_id)?;
        if info.obsolete || info.removed {
            return None;
        }
        let script = if info.full_type.starts_with("Moveables.") {
            "Moveables.Moveable"
        } else {
            info.full_type.as_str()
        };
        let si = self.scripts.get(script)?;
        let item_type = si.item_type?;
        Some(ItemTemplate {
            full_type: info.full_type.clone(),
            item_type,
            condition_max: si.condition_max,
            // Item.InstanceItem: food.setBaseHunger(this.hungerChange / 100.0F)
            base_hunger: if item_type == ItemType::Food {
                si.hunger_change / 100.0
            } else {
                0.0
            },
        })
    }

    fn is_obsolete(&self, full_type: &str) -> bool {
        self.scripts.get(full_type).is_some_and(|s| s.obsolete)
    }

    fn media_data_from_index(&self, index: i16) -> Option<String> {
        self.recorded_media
            .get_media_data_from_index(index, &|id| self.media_ids.contains(id))
            .map(str::to_string)
    }
}

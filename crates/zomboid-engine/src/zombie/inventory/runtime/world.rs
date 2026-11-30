//! What item and container operations read from the rest of the game, and the arenas that hold them.
use std::collections::HashMap;

use super::container::Container;
use super::fluid::FluidContainer;
use super::item::{ItemId, Kind, LiveItem, ToolHead};
use crate::java::Random;
use crate::zombie::core::random::rand_abstract::RandAbstract;
use crate::zombie::game_time::GameTime;
use crate::zombie::inventory::inventory_item::ItemType;
use crate::zombie::inventory::item_picker_roll::{
    script_actual_weight, script_complex, script_float, script_item_type, script_str, unported,
};
use crate::zombie::sandbox_options::SandboxOptions;
use crate::zombie::scripting::item::{Item, Value};
use crate::zombie::scripting::script_manager::{BucketIndex, ScriptManager};

/// The only component-bearing weapon admitted here is the original Hammer
/// with implicit HeadCondition attributes. Explicit component blocks and
/// unrelated attributes still require their own runtime implementation.
fn window_tool_head(script: &Item) -> Result<Option<ToolHead>, String> {
    if !script.has_components() { return Ok(None); }
    if script.full_name() != "Base.Hammer" || !script.components.is_empty() {
        return Err(unported(format!("window tool components ({})", script.full_name())));
    }
    let mut condition = None;
    let mut max = None;
    let mut times_repaired = 0;
    for (key, value) in script.attribute_params() {
        let n = crate::java::parse_int(crate::java::trim(value)).unwrap_or(if key == "timesheadrepaired" {0} else {10}).clamp(0, 1000);
        match key {
            "headcondition" => { condition = Some(n); times_repaired = 0; }
            "headconditionmax" => max = Some(n),
            "timesheadrepaired" => times_repaired = n,
            _ => return Err(unported(format!("window tool attribute {key}"))),
        }
    }
    let condition = condition.ok_or_else(|| unported("hammer without HeadCondition"))?;
    let max = max.unwrap_or_else(|| crate::zombie::inventory::item_picker_roll::script_int(script, "conditionMax"));
    Ok(Some(ToolHead { condition, max, times_repaired }))
}

/// `ScriptManager.instance`'s items with the lookups `ScriptManager.FindItem`/`getItem` use.
pub struct Scripts<'a> {
    pub manager: &'a ScriptManager,
    index: BucketIndex,
    by_full: HashMap<String, usize>,
    /// `WorldDictionary.getItemRegistryID` of every item script of a new world: `DictionaryData.parseInfoLoadList`
    /// numbers the items from 0 in the iteration order of `itemLoadListMain`, a `HashMap<String, ItemInfo>` that
    /// `InitLoadPP` filled in the order the scripts were first met (`ScriptManager.item_parse_order`). `InitLoadPP`
    /// runs before the script is loaded, so `obsolete` is not known then: no vanilla script has `Obsolete` (UNKNOWN
    /// for a script that has).
    registry: HashMap<String, i16>,
    /// `WorldDictionary.getItemTypeFromID`
    registry_types: HashMap<i16, String>,
}

impl<'a> Scripts<'a> {
    pub fn new(manager: &'a ScriptManager) -> Self {
        let keys: Vec<&str> = manager
            .item_parse_order
            .iter()
            .map(String::as_str)
            .collect();
        let mut registry = HashMap::new();
        let mut registry_types = HashMap::new();
        for (next, i) in crate::java::hash_map_order(&keys).into_iter().enumerate() {
            registry.insert(keys[i].to_string(), next as i16);
            registry_types.insert(next as i16, keys[i].to_string());
        }
        Scripts {
            manager,
            index: manager.item_index(),
            by_full: (manager.items.iter().enumerate())
                .map(|(i, item)| (item.full_name(), i))
                .collect(),
            registry,
            registry_types,
        }
    }

    /// zombie.world.WorldDictionary.getItemRegistryID/getItemTypeFromID: use
    /// the loaded world's IDs rather than renumbering the scripts as a new world.
    pub fn from_dictionary(manager: &'a ScriptManager, dictionary: &crate::zombie::world::dictionary_data::DictionaryData) -> Self {
        let mut scripts = Self::new(manager);
        scripts.registry = dictionary.item_types.clone();
        scripts.registry_types = dictionary.items.iter().map(|(&id, info)| (id, info.full_type.clone())).collect();
        scripts
    }

    /// `WorldDictionary.getItemTypeFromID` (the full type), `None` for the original's null.
    pub fn registry_type(&self, id: i16) -> Option<&str> {
        self.registry_types.get(&id).map(String::as_str)
    }

    /// `WorldDictionary.getItemRegistryID(fullType)` for a new world, -1 where the original gives it (not registered).
    pub fn registry_id(&self, full_type: &str) -> i16 {
        self.registry.get(full_type).copied().unwrap_or(-1)
    }

    /// ScriptManager.FindItem(name): the index of the item script, `None` for the original's null.
    pub fn find_item(&self, name: &str) -> Option<usize> {
        let full = self.manager.find_item(&self.index, name)?;
        self.by_full.get(&full).copied()
    }

    pub fn item(&self, index: usize) -> &'a Item {
        &self.manager.items[index]
    }

    /// `Item.obsolete`
    pub fn is_obsolete(&self, index: usize) -> bool {
        matches!(self.item(index).get("obsolete"), Some(Value::Bool(true)))
    }
}

/// The items and containers of a scenario and everything outside them that their operations read.
pub struct World<'a> {
    pub scripts: &'a Scripts<'a>,
    /// `Rand` (`RandStandard.INSTANCE`): a seeded `java.util.Random` here.
    pub rand: RandAbstract<Random>,
    pub game_time: GameTime,
    pub sandbox: SandboxOptions,
    /// `Core.getInstance().getPoisonousBerry()`: the berry (a full type) of this world that carries poison (drawn by
    /// `Core.initPoisonousBerry` when a world is made, stored in the save's `GameTime`); `None` when none is set.
    pub poisonous_berry: Option<String>,
    /// `Core.getInstance().getPoisonousMushroom()`, as the berry
    pub poisonous_mushroom: Option<String>,
    /// `(float)ZomboidGlobals.equippedOrWornEncumbranceMultiplier`
    pub equipped_multiplier: f32,
    pub items: Vec<LiveItem>,
    pub containers: Vec<Container>,
    /// `IsoWorld.instance.currentCell.processItems`
    pub process_items: Vec<ItemId>,
    /// `IsoWorld.instance.currentCell.processItemsRemove`
    pub process_items_remove: Vec<ItemId>,
}

impl<'a> World<'a> {
    pub fn new(
        scripts: &'a Scripts<'a>,
        sandbox: SandboxOptions,
        equipped_multiplier: f64,
        seed: i64,
    ) -> Self {
        World {
            scripts,
            rand: RandAbstract::new(Random::new(seed)),
            game_time: GameTime::default(),
            sandbox,
            poisonous_berry: None,
            poisonous_mushroom: None,
            equipped_multiplier: equipped_multiplier as f32,
            items: Vec::new(),
            containers: Vec::new(),
            process_items: Vec::new(),
            process_items_remove: Vec::new(),
        }
    }

    /// The item class a script makes (`Item.itemType`): `Normal` unless the script names another.
    pub fn script_class(&self, script: usize) -> Result<ItemType, String> {
        script_item_type(self.scripts.item(script))
    }

    /// zombie.inventory.InventoryItemFactory.CreateItem(itemType): `InstanceItem`, then the factory's own steps (the
    /// random id; a drainable starts full). `Ok(None)` is the original's null (no such script). A script that
    /// `InstanceItem` would give a class, component, `OnCreate` or ammo type this port does not model is an `Err`.
    pub fn create_item(&mut self, item_type: &str) -> Result<Option<ItemId>, String> {
        let mut empty_fluid = false;
        let si = if let Some(si) = self.scripts.find_item(item_type) {
            si
        } else {
            // createItemInternal: a type ending in "Empty" is looked up again without it; the script found that way is
            // used only when it has a fluid container or a durability component (not modelled), else the result is null
            if let Some(stripped) = item_type.strip_suffix("Empty") {
                if let Some(s2) = self.scripts.find_item(stripped) {
                    let script = self.scripts.item(s2);
                    if script.has_components() {
                        FluidContainer::validate_script(script)?;
                        empty_fluid = true;
                        s2
                    } else {
                        return Ok(None);
                    }
                } else {
                    return Ok(None);
                }
            } else {
                return Ok(None);
            }
        };
        let script = self.scripts.item(si);
        let class = self.script_class(si)?;
        let tool_head = if class == ItemType::Weapon && super::item::is_window_tool(&script.full_name()) {
            window_tool_head(script)?
        } else { None };
        let fluid = if script.has_components() && tool_head.is_none() {
            if class != ItemType::Normal {
                return Err(unported(format!("fluid component class ({})", script.full_name())));
            }
            Some(FluidContainer::validate_script(script)?)
        } else { None };
        if script_str(script, "luaCreate").is_some() {
            return Err(unported(format!("OnCreate ({})", script.full_name())));
        }
        let mut item = LiveItem::instance(si, script, class)?;
        // AttributeContainer.readFromScript copies the template before OutfitRNG.
        item.tool_head = tool_head;
        // GameEntityFactory.CreateInventoryItemEntity precedes OutfitRNG.
        if let Some(fluid) = fluid {
            item.fluid = Some(FluidContainer::from_script(fluid, &mut self.rand));
        }
        // InstanceItem: `OutfitRNG.setSeed(Rand.Next(Integer.MAX_VALUE))`, then `item.synchWithVisual()`
        self.rand.next(i32::MAX);
        self.synch_with_visual(&mut item, script)?;
        // InstanceItem: `item.setRegistry_id(this)`, then `initialiseItem()` on the game's own threads (this one, as the
        // probe runs on the server's main thread): `setInitialised(true)`; the script's `OnCreate` is a Lua call, refused above
        item.registry_id = self.scripts.registry_id(&item.full_type);
        item.is_initialised = true;
        if empty_fluid {
            if let Some(fluid) = &mut item.fluid {
                fluid.empty();
            }
        }
        // the factory: `item.id = Rand.Next(2146250223) + 1233423`
        item.id = self.rand.next(2_146_250_223).wrapping_add(1_233_423);
        // createItemInternal: `if (itemType.equals(Core.getInstance().getPoisonousBerry()))` the (Food) item gets detection
        // level 1 and power 5, the poisonous mushroom 2 and 10 (a ClassCastException when it is not a Food)
        for (named, level, power) in [
            (&self.poisonous_berry, 1, 5),
            (&self.poisonous_mushroom, 2, 10),
        ] {
            if named.as_deref() == Some(if empty_fluid { item.full_type.as_str() } else { item_type }) {
                let Kind::Food(fd) = &mut item.kind else {
                    return Err("ClassCastException: not a Food".to_string());
                };
                fd.poison_detection_level = level;
                fd.poison_power = power;
            }
        }
        let id = self.items.len();
        self.items.push(item);
        // `if (item instanceof Drainable) item.setCurrentUses((int)(item.getMaxUses() * useDelta))`, useDelta 1
        if matches!(self.items[id].kind, Kind::Drainable(_)) {
            let uses = (self.items[id].max_uses() as f32 * 1.0f32) as i32;
            self.set_current_uses(id, uses);
        }
        Ok(Some(id))
    }

    /// ISMoveableSpriteProps.instanceItem for the validated ordinary glass
    /// sprites: custom item retains script weight (0.5 in vanilla), not
    /// PickUpWeight/10. Caller must validate actual scene sprite properties.
    pub fn create_floor_glass_item(&mut self, variant: u8) -> Result<ItemId, String> {
        if variant > 3 { return Err("invalid original glass sprite variant".into()); }
        let id = self.create_item("Base.BrokenGlass")?.ok_or("missing Base.BrokenGlass")?;
        let Kind::BrokenGlass(ref mut world_sprite) = self.items[id].kind else {
            return Err("Base.BrokenGlass is not the original Moveable".into());
        };
        *world_sprite = variant;
        Ok(id)
    }

    /// InventoryItem.synchWithVisual for the classes modelled here (not a HandWeapon, Clothing or InventoryContainer): a
    /// fresh item whose script lists `StaticModelsByIndex` or `WorldStaticModelsByIndex` picks its model index (the
    /// larger of the two lists), and the icon of that index replaces its texture. The texture is not modelled; a script
    /// whose `IconsForTexture` is too short for the index makes the original throw, which is an `Err` here.
    pub(super) fn synch_with_visual(
        &mut self,
        item: &mut LiveItem,
        script: &Item,
    ) -> Result<(), String> {
        let list = |key: &str| -> Option<usize> {
            let v = script_complex(script, key)?;
            let n = crate::java::split_char(v, ';').len();
            (n > 0).then_some(n)
        };
        let (a, b) = (
            list("staticmodelsbyindex"),
            list("worldstaticmodelsbyindex"),
        );
        if matches!(item.kind, Kind::WindowTool) && item.model_index == -1 && list("weaponspritesbyindex").is_some() {
            item.model_index = self.rand.next(list("weaponspritesbyindex").unwrap() as i32);
        } else if (a.is_some() || b.is_some()) && item.model_index == -1 {
            let max_index = match (a, b) {
                (Some(a), Some(b)) => a.max(b),
                (Some(a), None) => a,
                (None, b) => b.unwrap_or(0),
            };
            item.model_index = self.rand.next(max_index as i32);
        }
        if item.model_index != -1 {
            if let Some(icons) = script_complex(script, "iconsfortexture") {
                let n = crate::java::split_char(icons, ';').len();
                if n > 0 && item.model_index as usize >= n {
                    return Err(unported(format!(
                        "IndexOutOfBoundsException in synchWithVisual ({})",
                        script.full_name()
                    )));
                }
            }
        }
        Ok(())
    }

    /// InventoryItem.setCurrentUses and the DrainableComboItem override (which updates the weight).
    pub fn set_current_uses(&mut self, id: ItemId, uses: i32) {
        self.items[id].uses = uses;
        if matches!(self.items[id].kind, Kind::Drainable(_)) {
            self.update_weight(id);
        }
    }

    /// DrainableComboItem.updateWeight
    pub fn update_weight(&mut self, id: ItemId) {
        let script = self.scripts.item(self.items[id].script);
        let (replace, replace_full, weight_empty) = match &self.items[id].kind {
            Kind::Drainable(d) => (
                d.replace_on_deplete.is_some(),
                d.replace_on_deplete_full_type.clone(),
                d.weight_empty,
            ),
            _ => return,
        };
        let uses_float = self.items[id].current_uses_float();
        if replace {
            if uses_float >= 1.0f32 {
                self.items[id].custom_weight = true;
                self.items[id].set_actual_weight(script_actual_weight(script));
                let aw = self.actual_weight(id);
                self.items[id].set_weight(aw);
                return;
            }
            let empty = replace_full
                .as_deref()
                .and_then(|f| self.scripts.find_item(f));
            if let Some(e) = empty {
                let empty_aw = script_actual_weight(self.scripts.item(e));
                self.items[id].custom_weight = true;
                self.items[id].set_actual_weight(
                    (script_actual_weight(script) - empty_aw) * uses_float + empty_aw,
                );
                let aw = self.actual_weight(id);
                self.items[id].set_weight(aw);
            }
        }
        if weight_empty != 0.0 {
            self.items[id].custom_weight = true;
            self.items[id].set_actual_weight(
                (script_actual_weight(script) - weight_empty) * uses_float + weight_empty,
            );
        }
    }

    /// InventoryItem.getActualWeightUnmodded, getActualWeight and the Food override.
    pub fn actual_weight(&self, id: ItemId) -> f32 {
        let it = &self.items[id];
        let unmodded = || {
            if it.name == it.full_type {
                0.0f32
            } else {
                it.actual_weight.max(0.0f32)
            }
        };
        let Kind::Food(f) = &it.kind else {
            return unmodded();
        };
        let script = self.scripts.item(it.script);
        let used_delta = |this: &Self| {
            let _ = this;
            let mut used = 1.0f32;
            let hunger = script_float(script, "hungerChange");
            let thirst = script_float(script, "thirstChange");
            if hunger < 0.0 {
                used = f.hung_change * 100.0f32 / hunger;
            } else if thirst < 0.0 {
                used = self.food_thirst_change(id) * 100.0f32 / thirst;
            }
            used
        };
        if !it.extra_items.is_empty() {
            // haveExtraItems: the extra items' weights are not modelled
            return f32::NAN;
        }
        if it.replace_on_use.is_some() && !it.custom_weight {
            let empty = it
                .replace_on_use_full_type
                .as_deref()
                .and_then(|n| self.scripts.find_item(n));
            if let Some(e) = empty {
                let used = used_delta(self);
                let ew = script_actual_weight(self.scripts.item(e));
                return (script_actual_weight(script) - ew) * used + ew;
            }
        } else if !it.custom_weight {
            return script_actual_weight(script) * used_delta(self);
        }
        unmodded()
    }

    /// Food.getThirstChange
    pub fn food_thirst_change(&self, id: ItemId) -> f32 {
        let it = &self.items[id];
        let Kind::Food(f) = &it.kind else {
            return 0.0;
        };
        if it.burnt {
            f.thirst_change / 5.0f32
        } else if it.cooked {
            f.thirst_change / 2.0f32
        } else {
            f.thirst_change
        }
    }

    /// InventoryItem.getWeight and the Food override.
    pub fn weight(&self, id: ItemId) -> f32 {
        let it = &self.items[id];
        if matches!(it.kind, Kind::Food(_)) && it.replace_on_use.is_some() {
            return self.actual_weight(id);
        }
        it.weight.max(0.0f32)
    }

    /// InventoryItem.getContentsWeight: the rounds it holds, or fluid amount.
    pub fn contents_weight(&self, id: ItemId) -> f32 {
        let it = &self.items[id];
        if let Some(key) = &it.ammo_item {
            if let Some(si) = self.scripts.find_item(key) {
                return script_actual_weight(self.scripts.item(si)) * it.current_ammo_count as f32;
            }
        }
        if let Some(fluid) = &it.fluid {
            return fluid.amount();
        }
        0.0
    }

    /// InventoryItem.getUnequippedWeight
    pub fn unequipped_weight(&self, id: ItemId) -> f32 {
        self.actual_weight(id) + self.contents_weight(id)
    }

    /// InventoryItem.getEquippedWeight
    pub fn equipped_weight(&self, id: ItemId) -> f32 {
        (self.actual_weight(id) + self.contents_weight(id)) * self.equipped_multiplier
    }
}

#[cfg(test)]
mod window_tool_tests {
    use super::*;

    #[test]
    #[ignore = "requires installed Project Zomboid 42.21 scripts"]
    fn real_window_material_factory() {
        let root = std::path::PathBuf::from(std::env::var_os("PZ_ROOT").expect("PZ_ROOT"));
        let manager = ScriptManager::load(&root).unwrap();
        let scripts = Scripts::new(&manager);
        let mut world = World::new(&scripts, SandboxOptions::default(), 1.0, 1234);
        for (name, class, weight, condition, head, draws) in [
            ("Base.Hammer", ItemType::Weapon, 1.5, 10, Some(ToolHead { condition: 10, max: 10, times_repaired: 0 }), 3),
            ("Base.Crowbar", ItemType::Weapon, 2.0, 15, None, 3),
            ("Base.Plank", ItemType::Weapon, 3.0, 10, None, 2),
            ("Base.Nails", ItemType::Normal, 0.05, 10, None, 2),
            ("Base.Sheet", ItemType::Normal, 1.0, 10, None, 2),
            ("Base.BrokenGlass", ItemType::Moveable, 0.5, 10, None, 2),
        ] {
            let before = world.rand.id();
            let id = world.create_item(name).unwrap().unwrap();
            let item = &world.items[id];
            assert_eq!(item.item_type, class, "{name}");
            assert_eq!(item.actual_weight, weight, "{name}");
            assert_eq!(item.condition, condition, "{name}");
            assert_eq!(item.tool_head, head, "{name}");
            assert_eq!(world.rand.id() - before, draws, "{name}");
        }
        let glass = world.create_floor_glass_item(3).unwrap();
        assert!(matches!(world.items[glass].kind, Kind::BrokenGlass(3)));
        assert_eq!(world.items[glass].actual_weight, 0.5);
        assert!(world.create_floor_glass_item(4).is_err());
    }

    #[test]
    fn unsupported_hammer_attributes_are_not_ignored() {
        let mut item = Item::new("Base", "Hammer");
        item.do_param("HeadCondition", "10").unwrap();
        assert!(window_tool_head(&item).unwrap().is_some());
        item.do_param("Sharpness", "1.0").unwrap();
        assert!(window_tool_head(&item).is_err());
    }
}

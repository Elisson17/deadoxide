//! What item and container operations read from the rest of the game, and the arenas that hold them.
use std::collections::HashMap;

use std::path::Path;

use super::container::Container;
use super::item::{ItemId, Kind, LiveItem};
use super::visual::Visual;
use crate::java::Random;
use crate::zombie::core::random::rand_abstract::RandAbstract;
use crate::zombie::core::skinnedmodel::population::clothing_decals::ClothingDecals;
use crate::zombie::core::skinnedmodel::population::clothing_item::ClothingItem;
use crate::zombie::core::skinnedmodel::population::outfit_manager::OutfitManager;
use crate::zombie::core::skinnedmodel::population::outfit_rng::OutfitRng;
use crate::zombie::file_guid_table::FileGuidTable;
use crate::zombie::game_time::GameTime;
use crate::zombie::inventory::inventory_item::ItemType;
use crate::zombie::inventory::item_picker_roll::{
    script_actual_weight, script_complex, script_float, script_item_type, script_str, unported,
};
use crate::zombie::sandbox_options::SandboxOptions;
use crate::zombie::scripting::item::{Item, Value};
use crate::zombie::scripting::script_manager::{BucketIndex, ScriptManager};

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
    /// `Item.getClothingItemAsset()` of every item script (by index), as `OutfitManager.loadAllClothingItems` sets it:
    /// the clothing item the script's `ClothingItem` names, `None` where it names none or the file guid table has no
    /// such file. An asset whose file did not parse is there too, not ready (`ClothingItem::failed`).
    clothing: Vec<Option<ClothingItem>>,
    /// `ClothingDecals.instance` (`None`: the original's null)
    pub decals: Option<ClothingDecals>,
}

impl<'a> Scripts<'a> {
    /// The scripts of `manager` with the lookups of `ScriptManager`, the world dictionary's registry ids and the clothing
    /// assets `OutfitManager.loadAllClothingItems` attaches to them (read from the game folder `root`).
    pub fn new(manager: &'a ScriptManager, root: &Path) -> Result<Self, String> {
        let table = FileGuidTable::load_game(root)?;
        let mut outfits = OutfitManager::init(root)?
            .ok_or_else(|| "media/clothing/clothing.xml is missing".to_string())?;
        // OutfitManager.loadAllClothingItems: the `replacePrimaryHand` and `replaceSecondHand` replacements keep their own
        // assets (not modelled: an alternate model name of an item is never set here)
        let clothing = manager
            .items
            .iter()
            .map(|item| {
                let name = script_str(item, "clothingItem").filter(|n| {
                    !crate::zombie::util::string_utils::is_null_or_whitespace(Some(n))
                })?;
                let guid = table
                    .get_guid_from_file_path(&format!("media/clothing/clothingItems/{name}.xml"))?
                    .to_string();
                outfits.get_clothing_item(&guid, &table, root).cloned()
            })
            .collect();
        let mut s = Self::without_clothing(manager);
        s.clothing = clothing;
        s.decals = ClothingDecals::init(root);
        Ok(s)
    }

    fn without_clothing(manager: &'a ScriptManager) -> Self {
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
            clothing: Vec::new(),
            decals: None,
        }
    }

    /// `Item.getClothingItemAsset()` of the script at `index` when the asset is ready (`ClothingItem.isReady()`).
    pub fn clothing_item(&self, index: usize) -> Option<&ClothingItem> {
        self.clothing
            .get(index)
            .and_then(Option::as_ref)
            .filter(|c| !c.failed)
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
    /// `OutfitRNG` of the thread the items are made on
    pub outfit_rng: OutfitRng,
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
            // InventoryProbe.reset: the OutfitRNG of the thread starts from the seed 0 (a game's depends on what
            // the thread dressed before: UNKNOWN)
            outfit_rng: {
                let mut r = OutfitRng::default();
                r.set_seed(0);
                r
            },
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
        let Some(si) = self.scripts.find_item(item_type) else {
            // createItemInternal: a type ending in "Empty" is looked up again without it; the script found that way is
            // used only when it has a fluid container or a durability component (not modelled), else the result is null
            if let Some(stripped) = item_type.strip_suffix("Empty") {
                if let Some(s2) = self.scripts.find_item(stripped) {
                    if self.scripts.item(s2).has_components() {
                        return Err(unported(format!("component ({stripped})")));
                    }
                }
            }
            return Ok(None);
        };
        let script = self.scripts.item(si);
        let class = self.script_class(si)?;
        if script.has_components() {
            return Err(unported(format!("component ({})", script.full_name())));
        }
        if script_str(script, "luaCreate").is_some() {
            return Err(unported(format!("OnCreate ({})", script.full_name())));
        }
        if script_str(script, "acceptItemFunction").is_some() {
            return Err(unported(format!(
                "AcceptItemFunction ({})",
                script.full_name()
            )));
        }
        let world_age_hours = self.game_time.get_world_age_hours() as f32;
        let mut item = LiveItem::instance(si, script, class, &mut self.rand, world_age_hours)?;
        // `new InventoryContainer(...)`: `container = new ItemContainer()` (id -1) whose type is the script's name, and
        // `setCapacity(capacity)` (the capacity is `ItemContainer.capacity`: no cap at 50 here, `getCapacity` has it)
        let bag_container = match &mut item.kind {
            Kind::Bag(b) => {
                let c = self.new_container(&item.type_name, b.capacity);
                b.container = c;
                // `getInventory().setOnlyAcceptCategory(onlyAcceptCategory)` (the sounds and the accept function of
                // the container are not state of this port: a script with an `AcceptItemFunction` is refused below)
                if let Some(cat) = script_str(script, "onlyAcceptCategory") {
                    self.set_only_accept_category(c, cat);
                }
                Some(c)
            }
            _ => None,
        };
        // InstanceItem: `OutfitRNG.setSeed(Rand.Next(Integer.MAX_VALUE))`, then `item.synchWithVisual()` and the seed back
        let saved_seed = self.outfit_rng.get_seed();
        let seed = self.rand.next(i32::MAX);
        self.outfit_rng.set_seed(i64::from(seed));
        self.synch_with_visual(&mut item, script)?;
        self.outfit_rng.set_seed(saved_seed);
        // InstanceItem: `item.setRegistry_id(this)`, then `initialiseItem()` on the game's own threads (this one, as the
        // probe runs on the server's main thread): `setInitialised(true)`; the script's `OnCreate` is a Lua call, refused above
        item.registry_id = self.scripts.registry_id(&item.full_type);
        item.is_initialised = true;
        // the factory: `item.id = Rand.Next(2146250223) + 1233423`
        item.id = self.rand.next(2_146_250_223).wrapping_add(1_233_423);
        // createItemInternal: `if (itemType.equals(Core.getInstance().getPoisonousBerry()))` the (Food) item gets detection
        // level 1 and power 5, the poisonous mushroom 2 and 10 (a ClassCastException when it is not a Food)
        for (named, level, power) in [
            (&self.poisonous_berry, 1, 5),
            (&self.poisonous_mushroom, 2, 10),
        ] {
            if named.as_deref() == Some(item_type) {
                let Kind::Food(fd) = &mut item.kind else {
                    return Err("ClassCastException: not a Food".to_string());
                };
                fd.poison_detection_level = level;
                fd.poison_power = power;
            }
        }
        let id = self.items.len();
        self.items.push(item);
        if let Some(c) = bag_container {
            self.containers[c].containing_item = Some(id);
        }
        // `if (item instanceof Drainable) item.setCurrentUses((int)(item.getMaxUses() * useDelta))`, useDelta 1
        if matches!(
            self.items[id].kind,
            Kind::Drainable(_) | Kind::WeaponPart(_)
        ) {
            let uses = (self.items[id].max_uses() as f32 * 1.0f32) as i32;
            self.set_current_uses(id, uses);
        }
        Ok(Some(id))
    }

    /// InventoryItem.synchWithVisual for the classes modelled here (not a HandWeapon or Clothing): a fresh item whose
    /// script lists `StaticModelsByIndex` or `WorldStaticModelsByIndex` picks its model index (the larger of the two
    /// lists), and the icon of that index replaces its texture; a bag takes its colour from its visual. The texture is
    /// not modelled; a script whose `IconsForTexture` is too short for the index makes the original throw, which is an
    /// `Err` here.
    pub(super) fn synch_with_visual(
        &mut self,
        item: &mut LiveItem,
        script: &Item,
    ) -> Result<(), String> {
        let weapon_sprites = match &item.kind {
            Kind::HandWeapon(w) => w.weapon_sprites_by_index.as_ref().map(Vec::len),
            _ => None,
        };
        if let Some(max_index) = weapon_sprites.filter(|_| item.model_index == -1) {
            item.model_index = self.rand.next(max_index as i32);
        } else {
            let list = |key: &str| -> Option<usize> {
                let v = script_complex(script, key)?;
                let n = crate::java::split_char(v, ';').len();
                (n > 0).then_some(n)
            };
            let (a, b) = (
                list("staticmodelsbyindex"),
                list("worldstaticmodelsbyindex"),
            );
            if (a.is_some() || b.is_some()) && item.model_index == -1 {
                let max_index = match (a, b) {
                    (Some(a), Some(b)) => a.max(b),
                    (Some(a), None) => a,
                    (None, b) => b.unwrap_or(0),
                };
                item.model_index = self.rand.next(max_index as i32);
            }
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
        if (matches!(item.kind, Kind::Bag(_)) || item.is_clothing()) && self.get_visual(item)? {
            if let Kind::Clothing(c) | Kind::AlarmClockClothing(c, _) = &mut item.kind {
                if c.blood_clothing_type.is_some() {
                    c.calc_total_blood_level(item.visual.as_ref())?;
                    c.calc_total_dirt_level(item.visual.as_ref())?;
                }
            }
            // `if (clothingItem.allowRandomTint && !this.customColor) setColor(new Color(visu.tint.r, g, b)) else
            // setColor(new Color(colorRed, colorGreen, colorBlue))`; the icon texture of a texture choice is not modelled
            let ci = self.scripts.clothing_item(item.script);
            let random_tint = ci.is_some_and(|c| c.allow_random_tint);
            if random_tint && !item.custom_color {
                let Some(tint) = item.visual.as_ref().and_then(|v| v.tint) else {
                    return Err("java.lang.NullPointerException: visu.tint".to_string());
                };
                item.col = [tint.r, tint.g, tint.b, 1.0];
            } else {
                item.col = [item.color_red, item.color_green, item.color_blue, 1.0];
            }
        }
        Ok(())
    }

    /// `SandboxOptions.instance.noBlackClothes.getValue()`
    fn no_black_clothes(&self) -> bool {
        matches!(
            self.sandbox.get("NoBlackClothes"),
            Some(crate::zombie::sandbox_options::Value::Boolean(true))
        )
    }

    /// InventoryItem.getVisual: whether the item has a visual. With a clothing asset that is ready (the script's: the
    /// alternate model name of an item is never set here) a missing visual is made and its uninitialized values picked
    /// (`OutfitRNG`), and the visual takes the asset's name and the item's alternate model name; with none the item's
    /// visual is dropped.
    pub(super) fn get_visual(&mut self, item: &mut LiveItem) -> Result<bool, String> {
        let scripts = self.scripts;
        let Some(ci) = scripts.clothing_item(item.script) else {
            item.visual = None;
            return Ok(false);
        };
        let mut v = match item.visual.take() {
            Some(v) => v,
            None => {
                let mut v = Visual {
                    full_type: item.full_type.clone(),
                    ..Visual::default()
                };
                let no_black = self.no_black_clothes();
                v.pick_uninitialized_values(
                    ci,
                    &mut self.outfit_rng,
                    scripts.decals.as_ref(),
                    no_black,
                )?;
                v
            }
        };
        v.clothing_item_name = ci.mame.clone().unwrap_or_default();
        v.alternate_model_name = String::new();
        item.visual = Some(v);
        Ok(true)
    }

    /// InventoryItem.setCurrentUses and the DrainableComboItem override (which updates the weight).
    pub fn set_current_uses(&mut self, id: ItemId, uses: i32) {
        self.items[id].uses = uses;
        if matches!(self.items[id].kind, Kind::Drainable(_)) {
            self.update_weight(id);
        }
    }

    /// zombie.inventory.InventoryItem.setKeyId and `Key.setKeyId`.
    pub fn set_key_id(&mut self, id: ItemId, key_id: i32) {
        match &mut self.items[id].kind {
            Kind::Key(k) => k.set_key_id(key_id, &mut self.rand),
            _ => self.items[id].key_id = key_id,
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

    /// zombie.inventory.types.HandWeapon.attachWeaponPart(null, part, false)
    pub fn attach_weapon_part(&mut self, weapon_id: ItemId, part_id: ItemId) {
        let part_type = match &self.items[part_id].kind {
            Kind::WeaponPart(wp) => wp.part_type.clone(),
            _ => return,
        };
        let Some(pt) = part_type.filter(|s| !s.is_empty()) else {
            return;
        };
        let existing: Vec<ItemId> = match &self.items[weapon_id].kind {
            Kind::HandWeapon(hw) => hw.attachments.clone(),
            _ => return,
        };
        let mut next: Vec<ItemId> = existing
            .into_iter()
            .filter(|&pid| match &self.items[pid].kind {
                Kind::WeaponPart(wp) => wp.part_type.as_deref() != Some(pt.as_str()),
                _ => true,
            })
            .collect();
        next.push(part_id);
        if let Kind::HandWeapon(hw) = &mut self.items[weapon_id].kind {
            hw.attachments = next;
        }
    }

    /// InventoryItem.getActualWeightUnmodded, getActualWeight and the Food / HandWeapon overrides.
    pub fn actual_weight(&self, id: ItemId) -> f32 {
        let it = &self.items[id];
        if let Kind::HandWeapon(hw) = &it.kind {
            let mut weight = script_actual_weight(self.scripts.item(it.script));
            if !hw.attachments.is_empty() {
                let keys: Vec<&str> = hw
                    .attachments
                    .iter()
                    .map(|&pid| match &self.items[pid].kind {
                        Kind::WeaponPart(wp) => wp.part_type.as_deref().unwrap_or(""),
                        _ => "",
                    })
                    .collect();
                for i in crate::java::hash_map_order(&keys) {
                    if let Kind::WeaponPart(wp) = &self.items[hw.attachments[i]].kind {
                        weight += wp.weight_modifier;
                    }
                }
            }
            return weight;
        }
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

    /// InventoryItem.getWeight and the Food / Clothing / HandWeapon overrides.
    pub fn weight(&self, id: ItemId) -> f32 {
        let it = &self.items[id];
        if matches!(it.kind, Kind::HandWeapon(_)) {
            return self.actual_weight(id);
        }
        if it.is_clothing() {
            let aw = self.actual_weight(id);
            if let Some(w) = it.clothing_weight(aw) {
                return w;
            }
        }
        if matches!(it.kind, Kind::Food(_)) && it.replace_on_use.is_some() {
            return self.actual_weight(id);
        }
        it.weight.max(0.0f32)
    }

    /// InventoryItem.getContentsWeight for an item without a fluid container: the rounds it holds; the
    /// InventoryContainer and HandWeapon overrides.
    pub fn contents_weight(&self, id: ItemId) -> f32 {
        let it = &self.items[id];
        if let Kind::Bag(b) = &it.kind {
            return self.container_contents_weight(b.container);
        }
        let mut extra = 0.0f32;
        if let Kind::HandWeapon(w) = &it.kind {
            if w.have_chamber && w.round_chambered {
                if let Some(key) = &it.ammo_item {
                    if let Some(si) = self.scripts.find_item(key) {
                        extra += script_actual_weight(self.scripts.item(si));
                    }
                }
            }
            if w.contains_clip
                && !crate::zombie::util::string_utils::is_null_or_whitespace(
                    w.magazine_type.as_deref(),
                )
            {
                if let Some(mag) = w.magazine_type.as_deref() {
                    if let Some(si) = self.scripts.find_item(mag) {
                        extra += script_actual_weight(self.scripts.item(si));
                    }
                }
            }
        }
        if let Some(key) = &it.ammo_item {
            if let Some(si) = self.scripts.find_item(key) {
                return extra
                    + script_actual_weight(self.scripts.item(si)) * it.current_ammo_count as f32;
            }
        }
        extra
    }

    /// InventoryItem.getUnequippedWeight
    pub fn unequipped_weight(&self, id: ItemId) -> f32 {
        self.actual_weight(id) + self.contents_weight(id)
    }

    /// InventoryItem.getEquippedWeight and the InventoryContainer override: the bag's own weight is cut by the
    /// multiplier, its contents by the weight reduction.
    pub fn equipped_weight(&self, id: ItemId) -> f32 {
        if let Kind::Bag(b) = &self.items[id].kind {
            let mut weight_reduction = 1.0f32;
            if b.weight_reduction > 0 {
                weight_reduction = 1.0f32 - b.weight_reduction as f32 / 100.0f32;
            }
            return self.actual_weight(id) * self.equipped_multiplier
                + self.contents_weight(id) * weight_reduction;
        }
        (self.actual_weight(id) + self.contents_weight(id)) * self.equipped_multiplier
    }
}

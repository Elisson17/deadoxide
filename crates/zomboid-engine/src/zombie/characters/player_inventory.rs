//! Live unequipped Normal/Literature and scoped shelf-stable Food inventory.
//! ItemContainer and InventoryItem remain the runtime arena's objects, never
//! converted to/from the save DTO by this module.
use super::traits::character_traits::CharacterTraits;
use crate::java::Random;
use crate::zombie::core::random::rand_abstract::RandAbstract;
use crate::zombie::game_time::GameTime;
use crate::zombie::inventory::inventory_item::ItemType;
use crate::zombie::inventory::item_picker_roll::floating_point_correction;
use crate::zombie::inventory::runtime::{Container, ContainerId, ItemId, LiveItem, Scripts, World};
use crate::zombie::sandbox_options::SandboxOptions;
use crate::zombie::scripting::objects::resource_location::ResourceLocation;

/// Persistent arena for one local player's inventory and ordinary external
/// containers. Runtime script lookups are borrowed for each operation; no
/// self-reference, re-creation of items, or new random seed per operation.
/// Caller must keep the same script registry/index for the arena's lifetime.
pub struct PlayerInventory {
    pub root: ContainerId,
    rand: RandAbstract<Random>,
    items: Vec<LiveItem>,
    containers: Vec<Container>,
    process_items: Vec<ItemId>,
    process_items_remove: Vec<ItemId>,
    // Derived once after every arena operation, not a second item store.
    // Movement/body ticks do not need to rebuild the script registry.
    carry_weight_cache: Result<f32, String>,
}

impl PlayerInventory {
    pub fn new(seed: i64) -> Self {
        Self::with_rand(RandAbstract::new(Random::new(seed)))
    }

    pub fn with_rand(rand: RandAbstract<Random>) -> Self {
        // IsoGameCharacter:550,827; ItemContainer:91,100,149.
        let inventory = Container {
            type_name: "none".into(),
            id: -1,
            capacity: 50,
            items: Vec::new(),
            explored: true,
            has_been_looted: false,
            custom_temperature: 0.0,
            only_accept_category: None,
            age_factor: 1.0,
            cooking_factor: 1.0,
        };
        Self {
            root: 0, rand, items: Vec::new(), containers: vec![inventory],
            process_items: Vec::new(), process_items_remove: Vec::new(),
            carry_weight_cache: Ok(0.0),
        }
    }

    pub fn items(&self) -> &[LiveItem] { &self.items }
    pub fn containers(&self) -> &[Container] { &self.containers }
    pub fn random_draws(&self) -> i32 { self.rand.id() }
    /// Last measured root getInventoryWeight. The arena is exposed read-only
    /// except through with_world, which refreshes this after every operation.
    pub fn current_carry_weight(&self) -> Result<f32, String> {
        self.carry_weight_cache.clone()
    }

    /// Borrow current world facts for runtime factory and container operations.
    /// All arena mutations and RNG draws survive even an operation returning Err.
    /// Only Normal/Literature and validated shelf-stable Food items and ordinary containers are supported by the scoped helpers
    /// below. The callback must not replace or reorder arena entries or change
    /// scripts; these indices are object identities. Like World, this is not a
    /// panic-recovery boundary.
    pub fn with_world<'a, R>(
        &mut self,
        scripts: &'a Scripts<'a>,
        sandbox: &SandboxOptions,
        game_time: &GameTime,
        equipped_multiplier: f64,
        f: impl FnOnce(&mut World<'a>) -> Result<R, String>,
    ) -> Result<R, String> {
        let mut world = World {
            scripts,
            rand: std::mem::replace(&mut self.rand, RandAbstract::new(Random::new(0))),
            game_time: game_time.clone(),
            sandbox: sandbox.clone(),
            poisonous_berry: None,
            poisonous_mushroom: None,
            equipped_multiplier: equipped_multiplier as f32,
            items: std::mem::take(&mut self.items),
            containers: std::mem::take(&mut self.containers),
            process_items: std::mem::take(&mut self.process_items),
            process_items_remove: std::mem::take(&mut self.process_items_remove),
        };
        let result = f(&mut world);
        self.carry_weight_cache = carry_weight(&world, self.root);
        self.rand = world.rand;
        self.items = world.items;
        self.containers = world.containers;
        self.process_items = world.process_items;
        self.process_items_remove = world.process_items_remove;
        result
    }

    /// Use the caller's existing Rand stream for factory draws, preserving it
    /// across calls (and on Err). The private stream is unaffected.
    pub fn with_world_rng<'a, R>(
        &mut self, scripts: &'a Scripts<'a>, sandbox: &SandboxOptions,
        game_time: &GameTime, equipped_multiplier: f64,
        rand: &mut RandAbstract<Random>,
        f: impl FnOnce(&mut World<'a>) -> Result<R, String>,
    ) -> Result<R, String> {
        std::mem::swap(&mut self.rand, rand);
        let result = self.with_world(scripts, sandbox, game_time, equipped_multiplier, f);
        std::mem::swap(&mut self.rand, rand);
        result
    }

    /// Unequipped inventory weight. Script context is necessary for ammo weight.
    pub fn carry_weight<'a>(
        &mut self, scripts: &'a Scripts<'a>, sandbox: &SandboxOptions,
        game_time: &GameTime, equipped_multiplier: f64,
    ) -> Result<f32, String> {
        let root = self.root;
        self.with_world(scripts, sandbox, game_time, equipped_multiplier, |w| carry_weight(w, root))
    }
}

fn unsupported(message: &str) -> String { format!("not ported: {message}") }

fn ordinary_container<'w>(world: &'w World<'_>, id: ContainerId) -> Result<&'w Container, String> {
    let c = world.containers.get(id).ok_or_else(|| "unknown container handle".to_owned())?;
    // These types require special paths, equipment, world or network context.
    if matches!(c.type_name.as_str(), "TradeUI" | "stonefurnace") {
        return Err(unsupported("special transfer container"));
    }
    Ok(c)
}

fn supported_item<'w>(world: &'w World<'_>, id: ItemId) -> Result<&'w LiveItem, String> {
    let item = world.items.get(id).ok_or_else(|| "unknown item handle".to_owned())?;
    if item.item_type == ItemType::Food {
        super::player_consumption::validate_food_item(world, id)?;
        return Ok(item);
    }
    if item.fluid.is_some() {
        validate_live_water_container(world, id)?;
        return Ok(item);
    }
    if !(matches!(item.item_type, ItemType::Normal | ItemType::Literature)
        || matches!(item.kind, crate::zombie::inventory::runtime::item::Kind::WindowTool | crate::zombie::inventory::runtime::item::Kind::BrokenGlass(_)))
        || item.attached_slot >= 0
        || matches!(item.type_name.as_str(), "CandleLit" | "Lantern_HurricaneLit") {
        return Err(unsupported("non-normal/literature, attached or transforming inventory item"));
    }
    Ok(item)
}

/// Admission for a live bounded water container, including empty containers.
/// CarbonatedWater remains a distinct initial variant of WaterBottle.
pub fn validate_live_water_container(world: &World<'_>, id: ItemId) -> Result<(), String> {
    let item = world.items.get(id).ok_or("unknown fluid item handle")?;
    let script = world.scripts.item(item.script);
    let fluid = item.fluid.as_ref().ok_or_else(|| unsupported("missing fluid component"))?;
    if item.item_type != ItemType::Normal || script.full_name() != item.full_type
        || item.attached_slot >= 0 || item.attached_slot_type.is_some() || item.attached_to_model.is_some()
        || item.activated || item.is_wet || item.broken || !item.extra_items.is_empty()
        || item.ammo_item.is_some() || item.replace_on_use.is_some()
        || !fluid.raw_amount().is_finite() || fluid.raw_amount() > fluid.capacity()
    {
        return Err(unsupported("special fluid item state"));
    }
    crate::zombie::inventory::runtime::FluidContainer::validate_script(script)?;
    Ok(())
}

/// ItemContainer.AddItem(String): direct scripted insertion, *not* a timed
/// transfer and therefore not capacity checked (ItemContainer:538-576).
/// Factory supplies Java registry ID, random item ID, and process registration.
pub fn add_normal_item_type(
    world: &mut World<'_>, container: ContainerId, full_type: &str,
) -> Result<Option<ItemId>, String> {
    if ordinary_container(world, container)?.type_name == "floor" {
        return Err(unsupported("ground item insertion"));
    }
    if let Some(script) = world.scripts.find_item(full_type) {
        if world.scripts.is_obsolete(script) { return Ok(None); }
        if !matches!(world.script_class(script)?, ItemType::Normal | ItemType::Literature) {
            return Err(unsupported("player inventory item class"));
        }
        if world.scripts.item(script).has_components() {
            return add_water_item_type(world, container, full_type);
        }
        if matches!(world.scripts.item(script).name.as_str(), "CandleLit" | "Lantern_HurricaneLit") {
            return Err(unsupported("transforming inventory item"));
        }
    }
    world.add_item_type(container, full_type)
}

/// ItemContainer.AddItem(String) for the admitted live water scripts.
/// Save import is separately guarded and does not use this path.
pub fn add_water_item_type(world: &mut World<'_>, container: ContainerId, full_type: &str) -> Result<Option<ItemId>, String> {
    if ordinary_container(world, container)?.type_name == "floor" {
        return Err(unsupported("ground fluid insertion"));
    }
    let Some(script) = world.scripts.find_item(full_type) else { return Ok(None); };
    if world.scripts.is_obsolete(script) { return Ok(None); }
    if world.script_class(script)? != ItemType::Normal { return Err(unsupported("fluid item class")); }
    crate::zombie::inventory::runtime::FluidContainer::validate_script(world.scripts.item(script))?;
    let start = world.items.len();
    let Some(id) = world.create_item(full_type)? else { return Ok(None); };
    if let Err(e) = validate_live_water_container(world, id) {
        world.items.truncate(start);
        return Err(e);
    }
    let added = world.add_item(container, id)?;
    if added != id { return Err("duplicate fluid factory item ID".into()); }
    Ok(Some(id))
}

/// Factory + validated shelf-stable Food insertion. The original food
/// instance owns all nutritional values; no synthetic item definitions.
pub fn add_food_item_type(world: &mut World<'_>, container: ContainerId, full_type: &str) -> Result<Option<ItemId>, String> {
    let c = ordinary_container(world, container)?;
    if c.type_name == "floor" { return Err(unsupported("ground food insertion")); }
    let Some(script) = world.scripts.find_item(full_type) else { return Ok(None); };
    if world.scripts.is_obsolete(script) { return Ok(None); }
    if world.script_class(script)? != ItemType::Food { return Err(unsupported("non-Food insertion")); }
    let start = world.items.len();
    let Some(id) = world.create_item(full_type)? else { return Ok(None); };
    if let Err(e) = super::player_consumption::validate_food_item(world, id) {
        world.items.truncate(start);
        return Err(e);
    }
    let added = world.add_item(container, id)?;
    if added != id { return Err("duplicate food factory item ID".into()); }
    Ok(Some(id))
}

/// IsoGameCharacter.getInventoryWeight:11252-11270; ItemContainer.getCapacityWeight:2256.
/// For ordinary unequipped items the exact branch is getUnequippedWeight.
/// No unlimited-carry/ghost/equipment/fake-equipped flags may be active.
pub fn carry_weight(world: &World<'_>, root: ContainerId) -> Result<f32, String> {
    let c = ordinary_container(world, root)?;
    for &item in &c.items {
        if supported_item(world, item)?.container != Some(root) {
            return Err("inconsistent item ownership".into());
        }
    }
    let weight = world.container_contents_weight(root);
    if !weight.is_finite() { return Err(unsupported("non-finite item weight")); }
    Ok(weight)
}

/// ItemContainer.getMaxWeight:2252 (the character's current maxWeight, not 50).
pub fn max_weight(world: &World<'_>, root: ContainerId, container: ContainerId, character_max_weight: i32) -> Result<f32, String> {
    ordinary_container(world, container)?;
    Ok(if container == root { character_max_weight as f32 } else { world.container_max_weight(container) })
}

fn has_trait(traits: &CharacterTraits, name: &str) -> bool {
    ResourceLocation::of(name).is_ok_and(|id| traits.get(&id))
}

/// ItemContainer.getEffectiveCapacity:199-212. Organized/Disorganized affect
/// ordinary external containers only; the root is parented to this character.
pub fn effective_capacity(
    world: &World<'_>, root: ContainerId, container: ContainerId, traits: &CharacterTraits,
) -> Result<i32, String> {
    ordinary_container(world, root)?;
    ordinary_container(world, container)?;
    let capacity = world.container_capacity(container);
    Ok(if root == container || world.containers[container].type_name == "floor" { capacity }
        else if has_trait(traits, "Organized") { (capacity as f32 * 1.3).max((capacity + 1) as f32) as i32 }
        else if has_trait(traits, "Disorganized") { (capacity as f32 * 0.7).max(1.0) as i32 }
        else { capacity })
}

/// ItemContainer.getFreeCapacity(chr):272-274.
pub fn free_capacity(
    world: &World<'_>, root: ContainerId, container: ContainerId, traits: &CharacterTraits,
) -> Result<f32, String> {
    Ok((effective_capacity(world, root, container, traits)? as f32
        - floating_point_correction(carry_weight(world, container)?)).max(0.0))
}

/// ItemContainer.hasRoomFor(chr,weight):237-269, ordinary container branch.
pub fn has_room_for_weight(
    world: &World<'_>, root: ContainerId, container: ContainerId, weight: f32,
    traits: &CharacterTraits,
) -> Result<bool, String> {
    if !weight.is_finite() { return Err(unsupported("non-finite incoming weight")); }
    Ok(floating_point_correction(carry_weight(world, container)?) + weight
        <= effective_capacity(world, root, container, traits)? as f32)
}

/// ItemContainer.hasRoomFor(chr,item):214-269. With no nesting/vehicle/ground,
/// round occupied weight to hundredths before adding the incoming item weight.
pub fn has_room_for_item(
    world: &World<'_>, root: ContainerId, container: ContainerId, item: ItemId,
    traits: &CharacterTraits,
) -> Result<bool, String> {
    ordinary_container(world, container)?;
    supported_item(world, item)?;
    if !world.is_item_allowed(container, item) { return Ok(false); }
    has_room_for_weight(world, root, container, world.unequipped_weight(item), traits)
}

/// Logical outcome of the completed SP transfer. No UI or animation is run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferOutcome {
    Moved,
    AlreadyTransferred,
    MissingSource,
    FavoriteProtected,
    Rejected,
}

/// ISInventoryTransferAction:isValid (11-126), transferItem (632-658) and
/// ISTransferAction:transferItem (95-102,161-184). Caller has already resolved
/// accessible, existing ordinary containers, non-consumed crafting state and
/// non-equipped items. No world parent callbacks, ground, timed UI, network,
/// nested bags or equipment state is modeled. Stable handles and Java IDs
/// identify the same object before/after movement.
pub fn transfer_item(
    world: &mut World<'_>, root: ContainerId, src: ContainerId, dest: ContainerId,
    item: ItemId, traits: &CharacterTraits,
) -> Result<TransferOutcome, String> {
    ordinary_container(world, root)?;
    if ordinary_container(world, src)?.type_name == "floor"
        || ordinary_container(world, dest)?.type_name == "floor" {
        return Err(unsupported("ground item transfer"));
    }
    let in_source = ordinary_container(world, src)?.items.contains(&item);
    let in_dest = ordinary_container(world, dest)?.items.contains(&item);
    let it = supported_item(world, item)?;
    // Lua isValid sets dontAdd=true for a vanished source; transferItem skips
    // already transferred first, then dontAdd, then favorite protection.
    if in_dest {
        if it.container != Some(dest) || (in_source && src != dest) {
            return Err("inconsistent destination ownership".into());
        }
        return Ok(TransferOutcome::AlreadyTransferred);
    }
    if !in_source { return Ok(TransferOutcome::MissingSource); }
    if src == dest || it.container != Some(src) {
        return Ok(TransferOutcome::Rejected);
    }
    if !has_room_for_item(world, root, dest, item, traits)? {
        return Ok(TransferOutcome::Rejected);
    }
    if it.favorite && dest != root { return Ok(TransferOutcome::FavoriteProtected); }
    // AddItem checks the Java ID for duplicates. The Lua remove-first path
    // could otherwise strand the original object; this unsupported corrupt
    // identity case is rejected before mutation.
    if world.contains_id(dest, it.id) { return Err("duplicate destination item ID".into()); }
    world.remove_item(src, item)?;
    let added = world.add_item(dest, item)?;
    if added != item { return Err("destination returned another item".into()); }
    world.containers[src].has_been_looted = true;
    Ok(TransferOutcome::Moved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zombie::scripting::item::{Item, Value};
    use crate::zombie::scripting::script_manager::{ScriptManager, ScriptModule};

    fn manager() -> ScriptManager {
        let mut manager = ScriptManager::default();
        manager.module_list.push(ScriptModule { name: "Base".into(), ..Default::default() });
        let mut item = Item::new("Base", "TestNormal");
        item.set("displayName", Value::Str(Some("Test Normal".into())));
        item.unported.push(("weight".into(), "1.0".into()));
        manager.item_parse_order.push(item.full_name());
        manager.items.push(item);
        manager
    }

    #[test]
    fn live_factory_and_transfer_preserve_ids_and_rng_across_borrows() {
        let manager = manager();
        let scripts = Scripts::new(&manager);
        let mut inv = PlayerInventory::new(123);
        let sandbox = SandboxOptions::default();
        let time = GameTime::default();
        let root = inv.root;
        let (item, chest, java_id, registry) = inv.with_world(&scripts, &sandbox, &time, 1.0, |w| {
            let chest = w.new_container("crate", 10);
            let item = add_normal_item_type(w, root, "Base.TestNormal")?.unwrap();
            Ok((item, chest, w.items[item].id, w.items[item].registry_id))
        }).unwrap();
        assert_eq!(registry, scripts.registry_id("Base.TestNormal"));
        assert_eq!(inv.items()[item].container, Some(root));
        assert_eq!(inv.current_carry_weight().unwrap(), 1.0);
        let draws = inv.random_draws();
        inv.with_world(&scripts, &sandbox, &time, 1.0, |w| {
            let traits = CharacterTraits::default();
            assert_eq!(effective_capacity(w, root, root, &traits)?, 50);
            assert_eq!(max_weight(w, root, root, 8)?, 8.0);
            assert_eq!(transfer_item(w, root, root, chest, item, &traits)?, TransferOutcome::Moved);
            assert_eq!(transfer_item(w, root, root, chest, item, &traits)?, TransferOutcome::AlreadyTransferred);
            assert_eq!(carry_weight(w, root)?, 0.0);
            assert_eq!(w.items[item].id, java_id);
            assert_eq!(w.items[item].registry_id, registry);
            assert_eq!(w.process_items, vec![item]);
            assert!(w.containers[root].has_been_looted);
            Ok(())
        }).unwrap();
        assert_eq!(inv.random_draws(), draws);
        assert_eq!(inv.items()[item].container, Some(chest));
        assert_eq!(inv.current_carry_weight().unwrap(), 0.0);
    }

    #[test]
    fn capacity_traits_favorite_and_duplicate_validation() {
        let manager = manager();
        let scripts = Scripts::new(&manager);
        let mut w = World::new(&scripts, SandboxOptions::default(), 1.0, 123);
        let root = w.new_container("none", 50);
        let chest = w.new_container("crate", 1);
        let a = add_normal_item_type(&mut w, root, "Base.TestNormal").unwrap().unwrap();
        let b = add_normal_item_type(&mut w, chest, "Base.TestNormal").unwrap().unwrap();
        w.items[a].actual_weight = 0.2;
        w.items[b].actual_weight = 1.0;
        let mut traits = CharacterTraits::default();
        assert_eq!(transfer_item(&mut w, root, root, chest, a, &traits).unwrap(), TransferOutcome::Rejected);
        traits.add(ResourceLocation::of("Organized").unwrap());
        assert_eq!(effective_capacity(&w, root, chest, &traits).unwrap(), 2);
        assert_eq!(free_capacity(&w, root, chest, &traits).unwrap(), 1.0);
        assert!(has_room_for_weight(&w, root, chest, 1.0, &traits).unwrap());
        assert!(!has_room_for_weight(&w, root, chest, 1.01, &traits).unwrap());
        assert_eq!(effective_capacity(&w, root, root, &traits).unwrap(), 50);
        let floor = w.new_container("floor", 50);
        assert_eq!(effective_capacity(&w, root, floor, &traits).unwrap(), 50);
        assert!(has_room_for_item(&w, root, floor, a, &traits).unwrap());
        assert!(transfer_item(&mut w, root, root, floor, a, &traits).is_err());
        w.items[a].favorite = true;
        assert_eq!(transfer_item(&mut w, root, root, chest, a, &traits).unwrap(), TransferOutcome::FavoriteProtected);
        w.items[a].favorite = false;
        w.items[b].id = w.items[a].id;
        assert!(transfer_item(&mut w, root, root, chest, a, &traits).is_err());
        assert_eq!(w.items[a].container, Some(root));
        assert_eq!(w.containers[root].items, vec![a]);
        assert_eq!(w.containers[chest].items, vec![b]);
    }

    #[test]
    fn external_factory_rng_and_arena_survive_returned_error() {
        let manager = manager();
        let scripts = Scripts::new(&manager);
        let mut inv = PlayerInventory::new(99);
        let mut rand = RandAbstract::new(Random::new(123));
        let root = inv.root;
        let result: Result<(), String> = inv.with_world_rng(
            &scripts, &SandboxOptions::default(), &GameTime::default(), 1.0,
            &mut rand, |w| {
                add_normal_item_type(w, root, "Base.TestNormal")?.unwrap();
                Err("test error after factory".into())
            },
        );
        assert!(result.is_err());
        assert_eq!(rand.id(), 2);
        assert_eq!(inv.random_draws(), 0);
        assert_eq!(inv.containers()[root].items.len(), 1);
        assert_eq!(inv.current_carry_weight().unwrap(), 1.0);
    }
}

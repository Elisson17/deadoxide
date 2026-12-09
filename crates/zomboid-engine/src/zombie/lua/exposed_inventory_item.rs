//! zombie.inventory.InventoryItem of a player's loaded inventory as a Lua value: `ItemContainer.getItems` of the
//! player's inventory, with the methods the inventory page reads.
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::exposed_item_container::BagContainerObject;

use super::exposed_methods::{
    hash, npe, ret, ret_bool, ret_int, ret_str, type_error, want_args, ArrayListObject,
};
use super::exposed_player::{equipped_ids, script_of, IsoPlayerObject};
use super::exposer::{class_named, Fail, Imp, JavaObject};
use crate::se::krka::kahlua::vm::coroutine::FrameRef;
use crate::se::krka::kahlua::vm::object::{JavaClass, Object, Throwable, Userdata};
use crate::zombie::inventory::inventory_item::{InventoryItem, ItemKind, ItemType};
use crate::zombie::inventory::item_picker_roll::has_tag;

const INVENTORY_ITEM: &str = "zombie.inventory.InventoryItem";

/// The `index`-th item of a player's `inventory.items`.
pub struct LoadedItemObject {
    pub owner: Weak<IsoPlayerObject>,
    pub index: usize,
    class: &'static JavaClass,
    /// InventoryContainer.container as a Lua value (one object, as the field is one ItemContainer)
    bag: RefCell<Option<Rc<BagContainerObject>>>,
}

impl Userdata for LoadedItemObject {
    fn class(&self) -> &'static JavaClass {
        self.class
    }
    /// InventoryItem.toString: `getFullType() + ":" + super.toString()`
    fn java_to_string(&self) -> String {
        let full = self
            .owner
            .upgrade()
            .and_then(|p| {
                let p = p.player.borrow();
                p.character
                    .inventory
                    .items
                    .get(self.index)
                    .map(|i| i.full_type.clone())
            })
            .unwrap_or_default();
        format!("{full}:{}@{:x}", self.class.name, hash(self))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

fn not_ported(what: &str) -> Fail {
    Fail::Lua(Throwable::Java {
        class: "java.lang.RuntimeException",
        message: Some(format!("not ported: {what}")),
    })
}

/// zombie.scripting.objects.Item.InstanceItem: the class it makes for the script's ItemType (a KEY_RING type has no
/// branch there: NOT PORTED).
fn class_of(t: ItemType) -> Result<&'static str, Fail> {
    Ok(match t {
        ItemType::Key => "zombie.inventory.types.Key",
        ItemType::WeaponPart => "zombie.inventory.types.WeaponPart",
        ItemType::Container => "zombie.inventory.types.InventoryContainer",
        ItemType::Food => "zombie.inventory.types.Food",
        ItemType::Literature => "zombie.inventory.types.Literature",
        ItemType::AlarmClock => "zombie.inventory.types.AlarmClock",
        ItemType::AlarmClockClothing => "zombie.inventory.types.AlarmClockClothing",
        ItemType::Weapon => "zombie.inventory.types.HandWeapon",
        ItemType::Normal => "zombie.inventory.types.ComboItem",
        ItemType::Clothing => "zombie.inventory.types.Clothing",
        ItemType::Drainable => "zombie.inventory.types.DrainableComboItem",
        ItemType::Radio => "zombie.inventory.types.Radio",
        ItemType::Moveable => "zombie.inventory.types.Moveable",
        ItemType::Map => "zombie.inventory.types.MapItem",
        ItemType::Animal => "zombie.inventory.types.AnimalInventoryItem",
        ItemType::KeyRing => return Err(not_ported("Item.InstanceItem of a KEY_RING type")),
    })
}

/// getCategory of each class (`mainCategory`, which nothing sets, else the class's own; InventoryItem's "Item")
fn category(class: &str) -> &'static str {
    match class.rsplit('.').next().unwrap_or_default() {
        "Key" => "Key",
        "WeaponPart" => "WeaponPart",
        "InventoryContainer" => "Container",
        "Food" => "Food",
        "Literature" => "Literature",
        "AlarmClock" | "AlarmClockClothing" => "AlarmClock",
        "HandWeapon" => "Weapon",
        "Clothing" => "Clothing",
        "AnimalInventoryItem" => "Animal",
        _ => "Item",
    }
}

/// ItemContainer.getItems of a player's inventory: its `items` list (one list, made on the first call).
pub fn items_list(p: &Rc<IsoPlayerObject>) -> Result<Rc<ArrayListObject>, Fail> {
    if let Some(l) = p.inventory.items.borrow().as_ref() {
        return Ok(l.clone());
    }
    let mut v = Vec::new();
    for (index, item) in p
        .player
        .borrow()
        .character
        .inventory
        .items
        .iter()
        .enumerate()
    {
        v.push(Object::Userdata(Rc::new(LoadedItemObject {
            owner: Rc::downgrade(p),
            index,
            class: class_named(class_of(item.item_type)?),
            bag: RefCell::new(None),
        })));
    }
    let l = Rc::new(ArrayListObject(std::cell::RefCell::new(v)));
    *p.inventory.items.borrow_mut() = Some(l.clone());
    Ok(l)
}

/// The item object at argument `i` (any other value: the Java argument conversion's type error).
pub fn item_arg(cf: &FrameRef, i: i32) -> Result<Rc<dyn Userdata>, Fail> {
    match cf.get(i) {
        Object::Userdata(u) if u.as_any().is::<LoadedItemObject>() => Ok(u),
        Object::Nil => Err(npe()),
        o => Err(type_error(INVENTORY_ITEM, &o)),
    }
}

/// Runs `f` on the receiver's item, its player and the equipped item ids.
fn with_item<R>(
    cf: &FrameRef,
    f: impl FnOnce(&InventoryItem, &IsoPlayerObject) -> Result<R, Fail>,
) -> Result<R, Fail> {
    let u = item_arg(cf, 0)?;
    let o = u
        .as_any()
        .downcast_ref::<LoadedItemObject>()
        .ok_or_else(npe)?;
    let p = o.owner.upgrade().ok_or_else(npe)?;
    let player = p.player.borrow();
    let item = player
        .character
        .inventory
        .items
        .get(o.index)
        .ok_or_else(npe)?;
    f(item, &p)
}

/// IsoGameCharacter.isEquipped(item): worn (`wornItems.contains`) or in a hand.
pub fn is_equipped(p: &IsoPlayerObject, cf: &FrameRef, i: i32) -> Result<bool, Fail> {
    let u = item_arg(cf, i)?;
    let o = u
        .as_any()
        .downcast_ref::<LoadedItemObject>()
        .ok_or_else(npe)?;
    let player = p.player.borrow();
    let Some(item) = player.character.inventory.items.get(o.index) else {
        return Err(npe());
    };
    // another player's item: its id is matched the same way (ids are unique in a save)
    Ok(equipped_ids(&player).contains(&item.id))
}

/// The registry id of a JavaObject argument of class `class`.
fn registry_arg(cf: &FrameRef, i: i32, class: &str) -> Result<&'static str, Fail> {
    match cf.get(i) {
        Object::Userdata(u) => u
            .as_any()
            .downcast_ref::<JavaObject>()
            .filter(|o| o.class.name == class)
            .map(|o| o.id)
            .ok_or_else(|| type_error(class, &Object::Userdata(u.clone()))),
        Object::Nil => Err(npe()),
        o => Err(type_error(class, &o)),
    }
}

pub fn instance_method(class: &str, name: &str) -> Option<Imp> {
    if class != INVENTORY_ITEM && !class.starts_with("zombie.inventory.types.") {
        return None;
    }
    Some(match name {
        "getFullType" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let t = with_item(cf, |i, _| Ok(i.full_type.clone()))?;
            ret_str(cf, Some(&t))
        },
        // InventoryItem.getType: the script name without the module
        "getType" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let t = with_item(cf, |i, _| {
                Ok(i.full_type
                    .split_once('.')
                    .map_or(i.full_type.clone(), |(_, t)| t.into()))
            })?;
            ret_str(cf, Some(&t))
        },
        "getID" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let id = with_item(cf, |i, _| Ok(i.id))?;
            ret_int(cf, id)
        },
        "getCategory" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let u = item_arg(cf, 0)?;
            let c = category(u.class().name);
            ret_str(cf, Some(c))
        },
        // InventoryItem.isItemType: `this.itemType == itemType`
        "isItemType" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let id = registry_arg(cf, 1, "zombie.scripting.objects.ItemType")?;
            let same = with_item(
                cf,
                |i, _| Ok(ItemType::from_script(id) == Some(i.item_type)),
            )?;
            ret_bool(cf, same)
        },
        // InventoryItem.hasTag(ItemTag): `scriptItem.hasTag(tag)` (the script's itemTags); the varargs overload is
        // NOT PORTED
        "hasTag" => |s, _, cf, n| {
            want_args(n, true, 1)?;
            let id = registry_arg(cf, 1, "zombie.scripting.objects.ItemTag")?;
            let client = s.state.client.borrow().clone();
            let shared = client
                .as_ref()
                .and_then(|c| c.shared.get())
                .ok_or_else(|| not_ported("ScriptManager"))?;
            let has = with_item(cf, |i, _| {
                let script = script_of(&shared.scripts, i).map_err(|e| not_ported(&e))?;
                Ok(has_tag(script, id))
            })?;
            ret_bool(cf, has)
        },
        // InventoryContainer.getInventory: `container` (an InventoryContainer only: other classes have no such method)
        "getInventory" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let u = item_arg(cf, 0)?;
            let o = u
                .as_any()
                .downcast_ref::<LoadedItemObject>()
                .ok_or_else(npe)?;
            let is_bag = with_item(cf, |i, _| Ok(matches!(i.kind, ItemKind::Container(_))))?;
            if !is_bag {
                return Err(not_ported(
                    "getInventory of an item that is not an InventoryContainer",
                ));
            }
            let b = o
                .bag
                .borrow_mut()
                .get_or_insert_with(|| {
                    Rc::new(BagContainerObject {
                        owner: o.owner.clone(),
                        index: o.index,
                    })
                })
                .clone();
            ret(cf, Object::Userdata(b))
        },
        _ => return None,
    })
}

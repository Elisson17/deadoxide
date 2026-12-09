//! zombie.inventory.InventoryItem of a player's loaded inventory as a Lua value: `ItemContainer.getItems` of the
//! player's inventory, with the methods the inventory page reads.
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::exposed_item_container::BagContainerObject;

use super::exposed_methods::{
    hash, npe, ret, ret_bool, ret_int, ret_str, type_error, want_args, ArrayListObject,
};
use super::exposed_player::{equipped_ids, script_of, IsoPlayerObject};
use super::exposer::JavaStatics;
use super::exposer::{class_named, Fail, Imp, JavaObject};
use crate::java_formatter::FormatArg;
use crate::se::krka::kahlua::vm::coroutine::FrameRef;
use crate::se::krka::kahlua::vm::object::{JavaClass, Object, Throwable, Userdata};
use crate::zombie::core::textures::texture::TextureRef;
use crate::zombie::inventory::inventory_item::{InventoryItem, ItemKind, ItemType};
use crate::zombie::inventory::item_picker_roll::{has_tag, script_complex};
use crate::zombie::scripting::item::Value;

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

/// zombie.core.textures.Texture.trygetTexture: getSharedTexture(name), else the file `media/textures/<name>.png`
/// (loaded through getSharedTexture's file branch; the double-dot check and the asset flags are not modelled).
fn try_get_texture(s: &Rc<JavaStatics>, name: &str) -> Result<Option<TextureRef>, Fail> {
    let client = s
        .state
        .client
        .borrow()
        .clone()
        .ok_or_else(|| not_ported("Texture before the startup"))?;
    let mut textures = client.textures.borrow_mut();
    if let Some(t) = textures.get_shared_texture(&client.fs, Some(name)) {
        return Ok(Some(t));
    }
    let mut file = format!("media/textures/{name}");
    if !name.ends_with(".png") {
        file.push_str(".png");
    }
    Ok(textures.get_shared_texture(&client.fs, Some(&file)))
}

/// InventoryItem.texture of a loaded item: `Texture.trygetTexture("Item_" + icon)`, else Question_On.png, both for
/// the classes whose constructor takes the texture name (Key, WeaponPart, InventoryContainer, Radio: the script's
/// icon, "None" by default) and for those taking the script's normalTexture (set the same way by the Icon parameter;
/// null without one). Clothing's tinted name and an IconsForTexture choice (`modelIndex`) are NOT PORTED.
fn texture(
    s: &Rc<JavaStatics>,
    item: &InventoryItem,
    class: &str,
) -> Result<Option<TextureRef>, Fail> {
    let client = s
        .state
        .client
        .borrow()
        .clone()
        .ok_or_else(|| not_ported("ScriptManager"))?;
    let shared = client
        .shared
        .get()
        .ok_or_else(|| not_ported("ScriptManager"))?;
    let script = script_of(&shared.scripts, item).map_err(|e| not_ported(&e))?;
    if matches!(
        item.item_type,
        ItemType::Clothing | ItemType::AlarmClockClothing
    ) {
        return Err(not_ported("InventoryItem.getTex of clothing"));
    }
    if script_complex(script, "iconsfortexture").is_some() {
        return Err(not_ported("InventoryItem.getTex with IconsForTexture"));
    }
    let icon = script_complex(script, "icon");
    let by_name = class.ends_with(".Key")
        || class.ends_with(".WeaponPart")
        || class.ends_with(".InventoryContainer")
        || class.ends_with(".Radio");
    let icon = match (icon, by_name) {
        (Some(i), _) => i.to_string(),
        (None, true) => "None".to_string(),
        (None, false) => return Ok(None),
    };
    if let Some(t) = try_get_texture(s, &format!("Item_{icon}"))? {
        return Ok(Some(t));
    }
    let mut textures = client.textures.borrow_mut();
    Ok(textures.get_shared_texture(&client.fs, Some("media/inventory/Question_On.png")))
}

/// InventoryItem.getName(null) for what the save and the script decide: the name (`name`, else `originalName`, the
/// script's translated display name), prefixed "Broken" or "Worn" through IGUI_ClothingNaming. A fluid container, a
/// remote control link, a vehicle part type, blood (Clothing, HandWeapon, a bag with a BloodLocation), sharpness, an
/// empty drainable or weapon part and an activated item are NOT PORTED.
fn item_name(s: &Rc<JavaStatics>, item: &InventoryItem) -> Result<String, Fail> {
    let client = s
        .state
        .client
        .borrow()
        .clone()
        .ok_or_else(|| not_ported("ScriptManager"))?;
    let shared = client
        .shared
        .get()
        .ok_or_else(|| not_ported("ScriptManager"))?;
    let script = script_of(&shared.scripts, item).map_err(|e| not_ported(&e))?;
    if script.contains_component("FluidContainer") || item.remote_control_id != -1 {
        return Err(not_ported(
            "InventoryItem.getName of a fluid container or a linked remote",
        ));
    }
    if !matches!(script.get("vehicleType"), Some(Value::I32(0)) | None) {
        return Err(not_ported("InventoryItem.getName of a vehicle part"));
    }
    let bloody_class = matches!(
        item.item_type,
        ItemType::Clothing | ItemType::AlarmClockClothing | ItemType::Weapon
    ) || item.item_type == ItemType::Container
        && script_complex(script, "bloodlocation").is_some();
    if bloody_class || script.has_components() {
        return Err(not_ported("InventoryItem.getName with blood or attributes"));
    }
    if matches!(item.item_type, ItemType::Drainable | ItemType::WeaponPart) {
        return Err(not_ported(
            "InventoryItem.getName of a drainable or weapon part",
        ));
    }
    if item.activated && matches!(script.get("activatedItem"), Some(Value::Bool(true))) {
        return Err(not_ported("InventoryItem.getName of an activated item"));
    }
    let fake = match &item.name {
        Some(n) => n.clone(),
        None => match script.get("displayName") {
            Some(Value::Str(Some(n))) => n.clone(),
            _ => item.full_type.clone(),
        },
    };
    let broken = item.broken.unwrap_or(false);
    let mut t = client.translator.borrow_mut();
    let mut prefix = String::new();
    if broken {
        prefix += &(t
            .get_text("Tooltip_broken", &[])
            .map_err(|e| not_ported(&e))?
            + ", ");
    } else if (item.condition as f32) < item.condition_max as f32 / 3.0f32 {
        prefix += &(t
            .get_text("IGUI_Name_Worn", &[])
            .map_err(|e| not_ported(&e))?
            + ", ");
    }
    if prefix.chars().count() > 2 {
        prefix = prefix.chars().take(prefix.chars().count() - 2).collect();
    }
    let prefix = crate::java::trim(&prefix).to_string();
    if prefix.is_empty() {
        return Ok(fake);
    }
    t.get_text(
        "IGUI_ClothingNaming",
        &[FormatArg::Str(prefix), FormatArg::Str(fake)],
    )
    .map_err(|e| not_ported(&e))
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
        // InventoryItem.getTex: getTexture (`texture`)
        "getTex" | "getTexture" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let u = item_arg(cf, 0)?;
            let class = u.class().name;
            let tex = with_item(cf, |i, _| texture(s, i, class))?;
            match tex {
                Some(t) => ret(cf, super::exposed_game::texture_object(s, &t)),
                None => ret(cf, Object::Nil),
            }
        },
        // InventoryItem.getName(): getName(null)
        "getName" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_item(cf, |i, _| item_name(s, i))?;
            ret_str(cf, Some(&v))
        },
        // InventoryItem.getVisual / getClothingItem: null for an item whose script names no ClothingItem and that is in
        // no hand (getAlternateModelName's hand replacements and the visual itself are NOT PORTED)
        "getVisual" | "getClothingItem" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let client = s
                .state
                .client
                .borrow()
                .clone()
                .ok_or_else(|| not_ported("ScriptManager"))?;
            let shared = client
                .shared
                .get()
                .ok_or_else(|| not_ported("ScriptManager"))?;
            let plain = with_item(cf, |i, p| {
                let script = script_of(&shared.scripts, i).map_err(|e| not_ported(&e))?;
                let player = p.player.borrow();
                let in_hand = equipped_ids(&player).contains(&i.id)
                    && !player.worn_items.iter().any(|(_, w)| {
                        player
                            .character
                            .saved_items
                            .get(*w)
                            .and_then(|o| o.as_ref())
                            .is_some_and(|x| x.id == i.id)
                    });
                Ok(!in_hand && matches!(script.get("clothingItem"), Some(Value::Str(None)) | None))
            })?;
            if !plain {
                return Err(not_ported(
                    "InventoryItem.getVisual of a clothing or held item",
                ));
            }
            ret(cf, Object::Nil)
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

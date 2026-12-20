//! zombie.inventory.InventoryItem of a player's loaded inventory as a Lua value: `ItemContainer.getItems` of the
//! player's inventory, with the methods the inventory page reads.
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::exposed_item_container::BagContainerObject;

use super::exposed_methods::{
    hash, int_arg, npe, ret, ret_bool, ret_float, ret_int, ret_str, type_error, want_args,
    ArrayListObject,
};
use super::exposed_player::{equipped_ids, script_of, IsoPlayerObject};
use super::exposer::JavaStatics;
use super::exposer::{class_named, Fail, Imp, JavaObject};
use crate::java_formatter::FormatArg;
use crate::se::krka::kahlua::vm::coroutine::FrameRef;
use crate::se::krka::kahlua::vm::object::{JavaClass, Object, Throwable, Userdata};
use crate::zombie::core::textures::texture::TextureRef;
use crate::zombie::inventory::inventory_item::{InventoryItem, ItemKind, ItemType};
use crate::zombie::inventory::item_container::ItemContainer;
use crate::zombie::inventory::item_picker_roll::{has_tag, script_complex, script_int, script_str};
use crate::zombie::inventory::types::clothing::ClothingSave;
use crate::zombie::scripting::item::{Item, Value};

const INVENTORY_ITEM: &str = "zombie.inventory.InventoryItem";

/// An item of a player's inventory: `path[0]` indexes `inventory.items`, each further index the inner container's
/// `items` of the bag before it.
pub struct LoadedItemObject {
    pub owner: Weak<IsoPlayerObject>,
    pub path: Vec<usize>,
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
                item_at(&p.character.inventory.items, &self.path).map(|i| i.full_type.clone())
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
pub fn category(class: &str) -> &'static str {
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

/// The item at `path` (see LoadedItemObject) in `items`.
pub fn item_at<'a>(items: &'a [InventoryItem], path: &[usize]) -> Option<&'a InventoryItem> {
    let (first, rest) = path.split_first()?;
    let mut item = items.get(*first)?;
    for i in rest {
        let ItemKind::Container(bag) = &item.kind else {
            return None;
        };
        item = bag.container.items.get(*i)?;
    }
    Some(item)
}

/// `item_at` for writing.
fn item_at_mut<'a>(items: &'a mut [InventoryItem], path: &[usize]) -> Option<&'a mut InventoryItem> {
    let (first, rest) = path.split_first()?;
    let mut item = items.get_mut(*first)?;
    for i in rest {
        let ItemKind::Container(bag) = &mut item.kind else {
            return None;
        };
        item = bag.container.items.get_mut(*i)?;
    }
    Some(item)
}

/// Runs `f` on the receiver's item, writable.
fn with_item_mut<R>(cf: &FrameRef, f: impl FnOnce(&mut InventoryItem) -> R) -> Result<R, Fail> {
    let u = item_arg(cf, 0)?;
    let o = u
        .as_any()
        .downcast_ref::<LoadedItemObject>()
        .ok_or_else(npe)?;
    let p = o.owner.upgrade().ok_or_else(npe)?;
    let mut player = p.player.borrow_mut();
    let item = item_at_mut(&mut player.character.inventory.items, &o.path).ok_or_else(npe)?;
    Ok(f(item))
}

/// The inner container of the bag at `path` in `items`.
pub fn bag_at_mut<'a>(
    items: &'a mut [InventoryItem],
    path: &[usize],
) -> Option<&'a mut ItemContainer> {
    let (first, rest) = path.split_first()?;
    let ItemKind::Container(bag) = &mut items.get_mut(*first)?.kind else {
        return None;
    };
    let mut c = &mut bag.container;
    for i in rest {
        let ItemKind::Container(bag) = &mut c.items.get_mut(*i)?.kind else {
            return None;
        };
        c = &mut bag.container;
    }
    Some(c)
}

/// ItemContainer.getItems of the player's inventory (`path` empty) or of the inner container of the bag at `path`:
/// its `items` list (one list per container, made on the first call).
pub fn list_for(p: &Rc<IsoPlayerObject>, path: &[usize]) -> Result<Rc<ArrayListObject>, Fail> {
    if let Some(l) = p.inventory.lists.borrow().get(path) {
        return Ok(l.clone());
    }
    let mut v = Vec::new();
    {
        let player = p.player.borrow();
        let items: &[InventoryItem] = if path.is_empty() {
            &player.character.inventory.items
        } else {
            match item_at(&player.character.inventory.items, path) {
                Some(InventoryItem {
                    kind: ItemKind::Container(bag),
                    ..
                }) => &bag.container.items,
                _ => return Err(npe()),
            }
        };
        for (index, item) in items.iter().enumerate() {
            let mut item_path = path.to_vec();
            item_path.push(index);
            v.push(Object::Userdata(Rc::new(LoadedItemObject {
                owner: Rc::downgrade(p),
                path: item_path,
                class: class_named(class_of(item.item_type)?),
                bag: RefCell::new(None),
            })));
        }
    }
    let l = Rc::new(ArrayListObject(RefCell::new(v)));
    p.inventory
        .lists
        .borrow_mut()
        .insert(path.to_vec(), l.clone());
    Ok(l)
}

/// ItemContainer.getItems of a player's inventory.
pub fn items_list(p: &Rc<IsoPlayerObject>) -> Result<Rc<ArrayListObject>, Fail> {
    list_for(p, &[])
}

/// The Lua object of the item at `path`: the one its container's list holds.
pub fn item_object(p: &Rc<IsoPlayerObject>, path: &[usize]) -> Result<Object, Fail> {
    let (last, parent) = path.split_last().ok_or_else(npe)?;
    let l = list_for(p, parent)?;
    let o = l.0.borrow().get(*last).cloned().ok_or_else(npe)?;
    Ok(o)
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
    let item = item_at(&player.character.inventory.items, &o.path).ok_or_else(npe)?;
    f(item, &p)
}

/// Runs `f` on the receiver's item and its script.
fn with_script<R>(
    s: &Rc<JavaStatics>,
    cf: &FrameRef,
    f: impl FnOnce(&InventoryItem, &Item) -> Result<R, Fail>,
) -> Result<R, Fail> {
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
    with_item(cf, |i, _| {
        let script = script_of(&shared.scripts, i).map_err(|e| not_ported(&e))?;
        f(i, script)
    })
}

/// IsoGameCharacter.isEquipped(item): worn (`wornItems.contains`) or in a hand.
pub fn is_equipped(p: &IsoPlayerObject, cf: &FrameRef, i: i32) -> Result<bool, Fail> {
    let u = item_arg(cf, i)?;
    let o = u
        .as_any()
        .downcast_ref::<LoadedItemObject>()
        .ok_or_else(npe)?;
    let player = p.player.borrow();
    let Some(item) = item_at(&player.character.inventory.items, &o.path) else {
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
/// null without one). Clothing (and AlarmClockClothing) take `"Item_" + icon.replace(".png", "") + col`, `col`
/// empty since no installed script has palette choices; then InventoryItem.synchWithVisual (run by Clothing.load)
/// replaces it with `IconsForTexture[modelIndex]` when the item has a model index. The IconsForTexture choice of
/// the other classes is NOT PORTED.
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
        // InventoryItem.synchWithVisual: `getIconsForTexture().get(modelIndex)` (each piece trimmed by DoParam)
        if item.model_index != -1 {
            if let Some(icons) = script_complex(script, "iconsfortexture") {
                let icons: Vec<&str> = crate::java::split_char(icons, ';')
                    .into_iter()
                    .map(crate::java::trim)
                    .collect();
                let icon = usize::try_from(item.model_index)
                    .ok()
                    .and_then(|i| icons.get(i).copied())
                    .ok_or_else(|| {
                        not_ported("IconsForTexture.get(modelIndex) out of range")
                    })?;
                if !crate::zombie::util::string_utils::is_null_or_whitespace(Some(icon)) {
                    if let Some(t) = try_get_texture(s, &format!("Item_{icon}"))? {
                        return Ok(Some(t));
                    }
                    let mut textures = client.textures.borrow_mut();
                    return Ok(textures
                        .get_shared_texture(&client.fs, Some("media/inventory/Question_On.png")));
                }
            }
        }
        // Clothing(module, name, type, "Item_" + icon.replace(".png", "") + col, ...): InventoryItem(String tex)
        let icon = script_complex(script, "icon").unwrap_or("None").replace(".png", "");
        if let Some(t) = try_get_texture(s, &format!("Item_{icon}"))? {
            return Ok(Some(t));
        }
        let mut textures = client.textures.borrow_mut();
        return Ok(textures.get_shared_texture(&client.fs, Some("media/inventory/Question_On.png")));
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

/// zombie.characters.IsoGameCharacter.isKnownPoison(InventoryItem). PLACEHOLDER: false for a Food with poison power (the
/// herbalist recipe, the Cooking level and `addedPoisonBy` are not read).
pub(super) fn is_known_poison(s: &Rc<JavaStatics>, cf: &FrameRef, i: i32) -> Result<bool, Fail> {
    let client = s.state.client.borrow().clone();
    let shared = client
        .as_ref()
        .and_then(|c| c.shared.get())
        .ok_or_else(|| not_ported("ScriptManager"))?;
    let u = item_arg(cf, i)?;
    let o = u
        .as_any()
        .downcast_ref::<LoadedItemObject>()
        .ok_or_else(npe)?;
    let p = o.owner.upgrade().ok_or_else(npe)?;
    let player = p.player.borrow();
    let item = item_at(&player.character.inventory.items, &o.path).ok_or_else(npe)?;
    let script = script_of(&shared.scripts, item).map_err(|e| not_ported(&e))?;
    Ok(!has_tag(script, "base:nodetect") && has_tag(script, "base:showpoison"))
}

/// What UIElement.DrawItemIcon draws of item `u`: `getTex()` and its colour, white under a colour mask. PLACEHOLDER: the
/// colour mask and the fluid mask over the icon are not drawn.
pub(super) fn item_icon(
    s: &Rc<JavaStatics>,
    u: &Rc<dyn Userdata>,
) -> Result<(Option<TextureRef>, [f64; 3]), Fail> {
    let o = u
        .as_any()
        .downcast_ref::<LoadedItemObject>()
        .ok_or_else(|| not_ported("UIElement.DrawItemIcon of this item"))?;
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
    let p = o.owner.upgrade().ok_or_else(npe)?;
    let player = p.player.borrow();
    let item = item_at(&player.character.inventory.items, &o.path).ok_or_else(npe)?;
    let script = script_of(&shared.scripts, item).map_err(|e| not_ported(&e))?;
    let col = if script_complex(script, "iconcolormask").is_some() {
        [1.0; 3]
    } else {
        [item.col[0], item.col[1], item.col[2]].map(f64::from)
    };
    Ok((texture(s, item, u.class().name)?, col))
}

/// InventoryItem.getName(null) for what the save and the script decide: the name (`name`, else `originalName`, the
/// script's translated display name), prefixed "Broken" or "Worn" through IGUI_ClothingNaming. A fluid container, a
/// remote control link, a vehicle part type, blood (Clothing, HandWeapon, a bag with a BloodLocation), sharpness, an
/// empty drainable or weapon part and an activated item are NOT PORTED.
/// `name`: the saved one, else `originalName` (the script's translated display name).
fn display_name(item: &InventoryItem, script: &Item) -> String {
    match &item.name {
        Some(n) => n.clone(),
        None => match script.get("displayName") {
            Some(Value::Str(Some(n))) => n.clone(),
            _ => item.full_type.clone(),
        },
    }
}

/// zombie.inventory.types.Clothing.getName: Dirty (`dirtyness > 15`), Bloody (`bloodLevel > 25`), Soaked
/// (`wetness >= 100`) or Wet (`> 25`), Broken or Worn (`condition < conditionMax / 3`), joined through
/// IGUI_ClothingNaming (the fields as loaded; a fluid container was refused above).
fn clothing_name(
    client: &crate::zombie::game_window::ClientStartup,
    item: &InventoryItem,
    c: &ClothingSave,
    name: String,
) -> Result<String, Fail> {
    let mut t = client.translator.borrow_mut();
    let mut text = |k: &str| t.get_text(k, &[]).map_err(|e| not_ported(&e));
    let mut prefix = String::new();
    if c.dirtyness.unwrap_or(0.0) > 15.0f32 {
        prefix += &(text("IGUI_ClothingName_Dirty")? + ", ");
    }
    if c.blood_level.unwrap_or(0.0) > 25.0f32 {
        prefix += &(text("IGUI_ClothingName_Bloody")? + ", ");
    }
    if c.wetness >= 100.0f32 {
        prefix += &(text("IGUI_ClothingName_Soaked")? + ", ");
    } else if c.wetness > 25.0f32 {
        prefix += &(text("IGUI_ClothingName_Wet")? + ", ");
    }
    if item.broken.unwrap_or(false) {
        prefix += &(text("Tooltip_Clothing_broken")? + ", ");
    } else if (item.condition as f32) < item.condition_max as f32 / 3.0f32 {
        prefix += &(text("IGUI_ClothingName_Worn")? + ", ");
    }
    finish_name(&mut t, prefix, name)
}

/// The end of getName: `prefix` without its last ", ", trimmed; the name alone, or IGUI_ClothingNaming(prefix, name).
fn finish_name(
    t: &mut crate::zombie::core::translator::Translator,
    mut prefix: String,
    name: String,
) -> Result<String, Fail> {
    if prefix.chars().count() > 2 {
        prefix = prefix.chars().take(prefix.chars().count() - 2).collect();
    }
    let prefix = crate::java::trim(&prefix).to_string();
    if prefix.is_empty() {
        return Ok(name);
    }
    t.get_text(
        "IGUI_ClothingNaming",
        &[FormatArg::Str(prefix), FormatArg::Str(name)],
    )
    .map_err(|e| not_ported(&e))
}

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
    if let ItemKind::Clothing(c, _) = &item.kind {
        return clothing_name(&client, item, c, display_name(item, script));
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
    let fake = display_name(item, script);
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
    finish_name(&mut t, prefix, fake)
}

/// The Lua object of the item at index `saved` of the player's `saved_items` (worn and hand indexes point there): the
/// same object getItems lists (`inventory.items` is `saved_items` without the uncreatable ones).
pub fn saved_item_object(p: &Rc<IsoPlayerObject>, saved: usize) -> Result<Object, Fail> {
    let index = {
        let player = p.player.borrow();
        let saved_items = &player.character.saved_items;
        if saved_items.get(saved).is_none_or(|o| o.is_none()) {
            return Ok(Object::Nil);
        }
        saved_items[..saved].iter().filter(|o| o.is_some()).count()
    };
    let l = items_list(p)?;
    let o = l.0.borrow().get(index).cloned().ok_or_else(npe)?;
    Ok(o)
}

const WORN_ITEMS: &str = "zombie.characters.WornItems.WornItems";
const WORN_ITEM: &str = "zombie.characters.WornItems.WornItem";

/// zombie.characters.WornItems.WornItems as a Lua value.
pub enum WornItemsObject {
    Player(Weak<IsoPlayerObject>),
    /// The main-menu descriptor's clothing slots and the item visuals which drive its preview.
    Descriptor(MenuWornItems),
}

impl Userdata for WornItemsObject {
    fn class(&self) -> &'static JavaClass {
        class_named(WORN_ITEMS)
    }
    fn java_to_string(&self) -> String {
        format!("{WORN_ITEMS}@{:x}", hash(self))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// The `index`-th WornItem of a player's wornItems (a new Lua object for each `get`; the original hands out the
/// list's own WornItem, which the inventory page only reads).
pub struct WornItemObject {
    pub owner: Weak<IsoPlayerObject>,
    pub index: usize,
}

impl Userdata for WornItemObject {
    fn class(&self) -> &'static JavaClass {
        class_named(WORN_ITEM)
    }
    fn java_to_string(&self) -> String {
        format!("{WORN_ITEM}@{:x}", hash(self))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

fn worn_owner(cf: &FrameRef) -> Result<Rc<IsoPlayerObject>, Fail> {
    let Object::Userdata(u) = cf.get(0) else {
        return Err(npe());
    };
    let o = u
        .as_any()
        .downcast_ref::<WornItemsObject>()
        .ok_or_else(npe)?;
    match o {
        WornItemsObject::Player(owner) => owner.upgrade().ok_or_else(npe),
        WornItemsObject::Descriptor(_) => Err(npe()),
    }
}

type MenuWornItems = Rc<
    RefCell<
        Vec<(
            crate::zombie::scripting::objects::resource_location::ResourceLocation,
            Rc<super::exposed_boot::MenuClothingItemObject>,
        )>,
    >,
>;

fn menu_worn_items(cf: &FrameRef) -> Option<MenuWornItems> {
    let Object::Userdata(value) = cf.get(0) else {
        return None;
    };
    match value.as_any().downcast_ref::<WornItemsObject>()? {
        WornItemsObject::Descriptor(items) => Some(Rc::clone(items)),
        WornItemsObject::Player(_) => None,
    }
}

fn worn_items_method(name: &str) -> Option<Imp> {
    Some(match name {
        "size" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            if let Some(items) = menu_worn_items(cf) {
                return ret_int(cf, items.borrow().len() as i32);
            }
            let p = worn_owner(cf)?;
            let len = p.player.borrow().worn_items.len() as i32;
            ret_int(cf, len)
        },
        "isEmpty" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            if let Some(items) = menu_worn_items(cf) {
                return ret_bool(cf, items.borrow().is_empty());
            }
            let p = worn_owner(cf)?;
            let empty = p.player.borrow().worn_items.is_empty();
            ret_bool(cf, empty)
        },
        // WornItems.get(int): `items.get(index)` (ArrayList's IndexOutOfBoundsException)
        "get" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let i = int_arg(cf, 1)?;
            if menu_worn_items(cf).is_some() {
                return Err(
                    Throwable::runtime("not ported: WornItems.get on a menu descriptor").into(),
                );
            }
            let p = worn_owner(cf)?;
            let len = p.player.borrow().worn_items.len();
            match usize::try_from(i) {
                Ok(index) if index < len => ret(
                    cf,
                    Object::Userdata(Rc::new(WornItemObject {
                        owner: Rc::downgrade(&p),
                        index,
                    })),
                ),
                _ => Err(Throwable::Java {
                    class: "java.lang.IndexOutOfBoundsException",
                    message: Some(format!("Index {i} out of bounds for length {len}")),
                }
                .into()),
            }
        },
        // WornItems.getItemByIndex(int): the item of `items.get(index)` in range, else null
        "getItemByIndex" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let i = int_arg(cf, 1)?;
            if menu_worn_items(cf).is_some() {
                return Err(Throwable::runtime(
                    "not ported: WornItems.getItemByIndex on a menu descriptor",
                )
                .into());
            }
            let p = worn_owner(cf)?;
            let saved = {
                let player = p.player.borrow();
                usize::try_from(i)
                    .ok()
                    .and_then(|i| player.worn_items.get(i))
                    .map(|(_, s)| *s)
            };
            match saved {
                Some(saved) => {
                    let item = saved_item_object(&p, saved)?;
                    ret(cf, item)
                }
                None => ret(cf, Object::Nil),
            }
        },
        "clear" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let items = menu_worn_items(cf).ok_or_else(|| {
                Throwable::runtime("not ported: clearing player WornItems through this facade")
            })?;
            items.borrow_mut().clear();
            Ok(0)
        },
        "getItemVisuals" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            if menu_worn_items(cf).is_some_and(|items| items.borrow().is_empty()) {
                return Ok(0);
            }
            Err(
                Throwable::runtime("not ported: Lua WornItems.getItemVisuals on a populated list")
                    .into(),
            )
        },
        _ => return None,
    })
}

fn worn_item_method(name: &str) -> Option<Imp> {
    Some(match name {
        "getItem" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            let o = u
                .as_any()
                .downcast_ref::<WornItemObject>()
                .ok_or_else(npe)?;
            let p = o.owner.upgrade().ok_or_else(npe)?;
            let saved = p
                .player
                .borrow()
                .worn_items
                .get(o.index)
                .map(|(_, i)| *i)
                .ok_or_else(npe)?;
            let item = saved_item_object(&p, saved)?;
            ret(cf, item)
        },
        _ => return None,
    })
}

pub fn instance_method(class: &str, name: &str) -> Option<Imp> {
    if class == WORN_ITEMS {
        return worn_items_method(name);
    }
    if class == WORN_ITEM {
        return worn_item_method(name);
    }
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
        // GameEntity.getFluidContainer: the FluidContainer component. PLACEHOLDER: null for an item that has one too
        // (component 2 of the save, not loaded), so a bottle shows no fluid.
        "getFluidContainer" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            with_item(cf, |_, _| Ok(()))?;
            ret(cf, Object::Nil)
        },
        // InventoryItem.isBroken / isFavorite: `broken`, `favorite`
        "isBroken" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let b = with_item(cf, |i, _| Ok(i.broken.unwrap_or(false)))?;
            ret_bool(cf, b)
        },
        "isFavorite" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let b = with_item(cf, |i, _| Ok(i.favorite))?;
            ret_bool(cf, b)
        },
        // InventoryItem.IsLiterature: Literature's override is true
        "IsLiterature" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let b = with_item(cf, |i, _| Ok(i.item_type == ItemType::Literature))?;
            ret_bool(cf, b)
        },
        // InventoryItem.hasModData: `table != null && !table.isEmpty()`
        "hasModData" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let b = with_item(cf, |i, _| {
                Ok(i.table.as_ref().is_some_and(|t| !t.entries.is_empty()))
            })?;
            ret_bool(cf, b)
        },
        // InventoryItem.getModData. PLACEHOLDER: a copy of the saved table, so what the Lua writes in it is lost
        "getModData" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let t = with_item(cf, |i, _| {
                Ok(i.table.as_ref().map_or_else(
                    crate::se::krka::kahlua::j2se::kahlua_table_impl::KahluaTableImpl::new_ref,
                    |t| t.to_live(),
                ))
            })?;
            ret(cf, Object::Table(t))
        },
        // Literature.getSkillTrained / getMaxLevelTrained (`lvlSkillTrained + numLevelsTrained - 1`), the script's
        "getSkillTrained" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let t = with_script(s, cf, |_, i| {
                Ok(script_str(i, "skillTrained").unwrap_or_default().to_string())
            })?;
            ret_str(cf, Some(&t))
        },
        "getMaxLevelTrained" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_script(s, cf, |_, i| {
                Ok(script_int(i, "lvlSkillTrained") + script_int(i, "numLevelsTrained") - 1)
            })?;
            ret_int(cf, v)
        },
        "getNumberOfPages" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_item(cf, |i, _| match &i.kind {
                ItemKind::Literature(l) => Ok(l.number_of_pages),
                _ => Err(not_ported("getNumberOfPages of an item that is no Literature")),
            })?;
            ret_int(cf, v)
        },
        // Literature.getLearnedRecipes. PLACEHOLDER: always null, so a read magazine shows no tick
        "getLearnedRecipes" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            with_item(cf, |_, _| Ok(()))?;
            ret(cf, Object::Nil)
        },
        // InventoryItem.hasBeenSeen / hasBeenHeard: false without recorded media. PLACEHOLDER: false with it too
        // (RecordedMedia.hasListenedToAll)
        "hasBeenSeen" | "hasBeenHeard" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            with_item(cf, |_, _| Ok(()))?;
            ret_bool(cf, false)
        },
        // InventoryItem.isNoRecipes / isFavouriteRecipeInput. PLACEHOLDER: false (no recipe preference is kept yet)
        // isUnwanted reads the player's mod data: PLACEHOLDER false too
        "isNoRecipes" | "isFavouriteRecipeInput" | "isUnwanted" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            with_item(cf, |_, _| Ok(()))?;
            ret_bool(cf, false)
        },
        // Clothing.updateWetness. PLACEHOLDER: nothing (the world scene's own inventory dries the clothes)
        "updateWetness" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            with_item(cf, |_, _| Ok(()))?;
            Ok(0)
        },
        // InventoryItem.getItemHeat / getInvHeat (`1 - itemHeat`) / getMeltingTime: the unsaved fields' defaults
        // (InventoryItem.update, which warms an item, does not run in the session)
        "getItemHeat" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            with_item(cf, |_, _| Ok(()))?;
            ret_float(cf, 1.0)
        },
        // getJobDelta: `jobDelta`, moved only by timed actions, which the session does not run
        "getInvHeat" | "getMeltingTime" | "getJobDelta" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            with_item(cf, |_, _| Ok(()))?;
            ret_float(cf, 0.0)
        },
        // InventoryItem.getWorldItem: `worldItem`, null for an item in an inventory
        "getWorldItem" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            with_item(cf, |_, _| Ok(()))?;
            ret(cf, Object::Nil)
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
        // InventoryItem.getAttachedSlot / getAttachedSlotType / getAttachedToModel and their setters: the fields
        "getAttachedSlot" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_item(cf, |i, _| Ok(i.attached_slot))?;
            ret_int(cf, v)
        },
        "getAttachedSlotType" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_item(cf, |i, _| Ok(i.attached_slot_type.clone()))?;
            ret_str(cf, v.as_deref())
        },
        "getAttachedToModel" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_item(cf, |i, _| Ok(i.attached_to_model.clone()))?;
            ret_str(cf, v.as_deref())
        },
        "setAttachedSlot" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let v = int_arg(cf, 1)?;
            with_item_mut(cf, |i| i.attached_slot = v)?;
            Ok(0)
        },
        "setAttachedSlotType" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let v = super::exposed_methods::string_arg(cf, 1)?;
            with_item_mut(cf, |i| i.attached_slot_type = v)?;
            Ok(0)
        },
        "setAttachedToModel" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let v = super::exposed_methods::string_arg(cf, 1)?;
            with_item_mut(cf, |i| i.attached_to_model = v)?;
            Ok(0)
        },
        // InventoryItem.getAttachmentsProvided: the script's `attachmentsProvided` (Item.DoParam:
        // `val.split(";")`, the last such parameter; Item.InstanceItem hands the list over), null without one.
        // PLACEHOLDER in identity: a new list per call (the original shares the script's one list)
        "getAttachmentsProvided" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let client = s.state.client.borrow().clone();
            let shared = client
                .as_ref()
                .and_then(|c| c.shared.get())
                .ok_or_else(|| not_ported("ScriptManager"))?;
            let list = with_item(cf, |i, _| {
                let script = script_of(&shared.scripts, i).map_err(|e| not_ported(&e))?;
                Ok(script_complex(script, "attachmentsprovided").map(|v| {
                    crate::java::split_char(v, ';')
                        .into_iter()
                        .map(Object::str)
                        .collect::<Vec<_>>()
                }))
            })?;
            match list {
                Some(v) => ret(cf, Object::Userdata(Rc::new(ArrayListObject(RefCell::new(v))))),
                None => ret(cf, Object::Nil),
            }
        },
        // InventoryItem.getAttachmentReplacement: the script's `attachmentReplacement` (`val.trim()`)
        "getAttachmentReplacement" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let client = s.state.client.borrow().clone();
            let shared = client
                .as_ref()
                .and_then(|c| c.shared.get())
                .ok_or_else(|| not_ported("ScriptManager"))?;
            let v = with_item(cf, |i, _| {
                let script = script_of(&shared.scripts, i).map_err(|e| not_ported(&e))?;
                Ok(match script.get("attachmentReplacement") {
                    Some(Value::Str(v)) => v.clone(),
                    _ => None,
                })
            })?;
            ret_str(cf, v.as_deref())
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
        // InventoryItem.getName() and getName(IsoPlayer): neither InventoryItem's nor Clothing's body reads the player
        "getName" => |s, _, cf, n| {
            if n != 1 && n != 2 {
                want_args(n, true, 0)?;
            }
            let v = with_item(cf, |i, _| item_name(s, i))?;
            ret_str(cf, Some(&v))
        },
        // InventoryItem.isHidden: `scriptItem.isHidden()` (the Hidden parameter)
        "isHidden" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let hidden = with_script(s, cf, |_, script| {
                Ok(matches!(script.get("hidden"), Some(Value::Bool(true))))
            })?;
            ret_bool(cf, hidden)
        },
        // InventoryItem.IsFood: false; Food's true
        "IsFood" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let food = with_item(cf, |i, _| Ok(i.item_type == ItemType::Food))?;
            ret_bool(cf, food)
        },
        // InventoryItem.getDisplayCategory: `displayCategory`, the script's DisplayCategory (InstanceItem)
        "getDisplayCategory" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let c = with_script(s, cf, |_, script| {
                Ok(match script.get("displayCategory") {
                    Some(Value::Str(c)) => c.clone(),
                    _ => None,
                })
            })?;
            ret_str(cf, c.as_deref())
        },
        // InventoryItem.getUnequippedWeight: getActualWeight + getContentsWeight
        "getUnequippedWeight" => |s, _, cf, n| {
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
            let w = with_item(cf, |i, _| {
                super::exposed_player::unequipped_weight(&shared.scripts, i)
                    .map_err(|e| not_ported(&e))
            })?;
            ret_float(cf, w)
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
                        path: o.path.clone(),
                    })
                })
                .clone();
            ret(cf, Object::Userdata(b))
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zombie::inventory::inventory_item::ItemTemplate;
    use crate::zombie::inventory::types::InventoryContainerSave;

    fn item(full_type: &str, inside: Option<Vec<InventoryItem>>) -> InventoryItem {
        let t = ItemTemplate {
            full_type: full_type.into(),
            item_type: if inside.is_some() {
                ItemType::Container
            } else {
                ItemType::Normal
            },
            condition_max: 10,
            base_hunger: 0.0,
        };
        let mut i = InventoryItem::new(0, -1, t);
        if let Some(items) = inside {
            i.kind = ItemKind::Container(Box::new(InventoryContainerSave {
                weight_reduction: 0,
                container: ItemContainer {
                    items,
                    ..ItemContainer::default()
                },
            }));
        }
        i
    }

    #[test]
    fn paths_walk_into_bags() {
        // inventory: [Apple, Bag[Key, Pouch[Coin]]]
        let pouch = item("Base.Pouch", Some(vec![item("Base.Coin", None)]));
        let bag = item("Base.Bag", Some(vec![item("Base.Key", None), pouch]));
        let mut inv = vec![item("Base.Apple", None), bag];
        let at = |inv: &[InventoryItem], p: &[usize]| item_at(inv, p).map(|i| i.full_type.clone());
        assert_eq!(at(&inv, &[0]).as_deref(), Some("Base.Apple"));
        assert_eq!(at(&inv, &[1, 0]).as_deref(), Some("Base.Key"));
        assert_eq!(at(&inv, &[1, 1, 0]).as_deref(), Some("Base.Coin"));
        // through a non-bag, past the end, or the empty path: nothing
        assert_eq!(at(&inv, &[0, 0]), None);
        assert_eq!(at(&inv, &[1, 2]), None);
        assert_eq!(at(&inv, &[]), None);
        // the inner container of a bag at a path
        assert_eq!(
            bag_at_mut(&mut inv, &[1, 1]).map(|c| c.items.len()),
            Some(1)
        );
        assert_eq!(bag_at_mut(&mut inv, &[1]).map(|c| c.items.len()), Some(2));
        assert!(bag_at_mut(&mut inv, &[0]).is_none());
    }
}

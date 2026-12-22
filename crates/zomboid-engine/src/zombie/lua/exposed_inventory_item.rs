//! zombie.inventory.InventoryItem of a player's loaded inventory as a Lua value: `ItemContainer.getItems` of the
//! player's inventory, with the methods the inventory page reads.
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::exposed_item_container::{BagContainerObject, MapContainerObject};

use super::exposed_methods::{
    hash, int_arg, npe, ret, ret_bool, ret_float, ret_int, ret_str, type_error, want_args,
    ArrayListObject,
};
use super::exposed_player::{equipped_ids, script_of, IsoPlayerObject};
use super::exposer::JavaStatics;
use super::exposer::{class_named, Fail, Imp, JavaObject};
use crate::java_formatter::FormatArg;
use crate::java_nio::{read_string, BitHeaderRead, ByteBuffer, HeaderSize};
use crate::se::krka::kahlua::vm::coroutine::FrameRef;
use crate::se::krka::kahlua::vm::object::{JavaClass, Object, Throwable, Userdata};
use crate::zombie::core::textures::texture::TextureRef;
use crate::zombie::inventory::inventory_item::{InventoryItem, ItemKind, ItemType};
use crate::zombie::inventory::item_container::ItemContainer;
use crate::zombie::inventory::item_picker_roll::{
    has_tag, script_complex, script_float, script_int, script_str,
};
use crate::zombie::inventory::types::clothing::ClothingSave;
use crate::zombie::scripting::item::{Item, Value};

const INVENTORY_ITEM: &str = "zombie.inventory.InventoryItem";

/// The Lua lists of a container and of the bags in it, by path (see LoadedItemObject), made by the first getItems.
pub type ItemLists = RefCell<std::collections::HashMap<Vec<usize>, Rc<ArrayListObject>>>;

/// The outermost container an item or a bag lies in: a player's inventory, the container of a map object, or none (a
/// floor item, one just made or taken out: it holds itself).
#[derive(Clone)]
pub enum ItemsRoot {
    Player(Weak<IsoPlayerObject>),
    Map(Weak<MapContainerObject>),
    Loose(Rc<super::item_place::LooseItem>),
}

impl ItemsRoot {
    pub fn same(&self, other: &ItemsRoot) -> bool {
        match (self, other) {
            (ItemsRoot::Player(a), ItemsRoot::Player(b)) => a.ptr_eq(b),
            (ItemsRoot::Map(a), ItemsRoot::Map(b)) => a.ptr_eq(b),
            (ItemsRoot::Loose(a), ItemsRoot::Loose(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
    /// Runs `f` on the root container and its player (None for a map object's).
    pub fn read<R>(
        &self,
        f: impl FnOnce(&ItemContainer, Option<&IsoPlayerObject>) -> Result<R, Fail>,
    ) -> Result<R, Fail> {
        match self {
            ItemsRoot::Player(p) => {
                let p = p.upgrade().ok_or_else(npe)?;
                let player = p.player.borrow();
                f(&player.character.inventory, Some(&p))
            }
            ItemsRoot::Map(m) => {
                let m = m.upgrade().ok_or_else(npe)?;
                let c = m.c.borrow();
                f(&c, None)
            }
            ItemsRoot::Loose(l) => f(&l.c.borrow(), None),
        }
    }
    pub fn write<R>(&self, f: impl FnOnce(&mut ItemContainer) -> R) -> Result<R, Fail> {
        match self {
            ItemsRoot::Player(p) => {
                let p = p.upgrade().ok_or_else(npe)?;
                let mut player = p.player.borrow_mut();
                Ok(f(&mut player.character.inventory))
            }
            ItemsRoot::Map(m) => {
                let m = m.upgrade().ok_or_else(npe)?;
                let mut c = m.c.borrow_mut();
                Ok(f(&mut c))
            }
            ItemsRoot::Loose(l) => Ok(f(&mut l.c.borrow_mut())),
        }
    }
    pub(super) fn lists<R>(&self, f: impl FnOnce(&ItemLists) -> R) -> Result<R, Fail> {
        match self {
            ItemsRoot::Player(p) => Ok(f(&p.upgrade().ok_or_else(npe)?.inventory.lists)),
            ItemsRoot::Map(m) => Ok(f(&m.upgrade().ok_or_else(npe)?.lists)),
            ItemsRoot::Loose(l) => Ok(f(&l.lists)),
        }
    }
    /// The root container's own Lua value (None: a loose item lies in none).
    pub fn container(&self) -> Result<Option<Rc<dyn Userdata>>, Fail> {
        Ok(match self {
            ItemsRoot::Player(p) => Some(p.upgrade().ok_or_else(npe)?.inventory.clone()),
            ItemsRoot::Map(m) => Some(m.upgrade().ok_or_else(npe)?),
            ItemsRoot::Loose(_) => None,
        })
    }
}

/// Where an item lies: `path[0]` indexes the `items` of `owner`'s container, each further index the inner container's
/// `items` of the bag before it.
#[derive(Clone)]
pub struct Place {
    pub owner: ItemsRoot,
    pub path: Vec<usize>,
}

/// An InventoryItem as a Lua value: the same one wherever the item moves (`item_place`).
pub struct LoadedItemObject {
    pub place: RefCell<Place>,
    class: &'static JavaClass,
    /// InventoryContainer.container as a Lua value (one object, as the field is one ItemContainer)
    bag: RefCell<Option<Weak<BagContainerObject>>>,
    /// `container` when it is one made from Lua (the loot window's floor container), which only lists the item
    pub listed: RefCell<Option<Weak<super::exposed_item_container::ContainerObject>>>,
    /// `worldItem`: the map object it is the floor item of
    pub world_item: RefCell<Option<Weak<super::exposed_player::MapObjectObject>>>,
    /// `container` was set to null while the item stayed in the container's list (ItemContainer.Remove(String))
    pub no_container: std::cell::Cell<bool>,
    /// `jobType` and `jobDelta`: what a timed action shows on the item (not saved)
    pub job_type: RefCell<Option<String>>,
    pub job_delta: std::cell::Cell<f32>,
}

impl LoadedItemObject {
    pub(super) fn new(
        owner: ItemsRoot,
        path: Vec<usize>,
        t: ItemType,
    ) -> Result<LoadedItemObject, Fail> {
        Ok(LoadedItemObject {
            place: RefCell::new(Place { owner, path }),
            class: class_named(class_of(t)?),
            bag: RefCell::new(None),
            listed: RefCell::new(None),
            world_item: RefCell::new(None),
            no_container: std::cell::Cell::new(false),
            job_type: RefCell::new(None),
            job_delta: std::cell::Cell::new(0.0),
        })
    }
    pub(super) fn place(&self) -> Place {
        self.place.borrow().clone()
    }
    pub(super) fn set_place(&self, place: Place) {
        *self.place.borrow_mut() = place;
    }
    pub(super) fn bag_container(&self, me: &Rc<dyn Userdata>) -> Rc<BagContainerObject> {
        let mut bag = self.bag.borrow_mut();
        if let Some(b) = bag.as_ref().and_then(Weak::upgrade) {
            return b;
        }
        let b = Rc::new(BagContainerObject { item: me.clone() });
        *bag = Some(Rc::downgrade(&b));
        b
    }
}

impl Userdata for LoadedItemObject {
    fn class(&self) -> &'static JavaClass {
        self.class
    }
    /// InventoryItem.toString: `getFullType() + ":" + super.toString()`
    fn java_to_string(&self) -> String {
        let at = self.place();
        let full = at
            .owner
            .read(|c, _| Ok(item_at(&c.items, &at.path).map(|i| i.full_type.clone())))
            .ok()
            .flatten()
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
fn item_at_mut<'a>(
    items: &'a mut [InventoryItem],
    path: &[usize],
) -> Option<&'a mut InventoryItem> {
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

/// Runs `f` on the item at a place, writable.
pub(super) fn write_item<R>(
    at: &Place,
    f: impl FnOnce(&mut InventoryItem) -> R,
) -> Result<R, Fail> {
    at.owner
        .write(|c| item_at_mut(&mut c.items, &at.path).map(f))?
        .ok_or_else(npe)
}

/// Runs `f` on the receiver's item, writable.
fn with_item_mut<R>(cf: &FrameRef, f: impl FnOnce(&mut InventoryItem) -> R) -> Result<R, Fail> {
    let u = item_arg(cf, 0)?;
    let o = u
        .as_any()
        .downcast_ref::<LoadedItemObject>()
        .ok_or_else(npe)?;
    write_item(&o.place(), f)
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

/// ItemContainer.getItems of the root container (`path` empty) or of the inner container of the bag at `path`: its
/// `items` list (one list per container, made on the first call).
pub fn list_for(root: &ItemsRoot, path: &[usize]) -> Result<Rc<ArrayListObject>, Fail> {
    if let Some(l) = root.lists(|l| l.borrow().get(path).cloned())? {
        return Ok(l);
    }
    let v = root.read(|c, _| {
        let items: &[InventoryItem] = if path.is_empty() {
            &c.items
        } else {
            match item_at(&c.items, path) {
                Some(InventoryItem {
                    kind: ItemKind::Container(bag),
                    ..
                }) => &bag.container.items,
                _ => return Err(npe()),
            }
        };
        items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let mut item_path = path.to_vec();
                item_path.push(index);
                let o = LoadedItemObject::new(root.clone(), item_path, item.item_type)?;
                Ok(Object::Userdata(Rc::new(o)))
            })
            .collect::<Result<Vec<_>, Fail>>()
    })?;
    let l = Rc::new(ArrayListObject(RefCell::new(v)));
    root.lists(|ls| ls.borrow_mut().insert(path.to_vec(), l.clone()))?;
    Ok(l)
}

/// ItemContainer.getItems of a player's inventory.
pub fn items_list(p: &Rc<IsoPlayerObject>) -> Result<Rc<ArrayListObject>, Fail> {
    list_for(&ItemsRoot::Player(Rc::downgrade(p)), &[])
}

/// The Lua object of the item at `path`: the one its container's list holds.
pub fn item_object(root: &ItemsRoot, path: &[usize]) -> Result<Object, Fail> {
    let (last, parent) = path.split_last().ok_or_else(npe)?;
    if let (ItemsRoot::Loose(l), true) = (root, parent.is_empty()) {
        return l.object(root);
    }
    let l = list_for(root, parent)?;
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

/// Runs `f` on the receiver's item and the player whose inventory it is in (None: a map object's container).
fn with_item<R>(
    cf: &FrameRef,
    f: impl FnOnce(&InventoryItem, Option<&IsoPlayerObject>) -> Result<R, Fail>,
) -> Result<R, Fail> {
    with_item_arg(cf, 0, f)
}

fn with_item_arg<R>(
    cf: &FrameRef,
    i: i32,
    f: impl FnOnce(&InventoryItem, Option<&IsoPlayerObject>) -> Result<R, Fail>,
) -> Result<R, Fail> {
    let u = item_arg(cf, i)?;
    let o = u
        .as_any()
        .downcast_ref::<LoadedItemObject>()
        .ok_or_else(npe)?;
    let at = o.place();
    at.owner
        .read(|c, p| f(item_at(&c.items, &at.path).ok_or_else(npe)?, p))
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
    if matches!(cf.get(i), Object::Userdata(u) if p.away.borrow().contains(&u)) {
        return Ok(true);
    }
    // another player's item: its id is matched the same way (ids are unique in a save)
    let (id, held) = with_item_arg(cf, i, |item, owner| Ok((item.id, owner.is_some())))?;
    Ok(held && equipped_ids(&p.player.borrow()).contains(&id))
}

/// The registry id of a JavaObject argument of class `class`.
pub(super) fn registry_arg(cf: &FrameRef, i: i32, class: &str) -> Result<&'static str, Fail> {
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
pub(super) fn try_get_texture(s: &Rc<JavaStatics>, name: &str) -> Result<Option<TextureRef>, Fail> {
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

/// `Texture.getSharedTexture("media/inventory/Question_On.png")`
pub(super) fn question_texture(s: &Rc<JavaStatics>) -> Result<Option<TextureRef>, Fail> {
    let client = s.state.client.borrow().clone();
    let client = client.ok_or_else(|| not_ported("Texture before the startup"))?;
    let mut textures = client.textures.borrow_mut();
    Ok(textures.get_shared_texture(&client.fs, Some("media/inventory/Question_On.png")))
}

/// InventoryItem.texture of a loaded item: `Texture.trygetTexture("Item_" + icon)`, else Question_On.png, both for
/// the classes whose constructor takes the texture name (Key, WeaponPart, InventoryContainer, Radio: the script's
/// icon, "None" by default) and for those taking the script's normalTexture (set the same way by the Icon parameter;
/// null without one). Clothing (and AlarmClockClothing) take `"Item_" + icon.replace(".png", "") + col`, `col`
/// empty since no installed script has palette choices; then InventoryItem.synchWithVisual (run by Clothing.load)
/// replaces it with `IconsForTexture[modelIndex]` when the item has a model index.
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
    let question = || {
        client
            .textures
            .borrow_mut()
            .get_shared_texture(&client.fs, Some("media/inventory/Question_On.png"))
    };
    // InventoryItem.synchWithVisual: `getIconsForTexture().get(modelIndex)` (each piece trimmed by DoParam)
    let icons: Vec<&str> = script_complex(script, "iconsfortexture")
        .map(|i| {
            crate::java::split_char(i, ';')
                .into_iter()
                .map(crate::java::trim)
                .collect()
        })
        .unwrap_or_default();
    if item.model_index != -1 && !icons.is_empty() {
        let icon = usize::try_from(item.model_index)
            .ok()
            .and_then(|i| icons.get(i).copied())
            .ok_or_else(|| not_ported("IconsForTexture.get(modelIndex) out of range"))?;
        if !crate::zombie::util::string_utils::is_null_or_whitespace(Some(icon)) {
            return Ok(try_get_texture(s, &format!("Item_{icon}"))?.or_else(question));
        }
    }
    if matches!(
        item.item_type,
        ItemType::Clothing | ItemType::AlarmClockClothing
    ) {
        // Clothing(module, name, type, "Item_" + icon.replace(".png", "") + col, ...): InventoryItem(String tex)
        let icon = script_complex(script, "icon")
            .unwrap_or("None")
            .replace(".png", "");
        if let Some(t) = try_get_texture(s, &format!("Item_{icon}"))? {
            return Ok(Some(t));
        }
        let mut textures = client.textures.borrow_mut();
        return Ok(textures.get_shared_texture(&client.fs, Some("media/inventory/Question_On.png")));
    }
    let icon = script_complex(script, "icon");
    // Food.getTex: burnt, rotten (`age >= offAgeMax`), cooked, from the script's specialTextures; a missing one is the
    // plain texture
    if let (ItemKind::Food(f), Some(i)) = (&item.kind, icon) {
        let suffixes: &[&str] = if f.burnt {
            &["Overdone", "Burnt", "_Burnt"]
        } else if f.age >= f.off_age_max as f32 {
            &["Rotten", "Spoiled", "_Rotten"]
        } else if f.cooked {
            &["Cooked"]
        } else {
            &[]
        };
        for suffix in suffixes {
            if let Some(t) = try_get_texture(s, &format!("Item_{i}{suffix}"))? {
                return Ok(Some(t));
            }
        }
    }
    // Item.normalTexture without an icon texture: the first of IconsForTexture
    if let (None, Some(first)) = (icon, icons.first()) {
        return Ok(try_get_texture(s, &format!("Item_{first}"))?.or_else(question));
    }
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
    with_item_arg(cf, i, |item, _| {
        let script = script_of(&shared.scripts, item).map_err(|e| not_ported(&e))?;
        Ok(!has_tag(script, "base:nodetect") && has_tag(script, "base:showpoison"))
    })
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
    let at = o.place();
    at.owner.read(|c, _| {
        let item = item_at(&c.items, &at.path).ok_or_else(npe)?;
        let script = script_of(&shared.scripts, item).map_err(|e| not_ported(&e))?;
        let col = if script_complex(script, "iconcolormask").is_some() {
            [1.0; 3]
        } else {
            [item.col[0], item.col[1], item.col[2]].map(f64::from)
        };
        Ok((texture(s, item, u.class().name)?, col))
    })
}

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
    prefix: String,
    name: String,
) -> Result<String, Fail> {
    prefixed(t, "IGUI_ClothingNaming", prefix, name)
}

fn prefixed(
    t: &mut crate::zombie::core::translator::Translator,
    key: &str,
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
    t.get_text(key, &[FormatArg::Str(prefix), FormatArg::Str(name)])
        .map_err(|e| not_ported(&e))
}

/// InventoryItem.getName(null) and the overrides of Clothing, Food and Moveable.
pub(super) fn item_name(s: &Rc<JavaStatics>, item: &InventoryItem) -> Result<String, Fail> {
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
    let name = display_name(item, script);
    let mut t = client.translator.borrow_mut();
    let mut text = |k: &str| t.get_text(k, &[]).map_err(|e| not_ported(&e));
    if let Some(f) = fluid_of(item) {
        return fluid_name(&mut t, &f, has_tag(script, "base:omitemptyfromname"));
    }
    if let ItemKind::Clothing(c, _) = &item.kind {
        drop(t);
        return clothing_name(&client, item, c, name);
    }
    if let ItemKind::Food(f) = &item.kind {
        let mut prefix = String::new();
        let mut add = |k: &str| -> Result<(), Fail> {
            prefix += &(text(k)? + ", ");
            Ok(())
        };
        // isFertilized (an egg's fertilizedTime) is not read: false
        if f.burnt {
            add("Tooltip_food_Burnt")?;
        } else if f.off_age < 1_000_000_000 && f.age < f.off_age as f32 {
            add("Tooltip_food_Fresh")?;
        } else if f.off_age_max < 1_000_000_000 && f.age >= f.off_age_max as f32 {
            add("Tooltip_food_Rotten")?;
        } else if f.off_age_max < 1_000_000_000 && f.age >= f.off_age as f32 {
            add("Tooltip_food_Stale")?;
        }
        let hide = has_tag(script, "base:hidecooked");
        if f.cooked && !f.burnt && !hide {
            add(if has_tag(script, "base:grilled") {
                "Tooltip_food_Grilled"
            } else if has_tag(script, "base:toastable") {
                "Tooltip_food_Toasted"
            } else {
                "Tooltip_food_Cooked"
            })?;
        } else if f.is_cookable && !f.burnt && !hide && !has_tag(script, "base:hideuncooked") {
            add("Tooltip_food_Uncooked")?;
        }
        if f.frozen {
            add("Tooltip_food_Frozen")?;
        }
        return prefixed(&mut t, "IGUI_FoodNaming", prefix, name);
    }
    // Moveable.getName / Radio: `name` until ReadFromWorldSprite names it after a world sprite. PLACEHOLDER for those
    // and for a radio that is on
    if matches!(item.kind, ItemKind::Moveable(..) | ItemKind::Radio(..)) {
        return Ok(name);
    }
    if item.remote_control_id != -1 {
        return t
            .get_text("IGUI_ItemNameControllerLinked", &[FormatArg::Str(name)])
            .map_err(|e| not_ported(&e));
    }
    let mechanic = script_int(script, "vehicleType");
    let mut text = |k: &str| t.get_text(k, &[]).map_err(|e| not_ported(&e));
    let kind = if mechanic > 0 {
        Some(text(&format!("IGUI_VehicleType_{mechanic}"))?)
    } else {
        None
    };
    let mut prefix = String::new();
    // InventoryItem.getBloodLevel. PLACEHOLDER: a bag's blood is not read
    if matches!(&item.kind, ItemKind::Weapon(w) if w.blood_level > 0.25f32) {
        prefix += &(text("IGUI_ClothingName_Bloody")? + ", ");
    }
    if item.broken.unwrap_or(false) {
        prefix += &(text("Tooltip_broken")? + ", ");
    } else if (item.condition as f32) < item.condition_max as f32 / 3.0f32 {
        prefix += &(text("IGUI_Name_Worn")? + ", ");
    }
    // PLACEHOLDER: a blunt or dull blade is not marked (the Sharpness attribute of the saved component is not read)
    if matches!(item.item_type, ItemType::Drainable | ItemType::WeaponPart)
        && item.uses as f32 * script_float(script, "useDelta") <= 0.0f32
    {
        prefix += &(text("ContextMenu_Empty")? + ", ");
    }
    if item.activated && matches!(script.get("activatedItem"), Some(Value::Bool(true))) {
        prefix += &(text("Tooltip_activated")? + ", ");
    }
    let name = match kind {
        Some(k) => t
            .get_text(
                "IGUI_ItemNameMechanicalType",
                &[FormatArg::Str(name), FormatArg::Str(k)],
            )
            .map_err(|e| not_ported(&e))?,
        None => name,
    };
    finish_name(&mut t, prefix, name)
}

/// What the interface reads of zombie.entity.components.fluids.FluidContainer.
pub struct LoadedFluid {
    pub container_name: String,
    pub can_player_empty: bool,
    /// (`FluidType` name, amount)
    pub fluids: Vec<(String, f32)>,
}

/// zombie.entity.components.fluids.FluidContainer.load of the item's saved component (id 2) up to the container's
/// name; None without one. PLACEHOLDER: None for a container with a white or black list, or unreadable bytes.
pub fn fluid_of(item: &InventoryItem) -> Option<LoadedFluid> {
    let (_, bytes) = item.components.as_ref()?.iter().find(|(id, _)| *id == 2)?;
    load_fluid(&mut ByteBuffer::wrap(bytes)).ok().flatten()
}

fn load_fluid(b: &mut ByteBuffer) -> Result<Option<LoadedFluid>, String> {
    let header = BitHeaderRead::alloc_read(HeaderSize::Short, b)?;
    if header.has_flags(1)? {
        b.get_float()?; // capacity
    }
    let mut fluids = Vec::new();
    if header.has_flags(2)? {
        let count = if header.has_flags(4)? { 1 } else { b.get()? };
        for _ in 0..count {
            // FluidInstance.load
            let h = BitHeaderRead::alloc_read(HeaderSize::Byte, b)?;
            let name = if h.has_flags(1)? {
                fluid_type_name(b.get()?).map(str::to_string)
            } else if h.has_flags(2)? {
                Some(read_string(b)?)
            } else {
                None
            };
            if h.has_flags(4)? {
                for _ in 0..3 {
                    b.get()?; // Color.loadCompactNoAlpha
                }
            }
            let amount = b.get_float()?;
            if let Some(name) = name {
                fluids.push((name, amount));
            }
        }
    }
    if header.has_flags(8)? || header.has_flags(16)? {
        return Ok(None);
    }
    let container_name = if header.has_flags(128)? {
        read_string(b)?
    } else {
        "FluidContainer".to_string()
    };
    Ok(Some(LoadedFluid {
        container_name,
        can_player_empty: header.has_flags(64)?,
        fluids,
    }))
}

/// zombie.entity.components.fluids.FluidType.FromId
fn fluid_type_name(id: i8) -> Option<&'static str> {
    Some(match id {
        1 => "Water",
        2 => "Petrol",
        3 => "RubbingAlcohol",
        4 => "TaintedWater",
        5 => "Beer",
        6 => "Whiskey",
        7 => "SodaPop",
        8 => "Coffee",
        9 => "Tea",
        10 => "Wine",
        11 => "Bleach",
        12 => "Blood",
        14 => "Honey",
        15 => "Mead",
        16 => "Acid",
        17 => "SpiffoJuice",
        18 => "SecretFlavoring",
        19 => "CarbonatedWater",
        20 => "CowMilk",
        21 => "SheepMilk",
        22 => "CleaningLiquid",
        23 => "AnimalBlood",
        24 => "AnimalGrease",
        64 => "Dye",
        65 => "HairDye",
        66 => "Paint",
        70 => "PoisonWeak",
        71 => "PoisonNormal",
        72 => "PoisonStrong",
        73 => "PoisonPotent",
        74 => "AnimalMilk",
        _ => return None,
    })
}

/// zombie.entity.components.fluids.FluidContainer.getUiName with `EnableTaintedWaterText` on (its default).
/// PLACEHOLDER: a poison of two fluids is named like any other, and three or more are "mixed fluids" (the fluids'
/// categories are not read).
fn fluid_name(
    t: &mut crate::zombie::core::translator::Translator,
    f: &LoadedFluid,
    omit_empty: bool,
) -> Result<String, Fail> {
    let container = t.get_fluid_text(&format!("Fluid_Container_{}", f.container_name));
    let of = |t: &crate::zombie::core::translator::Translator, name: &str| {
        FormatArg::Str(t.get_fluid_text(&format!("Fluid_Name_{name}")))
    };
    let (key, args) = match f.fluids.as_slice() {
        [] if omit_empty => return Ok(container),
        [] => ("Fluid_HoldingNone", vec![]),
        [(one, _)] => ("Fluid_HoldingOneType", vec![of(t, one)]),
        [(a, x), (b, y)] => {
            let (less, more) = if x < y { (a, b) } else { (b, a) };
            ("Fluid_HoldingTwoTypes", vec![of(t, less), of(t, more)])
        }
        _ => (
            "Fluid_HoldingOneType",
            vec![FormatArg::Str(t.get_fluid_text("Fluid_Mixed_Fluids"))],
        ),
    };
    let mut all = vec![FormatArg::Str(container)];
    all.extend(args);
    let mut name = t.get_text(key, &all).map_err(|e| not_ported(&e))?;
    if let [(one, _)] = f.fluids.as_slice() {
        if one == "TaintedWater" {
            name = name + " " + &t.get_fluid_text("Fluid_Tainted");
        }
        if !f.can_player_empty {
            name = name + " " + &t.get_fluid_text("Fluid_Sealed");
        }
    }
    Ok(name)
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
        // WornItems.contains(InventoryItem)
        "contains" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            if menu_worn_items(cf).is_some() {
                return Err(not_ported("WornItems.contains on a menu descriptor"));
            }
            let p = worn_owner(cf)?;
            let v = match cf.get(1) {
                Object::Userdata(u) => {
                    super::container_items::is_worn(&(p.clone() as Rc<dyn Userdata>), &u)?
                }
                _ => false,
            };
            ret_bool(cf, v)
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
        // WornItem.getLocation: `location`
        "getLocation" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let u = super::exposed_methods::this::<WornItemObject>(cf)?;
            let o = u
                .as_any()
                .downcast_ref::<WornItemObject>()
                .ok_or_else(npe)?;
            let p = o.owner.upgrade().ok_or_else(npe)?;
            let location = p
                .player
                .borrow()
                .worn_items
                .get(o.index)
                .map(|(l, _)| l.clone())
                .ok_or_else(npe)?;
            ret(cf, super::exposed_boot::body_location_object(s, &location))
        },
        _ => return None,
    })
}

pub fn static_method(class: &str, name: &str) -> Option<Imp> {
    match (class, name) {
        // Key.setHighlightDoors(int player, InventoryItem): outlines the doors within 20 tiles the key opens.
        // PLACEHOLDER: nothing (the world scene does not draw the session's highlights)
        ("zombie.inventory.types.Key", "setHighlightDoors") => Some(|_, _, cf, n| {
            want_args(n, false, 2)?;
            int_arg(cf, 0)?;
            Ok(0)
        }),
        // ItemPickerJava.fillContainer(ItemContainer, IsoPlayer), for a container not explored yet. PLACEHOLDER: nothing;
        // the world scene rolls the loot of a chunk before it is saved, and session_world reads it from there
        ("zombie.inventory.ItemPickerJava", "fillContainer") => Some(|_, _, _, n| {
            want_args(n, false, 2)?;
            Ok(0)
        }),
        _ => None,
    }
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
    let new = super::item_uses::method(name)
        .or_else(|| super::item_wear::item_method(name))
        .or_else(|| super::item_state::method(class, name))
        .or_else(|| super::transfer::item_method(name))
        .or_else(|| super::floor_items::item_method(name));
    if new.is_some() {
        return new;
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
                Ok(script_str(i, "skillTrained")
                    .unwrap_or_default()
                    .to_string())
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
                _ => Err(not_ported(
                    "getNumberOfPages of an item that is no Literature",
                )),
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
        // InventoryItem.updateAge: nothing. PLACEHOLDER: nothing for a Food either (Food.updateAge ages it), nor for the
        // foods in a bag (InventoryContainer.updateAge)
        // Clothing.updateWetness. PLACEHOLDER: nothing (the world scene's own inventory dries the clothes)
        "updateAge" | "updateWetness" => |_, _, cf, n| {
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
        "getInvHeat" | "getMeltingTime" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            with_item(cf, |_, _| Ok(()))?;
            ret_float(cf, 0.0)
        },
        // InventoryItem.getWorldItem: `worldItem`, null for an item in an inventory
        "getWorldItem" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let w = super::container_items::world_item(&item_arg(cf, 0)?)?;
            ret(cf, w.map_or(Object::Nil, |w| Object::Userdata(w)))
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
                Some(v) => ret(
                    cf,
                    Object::Userdata(Rc::new(ArrayListObject(RefCell::new(v)))),
                ),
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
        "getDisplayName" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_item(cf, |i, _| Ok(i.name.clone()))?;
            ret_str(cf, v.as_deref())
        },
        // InventoryItem.setName: at most 256 characters
        "setName" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let name = super::exposed_methods::string_arg_nn(cf, 1)?;
            let name: Vec<u16> = name.encode_utf16().take(256).collect();
            let u = item_arg(cf, 0)?;
            let place = super::item_place::item_of(&u)?.place();
            write_item(&place, |i| i.name = Some(String::from_utf16_lossy(&name)))?;
            Ok(0)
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
        // InventoryItem.getActualWeight (and its Food and HandWeapon overrides)
        "getActualWeight" => |s, _, cf, n| {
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
                super::exposed_player::actual_weight(&shared.scripts, i).map_err(|e| not_ported(&e))
            })?;
            ret_float(cf, w)
        },
        // InventoryItem.getVisual / getClothingItem. PLACEHOLDER: null for a clothing or held item too (the visual and
        // getAlternateModelName's hand replacements are not Lua values yet), so a worn bag's button has no tint
        "getVisual" | "getClothingItem" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            with_item(cf, |_, _| Ok(()))?;
            ret(cf, Object::Nil)
        },
        // InventoryItem.getContainer: `container`, the one the item lies in (a bag's inner container is the bag item's)
        "getContainer" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let u = item_arg(cf, 0)?;
            let o = u
                .as_any()
                .downcast_ref::<LoadedItemObject>()
                .ok_or_else(npe)?;
            let c = super::item_place::container_of(o)?;
            ret(cf, c.map_or(Object::Nil, Object::Userdata))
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
            ret(cf, Object::Userdata(o.bag_container(&u)))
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

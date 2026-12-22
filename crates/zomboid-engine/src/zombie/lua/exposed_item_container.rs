//! zombie.inventory.ItemContainer made from Lua (`ItemContainer.new`, the inventory page's floor container) as a Lua
//! value. A player's own inventory is `exposed_player::PlayerInventoryObject`.
use std::cell::RefCell;
use std::rc::Rc;

use super::exposed_methods::{
    bool_arg, npe, ret, ret_bool, ret_float, ret_int, ret_str, string_arg, type_error, want_args,
};
use std::rc::Weak;

use super::exposed_inventory_item::{
    bag_at_mut, item_at, item_object, list_for, ItemLists, ItemsRoot, LoadedItemObject,
};
use super::exposed_player::{IsoPlayerObject, MapObjectObject, PlayerInventoryObject};
use super::exposer::{class_named, Fail, Imp};
use crate::se::krka::kahlua::vm::coroutine::FrameRef;
use crate::se::krka::kahlua::vm::object::{JavaClass, Object, Throwable, Userdata};
use crate::zombie::inventory::inventory_item::{InventoryItem, ItemKind};
use crate::zombie::inventory::item_container::ItemContainer;
use crate::zombie::scripting::objects::resource_location::ResourceLocation;

const ITEM_CONTAINER: &str = "zombie.inventory.ItemContainer";

/// An ItemContainer that no object owns: `sourceGrid` and `parent` null.
pub struct ContainerObject {
    pub c: RefCell<ItemContainer>,
    /// `items` as a Lua list: the Lua values of the items AddItem put here, in step with `c.items` (their copies)
    items: RefCell<Option<Rc<super::exposed_methods::ArrayListObject>>>,
}

impl Userdata for ContainerObject {
    fn class(&self) -> &'static JavaClass {
        class_named(ITEM_CONTAINER)
    }
    /// ItemContainer.toString: `"ItemContainer:[type:" + getType() + ", parent:" + getParent() + "]"`
    fn java_to_string(&self) -> String {
        format!(
            "ItemContainer:[type:{}, parent:null]",
            self.c.borrow().r#type
        )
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

/// ItemContainer's field initialisers (`capacity = 50`, `type = "none"`) with `id`.
fn fresh(id: i32) -> ItemContainer {
    ItemContainer {
        id,
        r#type: "none".into(),
        capacity: 50,
        ..ItemContainer::default()
    }
}

pub fn static_method(class: &str, name: &str) -> Option<Imp> {
    if class != ITEM_CONTAINER || name != "new" {
        return None;
    }
    // ItemContainer() and ItemContainer(String containerName, IsoGridSquare square, IsoObject parent): `id = -1`,
    // the type, sourceGrid and parent (a fridge type also sets ageFactor/cookingFactor: NOT PORTED, nor a non-null
    // square or parent, nor the (int) and (int, String, IsoGridSquare, IsoObject) overloads)
    Some(|_, _, cf, n| {
        let mut c = fresh(-1);
        match n {
            0 => {}
            3 => {
                if !cf.get(1).is_nil() || !cf.get(2).is_nil() {
                    return Err(not_ported("ItemContainer.new with a square or a parent"));
                }
                let ty = string_arg(cf, 0)?;
                if ty.as_deref().is_some_and(is_fridge) {
                    return Err(not_ported(
                        "ItemContainer.new of a fridge (ageFactor, cookingFactor)",
                    ));
                }
                // a null name keeps `type` null: NOT PORTED (the port's type is a String)
                c.r#type = ty.ok_or_else(|| not_ported("ItemContainer.new with a null type"))?;
            }
            _ => return Err(not_ported("ItemContainer.new with these arguments")),
        }
        ret(
            cf,
            Object::Userdata(Rc::new(ContainerObject {
                c: RefCell::new(c),
                items: RefCell::new(None),
            })),
        )
    })
}

/// What ItemContainer's `parent` and `containingItem` are, as far as the methods below look.
#[derive(Clone, Copy)]
enum Owner {
    /// neither (a container made from Lua)
    None,
    /// `parent` is an IsoGameCharacter: its maxWeight
    Character(i32),
    /// `containingItem` is an InventoryContainer (a bag's inner container)
    Item,
}

/// A container of a map object (`IsoObject.container` or a secondary one) as a Lua value: a copy of the loaded one.
pub struct MapContainerObject {
    pub c: RefCell<ItemContainer>,
    pub lists: ItemLists,
    /// `parent`
    pub parent: Weak<MapObjectObject>,
    me: Weak<MapContainerObject>,
}

impl MapContainerObject {
    pub fn new(c: ItemContainer, parent: Weak<MapObjectObject>) -> Rc<MapContainerObject> {
        Rc::new_cyclic(|me| MapContainerObject {
            c: RefCell::new(c),
            lists: Default::default(),
            parent,
            me: me.clone(),
        })
    }
}

impl Userdata for MapContainerObject {
    fn class(&self) -> &'static JavaClass {
        class_named(ITEM_CONTAINER)
    }
    fn java_to_string(&self) -> String {
        let parent = self
            .parent
            .upgrade()
            .map_or("null".into(), |p| p.java_to_string());
        format!(
            "ItemContainer:[type:{}, parent:{parent}]",
            self.c.borrow().r#type
        )
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// The inner container of an item that is an InventoryContainer, as a Lua value.
pub struct BagContainerObject {
    pub owner: ItemsRoot,
    /// the bag's path (see LoadedItemObject)
    pub path: Vec<usize>,
}

impl Userdata for BagContainerObject {
    fn class(&self) -> &'static JavaClass {
        class_named(ITEM_CONTAINER)
    }
    /// ItemContainer.toString with the parent null (a bag in an inventory has no parent object)
    fn java_to_string(&self) -> String {
        let ty = self
            .owner
            .read(|c, _| {
                Ok(match item_at(&c.items, &self.path) {
                    Some(InventoryItem {
                        kind: ItemKind::Container(b),
                        ..
                    }) => b.container.r#type.clone(),
                    _ => String::new(),
                })
            })
            .unwrap_or_default();
        format!("ItemContainer:[type:{ty}, parent:null]")
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// ItemContainer.getCapacityWeight of a container whose parent is no character: getContentsWeight
pub(super) fn plain_capacity_weight(
    s: &Rc<super::exposer::JavaStatics>,
    cf: &FrameRef,
) -> Result<f32, Fail> {
    let client = s.state.client.borrow().clone();
    let shared = client
        .as_ref()
        .and_then(|c| c.shared.get())
        .ok_or_else(|| not_ported("ScriptManager"))?;
    with_container(cf, |c, _| {
        super::exposed_player::container_contents_weight(&shared.scripts, c)
    })?
    .map_err(|e| not_ported(&e))
}

/// Runs `f` on the receiver's ItemContainer (a Lua-made one, a player's inventory or a bag's inner container) and
/// what owns it.
fn with_container<R>(
    cf: &FrameRef,
    f: impl FnOnce(&mut ItemContainer, Owner) -> R,
) -> Result<R, Fail> {
    let Object::Userdata(u) = cf.get(0) else {
        return Err(npe());
    };
    if let Some(o) = u.as_any().downcast_ref::<ContainerObject>() {
        return Ok(f(&mut o.c.borrow_mut(), Owner::None));
    }
    if let Some(b) = u.as_any().downcast_ref::<BagContainerObject>() {
        return b
            .owner
            .write(|c| bag_at_mut(&mut c.items, &b.path).map(|c| f(c, Owner::Item)))?
            .ok_or_else(npe);
    }
    if let Some(m) = u.as_any().downcast_ref::<MapContainerObject>() {
        return Ok(f(&mut m.c.borrow_mut(), Owner::None));
    }
    let inv = u
        .as_any()
        .downcast_ref::<PlayerInventoryObject>()
        .ok_or_else(|| type_error(ITEM_CONTAINER, &Object::Userdata(u.clone())))?;
    let owner = inv.owner.upgrade().ok_or_else(npe)?;
    let mut p = owner.player.borrow_mut();
    Ok(f(
        &mut p.character.inventory,
        Owner::Character(owner.max_weight.get()),
    ))
}

/// The player and the path (empty: the inventory itself) of a container whose items have Lua objects: the player's
/// inventory or a bag's inner container; `None` for one made from Lua.
/// The receiver as a container made from Lua (another container: NOT PORTED).
fn lua_made(cf: &FrameRef) -> Result<Rc<dyn Userdata>, Fail> {
    match cf.get(0) {
        Object::Userdata(u) if u.as_any().is::<ContainerObject>() => Ok(u),
        Object::Nil => Err(npe()),
        _ => Err(not_ported(
            "this ItemContainer method on a loaded container",
        )),
    }
}

/// An outermost container and a container path in it.
type Loaded = (ItemsRoot, Vec<usize>);

fn loaded(u: &Rc<dyn Userdata>) -> Result<Option<Loaded>, Fail> {
    if let Some(inv) = u.as_any().downcast_ref::<PlayerInventoryObject>() {
        return Ok(Some((ItemsRoot::Player(inv.owner.clone()), Vec::new())));
    }
    if let Some(b) = u.as_any().downcast_ref::<BagContainerObject>() {
        return Ok(Some((b.owner.clone(), b.path.clone())));
    }
    if let Some(m) = u.as_any().downcast_ref::<MapContainerObject>() {
        return Ok(Some((ItemsRoot::Map(m.me.clone()), Vec::new())));
    }
    Ok(None)
}

/// The `name` property of the sprite of the container's parent object (None without one).
fn parent_property(
    s: &super::exposer::JavaStatics,
    cf: &FrameRef,
    name: &str,
) -> Result<Option<String>, Fail> {
    let Object::Userdata(u) = cf.get(0) else {
        return Err(npe());
    };
    let parent = u
        .as_any()
        .downcast_ref::<MapContainerObject>()
        .and_then(|m| m.parent.upgrade());
    parent.map_or(Ok(None), |p| p.property(s, name))
}

fn container_sound(
    s: &super::exposer::JavaStatics,
    cf: &FrameRef,
    n: i32,
    name: &str,
) -> super::exposer::Ret {
    want_args(n, true, 0)?;
    let v = parent_property(s, cf, name)?;
    ret_str(cf, v.as_deref())
}

/// ItemContainer.getCapacity of a container with no vehicle part: `min(capacity, 50)` inside an item, else
/// `min(capacity, 100)`.
fn get_capacity(c: &ItemContainer, owner: Owner) -> i32 {
    match owner {
        Owner::Item => c.capacity.min(50),
        _ => c.capacity.min(100),
    }
}

/// IsoGameCharacter.hasTrait of a player argument (`characterTraits.get`).
fn player_has_trait(cf: &FrameRef, i: i32, id: &str) -> Result<bool, Fail> {
    let Object::Userdata(u) = cf.get(i) else {
        return Err(not_ported(
            "ItemContainer.getEffectiveCapacity of a non-player character",
        ));
    };
    let p = u
        .as_any()
        .downcast_ref::<IsoPlayerObject>()
        .ok_or_else(|| {
            not_ported("ItemContainer.getEffectiveCapacity of a non-player character")
        })?;
    let loc = ResourceLocation::of(id).map_err(|e| not_ported(&e))?;
    let has = p.player.borrow().character.traits.get(&loc);
    Ok(has)
}

pub fn instance_method(class: &str, name: &str) -> Option<Imp> {
    if class != ITEM_CONTAINER {
        return None;
    }
    Some(match name {
        "setExplored" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let b = bool_arg(cf, 1)?;
            with_container(cf, |c, _| c.explored = b)?;
            Ok(0)
        },
        "isExplored" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let b = with_container(cf, |c, _| c.explored)?;
            ret_bool(cf, b)
        },
        // ItemContainer.isOccupiedVehicleSeat: false with `vehiclePart` null, as in every container of the session
        "isOccupiedVehicleSeat" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            with_container(cf, |_, _| ())?;
            ret_bool(cf, false)
        },
        "getType" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let t = with_container(cf, |c, _| c.r#type.clone())?;
            ret_str(cf, Some(&t))
        },
        "getCapacity" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_container(cf, |c, o| get_capacity(c, o))?;
            ret_int(cf, v)
        },
        // ItemContainer.getEffectiveCapacity: getCapacity; with a character, unless the parent is a character or a body
        // or the type is "floor", Organized gives `(int) max(capacity * 1.3F, capacity + 1)`, else Disorganized
        // `(int) max(capacity * 0.7F, 1.0F)`
        "getEffectiveCapacity" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let chr_nil = cf.get(1).is_nil();
            let (cap, plain) = with_container(cf, |c, owner| {
                (
                    get_capacity(c, owner),
                    chr_nil || matches!(owner, Owner::Character(_)) || c.r#type == "floor",
                )
            })?;
            if plain {
                return ret_int(cf, cap);
            }
            if player_has_trait(cf, 1, "base:organized")? {
                return ret_int(cf, (cap as f32 * 1.3f32).max((cap + 1) as f32) as i32);
            }
            if player_has_trait(cf, 1, "base:disorganized")? {
                return ret_int(cf, (cap as f32 * 0.7f32).max(1.0f32) as i32);
            }
            ret_int(cf, cap)
        },
        // ItemContainer.getItems: `items`, one list per container (the player's inventory, a bag's inner container, an
        // empty Lua-made one)
        "getItems" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            if let Some(o) = u.as_any().downcast_ref::<ContainerObject>() {
                let l = o
                    .items
                    .borrow_mut()
                    .get_or_insert_with(Default::default)
                    .clone();
                return ret(cf, Object::Userdata(l));
            }
            let (owner, path) = loaded(&u)?.ok_or_else(npe)?;
            let l = list_for(&owner, &path)?;
            ret(cf, Object::Userdata(l))
        },
        // ItemContainer.contains(InventoryItem): `items.contains(item)`, the container's own list only (an item is in
        // the container of its path's parent; the overloads taking a type name are NOT PORTED)
        "contains" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let Object::Userdata(arg) = cf.get(1) else {
                return Err(not_ported("ItemContainer.contains with these arguments"));
            };
            let Some(item) = arg
                .as_any()
                .downcast_ref::<super::exposed_inventory_item::LoadedItemObject>()
            else {
                return Err(not_ported("ItemContainer.contains with these arguments"));
            };
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            let mine = match loaded(&u)? {
                Some((owner, path)) => {
                    owner.same(&item.owner)
                        && item
                            .path
                            .split_last()
                            .is_some_and(|(_, parent)| parent == path.as_slice())
                }
                None => false,
            };
            ret_bool(cf, mine)
        },
        // ItemContainer.getContainingItem: `containingItem`, the bag of a bag's inner container, else null
        "getContainingItem" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            let Some(b) = u.as_any().downcast_ref::<BagContainerObject>() else {
                with_container(cf, |_, _| ())?;
                return ret(cf, Object::Nil);
            };
            let item = item_object(&b.owner, &b.path)?;
            ret(cf, item)
        },
        // ItemContainer.getItemsFromCategory: getAllCategory, a new list of the items whose getCategory equals it (the
        // player's inventory and a bag's inner container; a Lua-made container's is empty)
        "getItemsFromCategory" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let cat = super::exposed_methods::string_arg(cf, 1)?.ok_or_else(npe)?;
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            let mut out = Vec::new();
            if let Some((owner, path)) = loaded(&u)? {
                let l = list_for(&owner, &path)?;
                for o in l.0.borrow().iter() {
                    if let Object::Userdata(i) = o {
                        if super::exposed_inventory_item::category(i.class().name) == cat {
                            out.push(o.clone());
                        }
                    }
                }
            } else if let Some(c) = u.as_any().downcast_ref::<ContainerObject>() {
                for o in c.items.borrow().iter().flat_map(|l| l.0.borrow().clone()) {
                    if let Object::Userdata(i) = &o {
                        if super::exposed_inventory_item::category(i.class().name) == cat {
                            out.push(o.clone());
                        }
                    }
                }
            } else {
                return Err(npe());
            }
            ret(
                cf,
                Object::Userdata(Rc::new(super::exposed_methods::ArrayListObject(
                    RefCell::new(out),
                ))),
            )
        },
        // ItemContainer.removeItemsFromProcessItems: `currentCell.addToProcessItemsRemove(items)` (and the item sounds
        // of a non-floor container): nothing here, the session's cell processes no items (the world scene does)
        "removeItemsFromProcessItems" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            with_container(cf, |_, _| ())?;
            Ok(0)
        },
        // ItemContainer.AddItem(InventoryItem) on the loot window's floor container: `items.add(item)` once. NOT PORTED:
        // on another container, and what it does to the item (its container, the processed items)
        "AddItem" => |s, _, cf, n| {
            if let Object::String(_) = cf.get(1) {
                return super::exposed_boot::add_item_of_type(s, cf, n);
            }
            want_args(n, true, 1)?;
            let u = lua_made(cf)?;
            let o = u
                .as_any()
                .downcast_ref::<ContainerObject>()
                .ok_or_else(npe)?;
            let Object::Userdata(item) = cf.get(1) else {
                return ret(cf, Object::Nil);
            };
            let i = item
                .as_any()
                .downcast_ref::<LoadedItemObject>()
                .ok_or_else(|| not_ported("ItemContainer.AddItem with these arguments"))?;
            let copy = i
                .owner
                .read(|c, _| item_at(&c.items, &i.path).cloned().ok_or_else(npe))?;
            let list = o
                .items
                .borrow_mut()
                .get_or_insert_with(Default::default)
                .clone();
            let mut c = o.c.borrow_mut();
            if !c.items.iter().any(|x| x.id == copy.id) {
                c.items.push(copy);
                c.draw_clean = false;
                list.0.borrow_mut().push(Object::Userdata(item.clone()));
            }
            ret(cf, Object::Userdata(item))
        },
        // ItemContainer.getOutermostContainer: this when no item contains it, else the outermost container of the one
        // holding that item (a bag's: up its path to the player's inventory)
        "getOutermostContainer" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            if let Some(b) = u.as_any().downcast_ref::<BagContainerObject>() {
                return ret(cf, b.owner.container()?);
            }
            with_container(cf, |_, _| ())?;
            ret(cf, Object::Userdata(u))
        },
        // ItemContainer.getVehiclePart: `vehiclePart`, null for every container handed to Lua (none is a vehicle's)
        "getVehiclePart" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            with_container(cf, |_, _| ())?;
            ret(cf, Object::Nil)
        },
        // ItemContainer.getParent: `parent`: the character for its inventory (IsoGameCharacter's constructor sets
        // it), the map object of its container (null once its chunk was replaced), null for a bag's inner container
        // and for the Lua-made ones (`new` takes only a null parent)
        "getParent" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            if let Some(inv) = u.as_any().downcast_ref::<PlayerInventoryObject>() {
                let owner = inv.owner.upgrade().ok_or_else(npe)?;
                return ret(cf, super::exposed_player::object(&owner));
            }
            if let Some(m) = u.as_any().downcast_ref::<MapContainerObject>() {
                return match m.parent.upgrade() {
                    Some(p) => ret(cf, Object::Userdata(p)),
                    None => ret(cf, Object::Nil),
                };
            }
            with_container(cf, |_, _| ())?;
            ret(cf, Object::Nil)
        },
        // ItemContainer.isEmpty: `items == null || items.isEmpty()`
        "isEmpty" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let empty = with_container(cf, |c, _| c.items.is_empty())?;
            ret_bool(cf, empty)
        },
        // ItemContainer.isEmptyOrUnwanted: no item, or only unwanted ones. PLACEHOLDER: no item is unwanted (isUnwanted)
        "isEmptyOrUnwanted" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let empty = with_container(cf, |c, _| c.items.is_empty())?;
            ret_bool(cf, empty)
        },
        // ItemContainer.isInCharacterInventory(character): the character's inventory or a bag in it
        "isInCharacterInventory" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            let mine = matches!(loaded(&u)?, Some((ItemsRoot::Player(_), _)));
            ret_bool(cf, mine)
        },
        // ItemContainer.getDisplayType: the containing item's name (a bag: NOT PORTED, its type), else the parent's
        // sprite's `container` property, else the type
        "getDisplayType" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let ty = with_container(cf, |c, _| c.r#type.clone())?;
            let of_sprite = parent_property(s, cf, "container")?;
            ret_str(cf, Some(&of_sprite.unwrap_or(ty)))
        },
        // ItemContainer.getOpenSound / getCloseSound / getPutSound / getTakeSound: the field when set (NOT PORTED for a
        // bag: null), else the parent's sprite property
        "getOpenSound" => |s, _, cf, n| container_sound(s, cf, n, "ContainerOpenSound"),
        "getCloseSound" => |s, _, cf, n| container_sound(s, cf, n, "ContainerCloseSound"),
        "getPutSound" => |s, _, cf, n| container_sound(s, cf, n, "ContainerPutSound"),
        "getTakeSound" => |s, _, cf, n| container_sound(s, cf, n, "ContainerTakeSound"),
        // ItemContainer.getCustomName: the parent's mod data `<type>_customContainerName`
        "getCustomName" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let key = with_container(cf, |c, _| format!("{}_customContainerName", c.r#type))?;
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            let name = match u.as_any().downcast_ref::<MapContainerObject>() {
                Some(m) => match m.parent.upgrade() {
                    Some(p) => p.mod_data_string(s, &key)?,
                    None => None,
                },
                None => None,
            };
            ret_str(cf, name.as_deref())
        },
        // ItemContainer.isLockedToCharacter: `getParent() instanceof IsoThumpable` and its lock. PLACEHOLDER: false for a
        // thumpable's container too
        "isLockedToCharacter" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            with_container(cf, |_, _| ())?;
            ret_bool(cf, false)
        },
        // ItemContainer.clear: `items.clear()`, `dirty` and `drawDirty` true (a Lua-made container; a loaded one's NOT
        // PORTED: its Lua item lists would go stale)
        "clear" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let u = lua_made(cf)?;
            let o = u
                .as_any()
                .downcast_ref::<ContainerObject>()
                .ok_or_else(npe)?;
            let mut c = o.c.borrow_mut();
            c.items.clear();
            c.draw_clean = false;
            if let Some(l) = o.items.borrow().as_ref() {
                l.0.borrow_mut().clear();
            }
            Ok(0)
        },
        // ItemContainer.setDrawDirty / isDrawDirty: `drawDirty`
        "setDrawDirty" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let b = bool_arg(cf, 1)?;
            with_container(cf, |c, _| c.draw_clean = !b)?;
            Ok(0)
        },
        "isDrawDirty" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let b = with_container(cf, |c, _| !c.draw_clean)?;
            ret_bool(cf, b)
        },
        // ItemContainer.getMaxWeight: the parent character's getMaxWeight, else getCapacity
        "getMaxWeight" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_container(cf, |c, owner| match owner {
                Owner::Character(w) => w,
                _ => get_capacity(c, owner),
            })?;
            ret_float(cf, v as f32)
        },
        _ => return None,
    })
}

/// zombie.inventory.ItemContainer.isFridge of a container without a parent: its type is ContainerType.FRIDGE's
/// (`base:fridge`, the registry location) or "fridge", and not a freezer's (`base:freezer` or "freezer").
fn is_fridge(ty: &str) -> bool {
    ty != "none"
        && !matches!(ty, "base:freezer" | "freezer")
        && matches!(ty, "base:fridge" | "fridge")
}

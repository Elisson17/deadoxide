//! zombie.inventory.ItemContainer made from Lua (`ItemContainer.new`, the inventory page's floor container) as a Lua
//! value. A player's own inventory is `exposed_player::PlayerInventoryObject`.
use std::cell::RefCell;
use std::rc::Rc;

use super::exposed_methods::{
    bool_arg, npe, ret, ret_bool, ret_float, ret_int, ret_str, string_arg, type_error, want_args,
};
use std::rc::Weak;

use super::exposed_inventory_item::{bag_at_mut, item_at, item_object, list_for};
use super::exposed_player::{IsoPlayerObject, PlayerInventoryObject};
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
    /// `items` as a Lua list (made by the first getItems; nothing adds items to a Lua-made container yet)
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

/// The inner container of the `index`-th item (an InventoryContainer) of a player's inventory, as a Lua value.
pub struct BagContainerObject {
    pub owner: Weak<IsoPlayerObject>,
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
            .upgrade()
            .and_then(
                |p| match item_at(&p.player.borrow().character.inventory.items, &self.path) {
                    Some(InventoryItem {
                        kind: ItemKind::Container(b),
                        ..
                    }) => Some(b.container.r#type.clone()),
                    _ => None,
                },
            )
            .unwrap_or_default();
        format!("ItemContainer:[type:{ty}, parent:null]")
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// ItemContainer.getCapacityWeight of a container whose parent is no character: getContentsWeight
pub(super) fn plain_capacity_weight(s: &Rc<super::exposer::JavaStatics>, cf: &FrameRef) -> Result<f32, Fail> {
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
        let owner = b.owner.upgrade().ok_or_else(npe)?;
        let mut p = owner.player.borrow_mut();
        let c = bag_at_mut(&mut p.character.inventory.items, &b.path).ok_or_else(npe)?;
        return Ok(f(c, Owner::Item));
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

/// A player and a container path in its inventory.
type Loaded = (Rc<IsoPlayerObject>, Vec<usize>);

fn loaded(u: &Rc<dyn Userdata>) -> Result<Option<Loaded>, Fail> {
    if let Some(inv) = u.as_any().downcast_ref::<PlayerInventoryObject>() {
        return Ok(Some((inv.owner.upgrade().ok_or_else(npe)?, Vec::new())));
    }
    if let Some(b) = u.as_any().downcast_ref::<BagContainerObject>() {
        return Ok(Some((b.owner.upgrade().ok_or_else(npe)?, b.path.clone())));
    }
    Ok(None)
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
                if !o.c.borrow().items.is_empty() {
                    return Err(not_ported(
                        "ItemContainer.getItems of a filled Lua-made container",
                    ));
                }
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
                    Rc::downgrade(&owner).ptr_eq(&item.owner)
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
            let owner = b.owner.upgrade().ok_or_else(npe)?;
            let item = item_object(&owner, &b.path)?;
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
                if !c.c.borrow().items.is_empty() {
                    return Err(not_ported(
                        "ItemContainer.getItemsFromCategory of a filled Lua-made container",
                    ));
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
        // of a non-floor container): nothing for an empty container; the rest NOT PORTED
        "removeItemsFromProcessItems" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let u = lua_made(cf)?;
            let o = u
                .as_any()
                .downcast_ref::<ContainerObject>()
                .ok_or_else(npe)?;
            let empty = o.c.borrow().items.is_empty();
            if !empty {
                return Err(not_ported(
                    "ItemContainer.removeItemsFromProcessItems of items",
                ));
            }
            Ok(0)
        },
        // ItemContainer.getOutermostContainer: this when no item contains it, else the outermost container of the one
        // holding that item (a bag's: up its path to the player's inventory)
        "getOutermostContainer" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            if let Some(b) = u.as_any().downcast_ref::<BagContainerObject>() {
                let owner = b.owner.upgrade().ok_or_else(npe)?;
                return ret(cf, Object::Userdata(owner.inventory.clone()));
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
        // it), null for a bag's inner container and for the Lua-made ones (`new` takes only a null parent)
        "getParent" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            if let Some(inv) = u.as_any().downcast_ref::<PlayerInventoryObject>() {
                let owner = inv.owner.upgrade().ok_or_else(npe)?;
                return ret(cf, super::exposed_player::object(&owner));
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
        // ItemContainer.isEmptyOrUnwanted: true when empty; with items, each item's isUnwanted(player) NOT PORTED
        "isEmptyOrUnwanted" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            if !with_container(cf, |c, _| c.items.is_empty())? {
                return Err(not_ported(
                    "ItemContainer.isEmptyOrUnwanted of a container with items",
                ));
            }
            ret_bool(cf, true)
        },
        // ItemContainer.isLockedToCharacter: `getParent() instanceof IsoThumpable` and its lock; no container handed
        // to Lua has a thumpable parent (a Lua-made one, the player's inventory, a bag's inner container), so false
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

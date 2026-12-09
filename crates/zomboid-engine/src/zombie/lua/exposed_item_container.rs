//! zombie.inventory.ItemContainer made from Lua (`ItemContainer.new`, the inventory page's floor container) as a Lua
//! value. A player's own inventory is `exposed_player::PlayerInventoryObject`.
use std::cell::RefCell;
use std::rc::Rc;

use super::exposed_methods::{
    bool_arg, npe, ret, ret_bool, ret_float, ret_int, ret_str, string_arg, type_error, want_args,
};
use std::rc::Weak;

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
            Object::Userdata(Rc::new(ContainerObject { c: RefCell::new(c) })),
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
    pub index: usize,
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
                |p| match p.player.borrow().character.inventory.items.get(self.index) {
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
        return match p.character.inventory.items.get_mut(b.index) {
            Some(InventoryItem {
                kind: ItemKind::Container(bag),
                ..
            }) => Ok(f(&mut bag.container, Owner::Item)),
            _ => Err(npe()),
        };
    }
    let inv = u
        .as_any()
        .downcast_ref::<PlayerInventoryObject>()
        .ok_or_else(|| type_error(ITEM_CONTAINER, &Object::Userdata(u.clone())))?;
    let owner = inv.owner.upgrade().ok_or_else(npe)?;
    let mut p = owner.player.borrow_mut();
    Ok(f(
        &mut p.character.inventory,
        Owner::Character(owner.max_weight),
    ))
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
        // ItemContainer.getItems: `items` (the player's inventory; a Lua-made container's NOT PORTED)
        "getItems" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            let inv = u
                .as_any()
                .downcast_ref::<PlayerInventoryObject>()
                .ok_or_else(|| not_ported("ItemContainer.getItems of a container made from Lua"))?;
            let owner = inv.owner.upgrade().ok_or_else(npe)?;
            let l = super::exposed_inventory_item::items_list(&owner)?;
            ret(cf, Object::Userdata(l))
        },
        // ItemContainer.contains(InventoryItem): `items.contains(item)`, the container's own list only (a loaded item
        // is in its player's inventory; the overloads taking a type name are NOT PORTED)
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
            let mine = match u.as_any().downcast_ref::<PlayerInventoryObject>() {
                Some(inv) => inv.owner.ptr_eq(&item.owner),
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
            let l = super::exposed_inventory_item::items_list(&owner)?;
            let item = l.0.borrow().get(b.index).cloned().ok_or_else(npe)?;
            ret(cf, item)
        },
        // ItemContainer.getItemsFromCategory: getAllCategory, a new list of the items whose getCategory equals it (the
        // player's inventory; a Lua-made container's is empty; a bag's inner items NOT PORTED)
        "getItemsFromCategory" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let cat = super::exposed_methods::string_arg(cf, 1)?.ok_or_else(npe)?;
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            let mut out = Vec::new();
            if let Some(inv) = u.as_any().downcast_ref::<PlayerInventoryObject>() {
                let owner = inv.owner.upgrade().ok_or_else(npe)?;
                let l = super::exposed_inventory_item::items_list(&owner)?;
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
                return Err(not_ported("ItemContainer.getItemsFromCategory of a bag"));
            }
            ret(
                cf,
                Object::Userdata(Rc::new(super::exposed_methods::ArrayListObject(
                    RefCell::new(out),
                ))),
            )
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

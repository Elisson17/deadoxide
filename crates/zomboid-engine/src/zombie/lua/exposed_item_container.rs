//! zombie.inventory.ItemContainer made from Lua (`ItemContainer.new`, the inventory page's floor container) as a Lua
//! value. A player's own inventory is `exposed_player::PlayerInventoryObject`.
use std::cell::RefCell;
use std::rc::Rc;

use super::exposed_methods::{
    bool_arg, npe, ret, ret_bool, ret_float, ret_int, ret_str, string_arg, type_error, want_args,
};
use super::exposed_player::PlayerInventoryObject;
use super::exposer::{class_named, Fail, Imp};
use crate::se::krka::kahlua::vm::coroutine::FrameRef;
use crate::se::krka::kahlua::vm::object::{JavaClass, Object, Throwable, Userdata};
use crate::zombie::inventory::item_container::ItemContainer;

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

/// Runs `f` on the receiver's ItemContainer (a Lua-made one or a player's inventory) and, when its parent is an
/// IsoGameCharacter, that character's maxWeight.
fn with_container<R>(
    cf: &FrameRef,
    f: impl FnOnce(&mut ItemContainer, Option<i32>) -> R,
) -> Result<R, Fail> {
    let Object::Userdata(u) = cf.get(0) else {
        return Err(npe());
    };
    if let Some(o) = u.as_any().downcast_ref::<ContainerObject>() {
        return Ok(f(&mut o.c.borrow_mut(), None));
    }
    let inv = u
        .as_any()
        .downcast_ref::<PlayerInventoryObject>()
        .ok_or_else(|| type_error(ITEM_CONTAINER, &Object::Userdata(u.clone())))?;
    let owner = inv.owner.upgrade().ok_or_else(npe)?;
    let mut p = owner.player.borrow_mut();
    Ok(f(&mut p.character.inventory, Some(owner.max_weight)))
}

/// ItemContainer.getCapacity of a container with no vehicle part and no containing item: `min(capacity, 100)`.
fn get_capacity(c: &ItemContainer) -> i32 {
    c.capacity.min(100)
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
            let v = with_container(cf, |c, _| get_capacity(c))?;
            ret_int(cf, v)
        },
        // ItemContainer.getEffectiveCapacity: getCapacity, scaled by the Organized/Disorganized traits of `chr` unless
        // the parent is a character or a body or the type is "floor" (the trait case is NOT PORTED)
        "getEffectiveCapacity" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let chr_nil = cf.get(1).is_nil();
            let (cap, plain) = with_container(cf, |c, parent_max_weight| {
                (
                    get_capacity(c),
                    chr_nil || parent_max_weight.is_some() || c.r#type == "floor",
                )
            })?;
            if !plain {
                return Err(not_ported(
                    "ItemContainer.getEffectiveCapacity with the character's traits",
                ));
            }
            ret_int(cf, cap)
        },
        // ItemContainer.getMaxWeight: the parent character's getMaxWeight, else getCapacity
        "getMaxWeight" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_container(cf, |c, w| w.unwrap_or_else(|| get_capacity(c)))?;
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

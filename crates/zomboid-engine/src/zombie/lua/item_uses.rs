//! The uses of an item (`uses`; a Food counts its hunger, a DrainableComboItem weighs by them) over the session's items.
use std::rc::Rc;

use super::container_items::with_script_and_all;
use super::exposed_inventory_item::{item_arg, write_item};
use super::exposed_methods::{int_arg, ret_float, ret_int, want_args};
use super::exposed_player::weight_of_script;
use super::exposer::{Fail, Imp, JavaStatics};
use super::item_place::{item_of, read_item};
use crate::se::krka::kahlua::vm::object::Userdata;
use crate::zombie::inventory::inventory_item::{InventoryItem, ItemKind, ItemType};
use crate::zombie::inventory::item_picker_roll::{script_actual_weight, script_float, script_str};

/// InventoryItem.getCurrentUses: `uses`; that of a Food with a base hunger `(int) abs(hungChange * 100)`.
pub(super) fn current_uses(i: &InventoryItem) -> i32 {
    match &i.kind {
        ItemKind::Food(f) if f.base_hunger != 0.0 => (f.hung_change * 100.0f32).abs() as i32,
        _ => i.uses,
    }
}

/// InventoryItem.setCurrentUses. Food: with a base hunger, consumeHunger of the uses gone; DrainableComboItem: updateWeight.
pub(super) fn set_current_uses(
    s: &Rc<JavaStatics>,
    item: &Rc<dyn Userdata>,
    uses: i32,
) -> Result<(), Fail> {
    let at = item_of(item)?.place();
    write_item(&at, |i| {
        let current = current_uses(i);
        match &mut i.kind {
            ItemKind::Food(f) if f.base_hunger != 0.0 => {
                f.consume_hunger((current - uses.max(0)) as f32 / 100.0f32);
            }
            ItemKind::Food(_) => i.uses = uses.max(0),
            _ => i.uses = uses,
        }
    })?;
    update_weight(s, item)
}

/// `uses = newUses` (setCurrentUsesFloat), then a drainable's updateWeight.
pub(super) fn set_uses_field(
    s: &Rc<JavaStatics>,
    item: &Rc<dyn Userdata>,
    uses: i32,
) -> Result<(), Fail> {
    write_item(&item_of(item)?.place(), |i| i.uses = uses)?;
    update_weight(s, item)
}

fn update_weight(s: &Rc<JavaStatics>, item: &Rc<dyn Userdata>) -> Result<(), Fail> {
    if read_item(item, |i| Ok(i.item_type == ItemType::Drainable))? {
        let at = item_of(item)?.place();
        if let Some(w) = drainable_weight(s, item)? {
            write_item(&at, |i| i.custom_weight = Some(w.max(0.0)))?;
        }
    }
    Ok(())
}

/// zombie.inventory.types.DrainableComboItem.updateWeight: the custom weight it sets, None where it sets none.
fn drainable_weight(s: &Rc<JavaStatics>, item: &Rc<dyn Userdata>) -> Result<Option<f32>, Fail> {
    with_script_and_all(s, item, |i, script, scripts| {
        let full = script_actual_weight(script);
        let used = i.uses as f32 * script_float(script, "useDelta");
        let mut weight = None;
        if let Some(replace) = script_str(script, "replaceOnDeplete") {
            if used >= 1.0f32 {
                return Some(full);
            }
            if let Some(empty) = weight_of_script(scripts, &script.module, replace) {
                weight = Some((full - empty) * used + empty);
            }
        }
        let empty = script_float(script, "weightEmpty");
        if empty != 0.0 {
            weight = Some((full - empty) * used + empty);
        }
        weight
    })
}

pub(super) fn method(name: &str) -> Option<Imp> {
    Some(match name {
        "getCurrentUses" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = read_item(&item_arg(cf, 0)?, |i| Ok(current_uses(i)))?;
            ret_int(cf, v)
        },
        // InventoryItem.getUses: `uses`, of a Food too
        "getUses" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = read_item(&item_arg(cf, 0)?, |i| Ok(i.uses))?;
            ret_int(cf, v)
        },
        "setCurrentUses" => |s, _, cf, n| {
            want_args(n, true, 1)?;
            set_current_uses(s, &item_arg(cf, 0)?, int_arg(cf, 1)?)?;
            Ok(0)
        },
        // InventoryItem.getMaxUses: 1; DrainableComboItem and WeaponPart `(int) floor(1 / useDelta)`, Food
        // `(int) abs(baseHunger * 100)` (a Food without a base hunger: as InventoryItem)
        "getMaxUses" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let v = max_uses(s, &item_arg(cf, 0)?)?;
            ret_int(cf, v)
        },
        // InventoryItem.getCurrentUsesFloat: `uses / getMaxUses()`; Food `abs(hungChange)`, a drainable or weapon part
        // `uses * useDelta`
        "getCurrentUsesFloat" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let u = item_arg(cf, 0)?;
            let v = with_script_and_all(s, &u, |i, script, _| match (&i.kind, i.item_type) {
                (ItemKind::Food(f), _) if f.base_hunger != 0.0 => f.hung_change.abs(),
                (_, ItemType::Drainable | ItemType::WeaponPart) => {
                    i.uses as f32 * script_float(script, "useDelta")
                }
                _ => i.uses as f32,
            })?;
            ret_float(cf, v)
        },
        _ => return None,
    })
}

fn max_uses(s: &Rc<JavaStatics>, u: &Rc<dyn Userdata>) -> Result<i32, Fail> {
    with_script_and_all(s, u, |i, script, _| match (&i.kind, i.item_type) {
        (ItemKind::Food(f), _) if f.base_hunger != 0.0 => (f.base_hunger * 100.0f32).abs() as i32,
        (_, ItemType::Drainable | ItemType::WeaponPart) => {
            f64::from(1.0f32 / script_float(script, "useDelta")).floor() as i32
        }
        _ => 1,
    })
}

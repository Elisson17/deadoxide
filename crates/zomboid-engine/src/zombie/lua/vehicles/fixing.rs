//! zombie.inventory.FixingManager and zombie.scripting.objects.Fixing as the mechanics window and the item menu use
//! them. NOT PORTED: `usedInFixer`, the setters and constructors (no Lua of the game calls them), a gun used up as a
//! fixer while it holds parts or ammunition.
use std::rc::Rc;
use std::sync::Arc;

use super::Cx;
use crate::se::krka::kahlua::vm::coroutine::FrameRef;
use crate::se::krka::kahlua::vm::object::{JavaClass, Object, Userdata};
use crate::zombie::inventory::inventory_item::{ItemKind, ItemType};
use crate::zombie::lua::container_search::list_result;
use crate::zombie::lua::crafting::item_ops::set_condition;
use crate::zombie::lua::exposed_doors::{as_player, player_arg};
use crate::zombie::lua::exposed_inventory_item::{item_arg, write_item};
use crate::zombie::lua::exposed_item_container::items_of;
use crate::zombie::lua::exposed_methods::{
    npe, ret, ret_float, ret_int, ret_str, type_error, ud, want_args,
};
use crate::zombie::lua::exposed_player::IsoPlayerObject;
use crate::zombie::lua::exposed_xp::add_xp;
use crate::zombie::lua::exposer::{class_named, Fail, Imp};
use crate::zombie::lua::item_place::{
    hand, is_bag, item_of, not_ported, read_item, remove, set_hand,
};
use crate::zombie::lua::item_uses::use_item;
use crate::zombie::lua::new_game_player::{client, perk_level, shared};
use crate::zombie::lua::timed_action::play_sound;
use crate::zombie::scripting::objects::fixing::{Fixer, Fixing};

type Item = Rc<dyn Userdata>;

const FIXING: &str = "zombie.scripting.objects.Fixing";
const FIXER: &str = "zombie.scripting.objects.Fixing$Fixer";
const SKILL: &str = "zombie.scripting.objects.Fixing$FixerSkill";
const MODULE: &str = "zombie.scripting.objects.ScriptModule";

/// A Fixing, one of its parts or its module as a Lua value.
#[derive(Clone)]
struct FixingObject {
    fixing: Arc<Fixing>,
    what: What,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Fixing,
    Fixer(usize),
    GlobalItem,
    /// The fixer (the global item has no skills), the skill
    Skill(usize, usize),
    Module,
}

impl Userdata for FixingObject {
    fn class(&self) -> &'static JavaClass {
        class_named(match self.what {
            What::Fixing => FIXING,
            What::Fixer(_) | What::GlobalItem => FIXER,
            What::Skill(..) => SKILL,
            What::Module => MODULE,
        })
    }
    fn java_to_string(&self) -> String {
        super::java_name(self.class().name, &*self.fixing)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl FixingObject {
    fn of(&self, what: What) -> Object {
        ud(Rc::new(FixingObject {
            fixing: self.fixing.clone(),
            what,
        }))
    }
    fn fixer(&self) -> Result<&Fixer, Fail> {
        match self.what {
            What::Fixer(i) => self.fixing.fixers.get(i),
            What::GlobalItem => self.fixing.global_item.as_ref(),
            _ => None,
        }
        .ok_or_else(npe)
    }
}

fn object_arg(cf: &FrameRef, i: i32, class: &'static str) -> Result<Rc<dyn Userdata>, Fail> {
    match cf.get(i) {
        Object::Userdata(u) if u.class().name == class && u.as_any().is::<FixingObject>() => Ok(u),
        Object::Nil => Err(npe()),
        o => Err(type_error(class, &o)),
    }
}

fn fixing_arg(cf: &FrameRef, i: i32, class: &'static str) -> Result<FixingObject, Fail> {
    let u = object_arg(cf, i, class)?;
    let o = u.as_any().downcast_ref::<FixingObject>();
    o.cloned().ok_or_else(npe)
}

/// zombie.inventory.FixingManager.getFixes
fn get_fixes(cx: &Cx, item: &Item) -> Result<Vec<Object>, Fail> {
    let full_type = read_item(item, |i| Ok(i.full_type.clone()))?;
    let c = client(cx.s)?;
    let all = shared(&c)?;
    let mut out = Vec::new();
    for f in &all.scripts.fixings {
        // testFix.getRequiredItem() is null for a fixing without `Require`
        if f.require.as_ref().ok_or_else(npe)?.contains(&full_type) {
            out.push(ud(Rc::new(FixingObject {
                fixing: f.clone(),
                what: What::Fixing,
            })));
        }
    }
    Ok(out)
}

/// zombie.scripting.objects.Fixing.PredicateRequired over ItemContainer.getAllRecurse: the items of the fixer's type
/// until their uses are enough. The uses counted are added to `uses`.
fn required(
    c: &Item,
    fixer: &Fixer,
    broken: Option<&Item>,
    uses: &mut i32,
    out: &mut Vec<Object>,
) -> Result<(), Fail> {
    let items: Vec<Object> = items_of(c)?.0.borrow().clone();
    let mut bags = Vec::new();
    for o in items {
        let Object::Userdata(u) = o else { continue };
        if is_bag(&u)? {
            bags.push(u.clone());
        }
        if *uses >= fixer.number_of_use || broken.is_some_and(|b| Rc::ptr_eq(b, &u)) {
            continue;
        }
        let item_uses = read_item(&u, |i| {
            Ok(if i.full_type != fixer.fixer_name {
                0
            } else if i.item_type == ItemType::Drainable {
                i.uses
            } else {
                1
            })
        })?;
        if item_uses > 0 {
            *uses += item_uses;
            out.push(Object::Userdata(u));
        }
    }
    for bag in bags {
        let inner: Item = item_of(&bag)?.bag_container(&bag);
        required(&inner, fixer, broken, uses, out)?;
    }
    Ok(())
}

/// zombie.scripting.objects.Fixing.getRequiredFixerItems: whether there are enough (added to `out`), and the uses found
fn required_fixer_items(
    p: &IsoPlayerObject,
    fixer: Option<&Fixer>,
    broken: Option<&Item>,
    out: &mut Vec<Object>,
) -> Result<(bool, i32), Fail> {
    let Some(fixer) = fixer else {
        return Ok((false, 0));
    };
    let inventory: Item = p.inventory.clone();
    let mut uses = 0;
    required(&inventory, fixer, broken, &mut uses, out)?;
    Ok((uses >= fixer.number_of_use, uses))
}

/// zombie.inventory.FixingManager.getChanceOfFail
fn chance_of_fail(broken: &Item, p: &IsoPlayerObject, fixer: &Fixer) -> Result<f64, Fail> {
    let mut result = 3.0f64;
    for skill in fixer.skills.iter().flatten() {
        let level = perk_level(p, &skill.skill_name);
        if level < skill.skill_level {
            result += f64::from((skill.skill_level - level) * 30);
        } else {
            result -= f64::from((level - skill.skill_level) * 5);
        }
    }
    result += f64::from((repaired(broken)? + 1) * 2);
    Ok(result.clamp(0.0, 100.0))
}

fn repaired(item: &Item) -> Result<i32, Fail> {
    read_item(item, |i| Ok(i.have_been_repaired))
}

/// zombie.inventory.FixingManager.getCondRepaired; `at`: `fixing.getFixers().indexOf(fixer)`
fn cond_repaired(
    broken: &Item,
    p: &IsoPlayerObject,
    fixing: &Fixing,
    fixer: &Fixer,
    at: Option<usize>,
) -> Result<f64, Fail> {
    let of_first = match at {
        Some(0) => 50.0,
        Some(1) => 20.0,
        _ => 10.0,
    };
    let mut result = of_first * (1.0 / f64::from(repaired(broken)? + 1));
    for skill in fixer.skills.iter().flatten() {
        let level = perk_level(p, &skill.skill_name);
        if level > skill.skill_level {
            result += f64::from(((level - skill.skill_level) * 5).min(25));
        } else {
            result -= f64::from((skill.skill_level - level) * 15);
        }
    }
    result *= f64::from(fixing.condition_modifier);
    Ok(result.clamp(0.0, 100.0))
}

/// zombie.inventory.FixingManager.fixItem
fn fix_item(
    cx: &mut Cx,
    broken: &Item,
    p: &Rc<IsoPlayerObject>,
    o: &FixingObject,
) -> Result<(), Fail> {
    let fixer = o.fixer()?;
    let at = match o.what {
        What::Fixer(i) => Some(i),
        _ => None,
    };
    let drawn = cx.rand(|r| r.next(100))?;
    if f64::from(drawn) >= chance_of_fail(broken, p, fixer)? {
        // addXp
        for skill in fixer.skills.iter().flatten() {
            let exp = cx.rand(|r| r.next_range(3, 6))?;
            add_xp(cx.s, cx.t, p, &skill.skill_name, exp as f32, true, false)?;
        }
        let part = cond_repaired(broken, p, &o.fixing, fixer, at)?;
        let (condition, max) = read_item(broken, |i| Ok((i.condition, i.condition_max)))?;
        let new_cond = f64::from(max - condition) * (part / 100.0);
        // (int) Math.round
        let mut new_cond = (new_cond + 0.5).floor() as i32;
        if new_cond == 0 {
            new_cond = 1;
        }
        set_condition(cx.s, cx.t, broken, condition + new_cond, false)?;
        let times = repaired(broken)? + 1;
        write_item(&item_of(broken)?.place(), |i| i.have_been_repaired = times)?;
    } else {
        let condition = read_item(broken, |i| Ok(i.condition))?;
        if condition > 0 {
            set_condition(cx.s, cx.t, broken, condition - 1, true)?;
            play_sound(cx.s, p, "FixingItemFailed".into())?;
        }
    }
    use_fixer(cx, p, fixer, broken)?;
    if let Some(global) = &o.fixing.global_item {
        use_fixer(cx, p, global, broken)?;
    }
    Ok(())
}

/// zombie.inventory.FixingManager.useFixer
fn use_fixer(
    cx: &mut Cx,
    p: &Rc<IsoPlayerObject>,
    fixer: &Fixer,
    broken: &Item,
) -> Result<(), Fail> {
    let inventory: Item = p.inventory.clone();
    let mut number_of_use = fixer.number_of_use;
    let mut j = 0;
    loop {
        let found = items_of(&inventory)?.0.borrow().get(j).cloned();
        let Some(Object::Userdata(item)) = found else {
            break;
        };
        // j++ of the original's loop; an item that went leaves the next one at its place
        j += 1;
        if Rc::ptr_eq(&item, broken) {
            continue;
        }
        let of_type = read_item(&item, |i| Ok(i.full_type == fixer.fixer_name))?;
        if of_type {
            let (drainable, uses, tape, loaded_gun) = read_item(&item, |i| {
                let short = i.full_type.split_once('.').map_or("", |(_, t)| t);
                let loaded = match &i.kind {
                    ItemKind::Weapon(w) => {
                        !w.parts.is_empty()
                            || w.contains_clip
                            || w.round_chambered
                            || i.current_ammo_count > 0
                    }
                    _ => false,
                };
                Ok((
                    i.item_type == ItemType::Drainable,
                    i.uses,
                    matches!(short, "DuctTape" | "Scotchtape"),
                    loaded,
                ))
            })?;
            if drainable {
                if tape {
                    play_sound(cx.s, p, "FixWithTape".into())?;
                }
                for _ in 0..uses.min(number_of_use) {
                    use_item(cx.s, cx.t, &item)?;
                    number_of_use -= 1;
                    let list = items_of(&inventory)?;
                    let there = list
                        .0
                        .borrow()
                        .iter()
                        .any(|o| matches!(o, Object::Userdata(u) if Rc::ptr_eq(u, &item)));
                    if !there {
                        j -= 1;
                        break;
                    }
                }
            } else {
                if loaded_gun {
                    return Err(not_ported("FixingManager.useFixer of a loaded weapon"));
                }
                for primary in [false, true] {
                    if hand(p, primary)?.is_some_and(|h| Rc::ptr_eq(&h, &item)) {
                        set_hand(cx.s, cx.t, p, primary, None)?;
                    }
                }
                remove(cx.s, cx.t, &inventory, &item)?;
                j -= 1;
                number_of_use -= 1;
            }
        }
        if number_of_use == 0 {
            break;
        }
    }
    Ok(())
}

pub fn static_method(class: &str, name: &str) -> Option<Imp> {
    if class != "zombie.inventory.FixingManager" {
        return None;
    }
    Some(match name {
        "getFixes" => |s, t, cf, n| {
            want_args(n, false, 1)?;
            let v = get_fixes(&Cx { s, t }, &item_arg(cf, 0)?)?;
            ret(cf, list_result(v))
        },
        "fixItem" => |s, t, cf, n| {
            want_args(n, false, 4)?;
            let item = item_arg(cf, 0)?;
            let p = owner_arg(cf, 1)?;
            fixing_arg(cf, 2, FIXING)?;
            let fixer = fixing_arg(cf, 3, FIXER)?;
            fix_item(&mut Cx { s, t }, &item, &p, &fixer)?;
            ret(cf, Object::Userdata(item))
        },
        "useFixer" => |s, t, cf, n| {
            want_args(n, false, 3)?;
            let p = owner_arg(cf, 0)?;
            let fixer = fixing_arg(cf, 1, FIXER)?;
            use_fixer(&mut Cx { s, t }, &p, fixer.fixer()?, &item_arg(cf, 2)?)?;
            Ok(0)
        },
        "getChanceOfFail" => |_, _, cf, n| {
            want_args(n, false, 4)?;
            let p = owner_arg(cf, 1)?;
            let fixer = fixing_arg(cf, 3, FIXER)?;
            let v = chance_of_fail(&item_arg(cf, 0)?, &p, fixer.fixer()?)?;
            ret(cf, Object::Number(v))
        },
        "getCondRepaired" => |_, _, cf, n| {
            want_args(n, false, 4)?;
            let p = owner_arg(cf, 1)?;
            let fixing = fixing_arg(cf, 2, FIXING)?;
            let fixer = fixing_arg(cf, 3, FIXER)?;
            let at = match fixer.what {
                What::Fixer(i) if Arc::ptr_eq(&fixer.fixing, &fixing.fixing) => Some(i),
                _ => None,
            };
            let item = item_arg(cf, 0)?;
            let v = cond_repaired(&item, &p, &fixing.fixing, fixer.fixer()?, at)?;
            ret(cf, Object::Number(v))
        },
        _ => return None,
    })
}

/// The player of argument `i`, as the Rc its inventory knows
fn owner_arg(cf: &FrameRef, i: i32) -> Result<Rc<IsoPlayerObject>, Fail> {
    let chr = player_arg(cf, i)?.ok_or_else(npe)?;
    let p = as_player(&chr)?;
    p.inventory.owner.upgrade().ok_or_else(npe)
}

fn broken_arg(cf: &FrameRef, i: i32) -> Result<Option<Item>, Fail> {
    match cf.get(i) {
        Object::Nil => Ok(None),
        _ => item_arg(cf, i).map(Some),
    }
}

fn first(items: Vec<Object>, enough: bool) -> Option<Rc<dyn Userdata>> {
    match items.into_iter().next() {
        Some(Object::Userdata(u)) if enough => Some(u),
        _ => None,
    }
}

pub fn instance_method(class: &str, name: &str) -> Option<Imp> {
    Some(match (class, name) {
        (FIXING, "getName") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            ret_str(cf, Some(&fixing_arg(cf, 0, FIXING)?.fixing.name))
        },
        (FIXING, "getModule") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            ret(cf, fixing_arg(cf, 0, FIXING)?.of(What::Module))
        },
        (MODULE, "getName") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            ret_str(cf, Some(&fixing_arg(cf, 0, MODULE)?.fixing.module))
        },
        (FIXING, "getConditionModifier") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            ret_float(cf, fixing_arg(cf, 0, FIXING)?.fixing.condition_modifier)
        },
        (FIXING, "getRequiredItem") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let f = fixing_arg(cf, 0, FIXING)?.fixing;
            let all = f.require.as_ref();
            let list = all.map(|r| list_result(r.iter().map(|i| Object::str(i)).collect()));
            ret(cf, list.unwrap_or(Object::Nil))
        },
        // a LinkedList in the original; Lua reads both the same way
        (FIXING, "getFixers") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let f = fixing_arg(cf, 0, FIXING)?;
            let all = (0..f.fixing.fixers.len()).map(|i| f.of(What::Fixer(i)));
            ret(cf, list_result(all.collect()))
        },
        (FIXING, "getGlobalItem") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let f = fixing_arg(cf, 0, FIXING)?;
            let global = f.fixing.global_item.is_some();
            ret(
                cf,
                if global {
                    f.of(What::GlobalItem)
                } else {
                    Object::Nil
                },
            )
        },
        (FIXING, "haveGlobalItem") => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let f = fixing_arg(cf, 0, FIXING)?.fixing;
            let p = owner_arg(cf, 1)?;
            let mut items = Vec::new();
            let found = required_fixer_items(&p, f.global_item.as_ref(), None, &mut items)?;
            ret(
                cf,
                first(items, found.0).map_or(Object::Nil, Object::Userdata),
            )
        },
        (FIXING, "haveThisFixer") => |_, _, cf, n| {
            want_args(n, true, 3)?;
            fixing_arg(cf, 0, FIXING)?;
            let p = owner_arg(cf, 1)?;
            let fixer = fixing_arg(cf, 2, FIXER)?;
            let broken = broken_arg(cf, 3)?;
            let mut items = Vec::new();
            let found =
                required_fixer_items(&p, Some(fixer.fixer()?), broken.as_ref(), &mut items)?;
            ret(
                cf,
                first(items, found.0).map_or(Object::Nil, Object::Userdata),
            )
        },
        (FIXING, "countUses") => |_, _, cf, n| {
            want_args(n, true, 3)?;
            fixing_arg(cf, 0, FIXING)?;
            let p = owner_arg(cf, 1)?;
            let fixer = fixing_arg(cf, 2, FIXER)?;
            let broken = broken_arg(cf, 3)?;
            let uses =
                required_fixer_items(&p, Some(fixer.fixer()?), broken.as_ref(), &mut Vec::new())?;
            ret_int(cf, uses.1)
        },
        (FIXING, "getRequiredItems") => |_, _, cf, n| {
            want_args(n, true, 3)?;
            let f = fixing_arg(cf, 0, FIXING)?.fixing;
            let p = owner_arg(cf, 1)?;
            let fixer = fixing_arg(cf, 2, FIXER)?;
            let broken = broken_arg(cf, 3)?;
            let broken = broken.as_ref();
            let mut items = Vec::new();
            let mut enough = required_fixer_items(&p, Some(fixer.fixer()?), broken, &mut items)?.0;
            if let (true, Some(global)) = (enough, &f.global_item) {
                enough = required_fixer_items(&p, Some(global), broken, &mut items)?.0;
            }
            ret(
                cf,
                if enough {
                    list_result(items)
                } else {
                    Object::Nil
                },
            )
        },
        (FIXER, "getFixerName") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            ret_str(cf, Some(&fixing_arg(cf, 0, FIXER)?.fixer()?.fixer_name))
        },
        (FIXER, "getNumberOfUse") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            ret_int(cf, fixing_arg(cf, 0, FIXER)?.fixer()?.number_of_use)
        },
        (FIXER, "getFixerSkills") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let f = fixing_arg(cf, 0, FIXER)?;
            let list = match (f.what, &f.fixer()?.skills) {
                (What::Fixer(i), Some(skills)) => {
                    list_result((0..skills.len()).map(|k| f.of(What::Skill(i, k))).collect())
                }
                _ => Object::Nil,
            };
            ret(cf, list)
        },
        (SKILL, "getSkillName") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let f = fixing_arg(cf, 0, SKILL)?;
            ret_str(cf, f.skill().map(|(name, _)| name))
        },
        (SKILL, "getSkillLevel") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let f = fixing_arg(cf, 0, SKILL)?;
            ret_int(cf, f.skill().ok_or_else(npe)?.1)
        },
        _ => return None,
    })
}

impl FixingObject {
    fn skill(&self) -> Option<(&str, i32)> {
        let What::Skill(i, k) = self.what else {
            return None;
        };
        let skill = self.fixing.fixers.get(i)?.skills.as_ref()?.get(k)?;
        Some((&skill.skill_name, skill.skill_level))
    }
}

//! The objects an IsoGameCharacter's fields hold, as Lua values on the session's players[0]: the field's one object
//! (`characterTraits`, `bodyDamage`, `xp`, ...) is one Lua value, made by its getter's first call and kept on the
//! IsoPlayerObject, so the Lua compares it by identity as the original does. Their methods read and write the loaded
//! IsoPlayer; every method not written here is reported as not ported.
use std::rc::{Rc, Weak};

use super::exposed_methods::{
    hash, npe, ret, ret_bool, this, type_error, ud, want_args, ArrayListObject,
};
use super::exposed_player::IsoPlayerObject;
use super::exposer::{class_named, Fail, Imp, JavaObject};
use crate::se::krka::kahlua::vm::coroutine::FrameRef;
use crate::se::krka::kahlua::vm::object::{JavaClass, Object, Userdata};
use crate::zombie::scripting::objects::resource_location::ResourceLocation;

pub const CHARACTER_TRAITS: &str = "zombie.characters.traits.CharacterTraits";
pub const SURVIVOR_DESC: &str = "zombie.characters.SurvivorDesc";
const CHARACTER_TRAIT: &str = "zombie.scripting.objects.CharacterTrait";

/// One object a character's field holds: its owner and its Java class.
pub struct PartObject {
    pub owner: Weak<IsoPlayerObject>,
    pub class: &'static str,
}

impl Userdata for PartObject {
    fn class(&self) -> &'static JavaClass {
        class_named(self.class)
    }
    /// Object.toString: none of these classes overrides it
    fn java_to_string(&self) -> String {
        format!("{}@{:x}", self.class, hash(self))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// The getter of the field whose object is of `class`: the one Lua value of it, made on the first call.
pub fn part(cf: &FrameRef, p: &IsoPlayerObject, class: &'static str) -> super::exposer::Ret {
    let o = p
        .parts
        .borrow_mut()
        .entry(class)
        .or_insert_with(|| {
            let owner = p.inventory.owner.clone();
            Rc::new(PartObject { owner, class })
        })
        .clone();
    ret(cf, Object::Userdata(o))
}

/// The receiver's owner, when the receiver is a PartObject of `class`.
fn owner(cf: &FrameRef, class: &str) -> Result<Rc<IsoPlayerObject>, Fail> {
    let u = this::<PartObject>(cf)?;
    let o = u.as_any().downcast_ref::<PartObject>().ok_or_else(npe)?;
    if o.class != class {
        return Err(npe());
    }
    o.owner.upgrade().ok_or_else(npe)
}

/// The registry location of a CharacterTrait argument (null: NullPointerException, as the map lookups unbox null).
fn trait_arg(cf: &FrameRef, i: i32) -> Result<ResourceLocation, Fail> {
    match cf.get(i) {
        Object::Userdata(u) if u.class().name == CHARACTER_TRAIT => {
            let o = u.as_any().downcast_ref::<JavaObject>().ok_or_else(npe)?;
            ResourceLocation::of(o.id).map_err(|_| npe())
        }
        Object::Nil => Err(npe()),
        o => Err(type_error("CharacterTrait", &o)),
    }
}

/// Runs `f` on a character's `descriptor` when `u` is that field's object (None: `u` is not one). The SurvivorDesc
/// methods (exposed_boot) use it for a character's descriptor as for a descriptor of their own.
pub fn with_descriptor<T>(
    u: &Rc<dyn Userdata>,
    f: impl FnOnce(&mut crate::zombie::characters::survivor_desc::SurvivorDesc) -> T,
) -> Option<Result<T, Fail>> {
    let o = u.as_any().downcast_ref::<PartObject>()?;
    if o.class != SURVIVOR_DESC {
        return None;
    }
    let Some(p) = o.owner.upgrade() else {
        return Some(Err(npe()));
    };
    let mut player = p.player.borrow_mut();
    Some(player.character.descriptor.as_mut().map(f).ok_or_else(npe))
}

pub fn instance_method(class: &str, name: &str) -> Option<Imp> {
    match class {
        CHARACTER_TRAITS => character_traits_method(name),
        PERK => perk_method(name),
        _ => None,
    }
}

/// The static methods this module owns.
pub fn static_method(class: &str, name: &str) -> Option<Imp> {
    Some(match (class, name) {
        // PerkFactory.getPerk(Perk): `return perk`
        ("zombie.characters.skills.PerkFactory", "getPerk") => |_, _, cf, n| {
            super::exposed_client::static_args(n, 1)?;
            match cf.get(0) {
                o @ (Object::Nil | Object::Userdata(_)) => {
                    if let Object::Userdata(u) = &o {
                        if u.class().name != PERK {
                            return Err(type_error("Perk", &o));
                        }
                    }
                    ret(cf, o)
                }
                o => Err(type_error("Perk", &o)),
            }
        },
        _ => return None,
    })
}

const PERK: &str = "zombie.characters.skills.PerkFactory$Perk";
const PERKS: &str = "zombie.characters.skills.PerkFactory$Perks";

/// The receiver Perk's id (a PerkFactory.Perks constant).
fn perk_id(cf: &FrameRef) -> Result<&'static str, Fail> {
    match cf.get(0) {
        Object::Userdata(u) if u.class().name == PERK => {
            Ok(u.as_any().downcast_ref::<JavaObject>().ok_or_else(npe)?.id)
        }
        o => Err(type_error("Perk", &o)),
    }
}

/// The receiver Perk after PerkFactory.init (the client's shared PerkFactory): its AddPerk entry, None for the
/// constants init never adds (None, MAX, ...), which keep the constructor's values (`parent` Perks.None, `name` the
/// id, the xp thresholds 0, `passiv` false).
fn with_perk<T>(
    s: &Rc<super::exposer::JavaStatics>,
    cf: &FrameRef,
    f: impl FnOnce(&'static str, Option<&crate::zombie::characters::skills::perk_factory::Perk>) -> T,
) -> Result<T, Fail> {
    let id = perk_id(cf)?;
    let client = s.state.client.borrow().clone();
    let shared = client.as_ref().and_then(|c| c.shared.get());
    Ok(f(
        id,
        shared.and_then(|sh| sh.perks.perk_list.iter().find(|p| p.id == id)),
    ))
}

/// PerkFactory.Perk.getXpForLevel: `xp1`..`xp10` for levels 1 to 10, -1 otherwise.
fn xp_for_level(
    p: Option<&crate::zombie::characters::skills::perk_factory::Perk>,
    level: i32,
) -> f32 {
    if (1..=10).contains(&level) {
        p.map_or(0, |p| p.xp[(level - 1) as usize]) as f32
    } else {
        -1.0
    }
}

fn perk_method(name: &str) -> Option<Imp> {
    use super::exposed_methods::{int_arg, ret_float, ret_str};
    Some(match name {
        // PerkFactory.Perk.getId / toString: `id`
        "getId" | "toString" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let id = perk_id(cf)?;
            ret_str(cf, Some(id))
        },
        // PerkFactory.Perk.getType: `this`
        "getType" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            perk_id(cf)?;
            let me = cf.get(0);
            ret(cf, me)
        },
        // PerkFactory.Perk.getParent: `parent` (AddPerk's parent; Perks.None from the field's initialiser)
        "getParent" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let parent = with_perk(s, cf, |_, p| p.map_or("None", |p| p.parent))?;
            ret(cf, s.field(PERKS, parent))
        },
        // PerkFactory.Perk.getName: `name` (init's translated `IGUI_perks_` text, the id before)
        "getName" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let name = with_perk(s, cf, |id, p| p.map_or(id.to_string(), |p| p.name.clone()))?;
            ret_str(cf, Some(&name))
        },
        // PerkFactory.Perk.isPassiv: `passiv`
        "isPassiv" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_perk(s, cf, |_, p| p.is_some_and(|p| p.passiv))?;
            ret_bool(cf, v)
        },
        // PerkFactory.Perk.getXpForLevel(int)
        "getXpForLevel" => |s, _, cf, n| {
            want_args(n, true, 1)?;
            let level = int_arg(cf, 1)?;
            let v = with_perk(s, cf, |_, p| xp_for_level(p, level))?;
            ret_float(cf, v)
        },
        // PerkFactory.Perk.getTotalXpForLevel(int): the sum, as an int, of getXpForLevel(1..level) other than -1
        "getTotalXpForLevel" => |s, _, cf, n| {
            want_args(n, true, 1)?;
            let level = int_arg(cf, 1)?;
            let v = with_perk(s, cf, |_, p| {
                let mut total = 0i32;
                for i in 1..=level {
                    let xp = xp_for_level(p, i);
                    if xp != -1.0 {
                        total = (total as f32 + xp) as i32;
                    }
                }
                total as f32
            })?;
            ret_float(cf, v)
        },
        _ => return None,
    })
}

fn character_traits_method(name: &str) -> Option<Imp> {
    Some(match name {
        // CharacterTraits.getKnownTraits: `new ArrayList<>(this.knownTraits)`, the CharacterTrait constants in the
        // order they were added (CharacterTraits.load adds them in the saved order)
        "getKnownTraits" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let p = owner(cf, CHARACTER_TRAITS)?;
            let known = p.player.borrow().character.traits.known_traits.clone();
            let v = known
                .iter()
                .map(|l| super::exposed_definitions::registry_constant(s, CHARACTER_TRAIT, l))
                .collect();
            ret(cf, ud(Rc::new(ArrayListObject(std::cell::RefCell::new(v)))))
        },
        // CharacterTraits.get: `this.traits.get(characterTrait)` (every registered trait is a key, false until set)
        "get" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let p = owner(cf, CHARACTER_TRAITS)?;
            let l = trait_arg(cf, 1)?;
            let v = p.player.borrow().character.traits.get(&l);
            ret_bool(cf, v)
        },
        _ => return None,
    })
}

//! zombie.characters.IsoPlayer as a Lua value: the session's players[0] (`IsoCell.LoadPlayer`), with the methods the
//! game's Lua calls on it written so far. Every other method is reported as not ported.
use std::cell::RefCell;
use std::rc::Rc;

use super::exposed_methods::{hash, npe, ret, ret_bool, ret_int, this, want_args};
use super::exposer::{class_named, Fail, Imp};
use crate::se::krka::kahlua::vm::object::{JavaClass, Object, Throwable, Userdata};
use crate::zombie::characters::iso_player::IsoPlayer;
use crate::zombie::scripting::objects::resource_location::ResourceLocation;

/// One IsoPlayer: the loaded state plus the fields the load does not write (their initialisers or what the
/// constructor sets).
pub struct IsoPlayerObject {
    pub player: RefCell<IsoPlayer>,
    /// `playerIndex` (0 for `new IsoPlayer(cell)`: the field's default)
    pub player_index: i32,
    /// IsoGameCharacter.health (`1.0F`, not saved)
    pub health: f32,
    /// the CharacterInputComponent the constructor adds: `joypadBind` -1 until a joypad is bound (the port binds none)
    pub joypad_bind: i32,
    /// IsoGameCharacter.characterActions (`new Stack<>()`): no timed action runs in the session yet
    pub character_actions: Rc<StackObject>,
}

/// java.util.Stack as a Lua value (the methods the game's Lua calls on a character's actions).
#[derive(Default)]
pub struct StackObject(pub RefCell<Vec<Object>>);

impl Userdata for StackObject {
    fn class(&self) -> &'static JavaClass {
        class_named("java.util.Stack")
    }
    fn java_to_string(&self) -> String {
        // AbstractCollection.toString of an empty stack; elements are NOT PORTED
        if self.0.borrow().is_empty() {
            "[]".into()
        } else {
            format!("java.util.Stack@{:x}", hash(self))
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl IsoPlayerObject {
    pub fn new(player: IsoPlayer) -> IsoPlayerObject {
        IsoPlayerObject {
            player: RefCell::new(player),
            player_index: 0,
            health: 1.0,
            joypad_bind: -1,
            character_actions: Rc::new(StackObject::default()),
        }
    }
}

impl Userdata for IsoPlayerObject {
    fn class(&self) -> &'static JavaClass {
        class_named("zombie.characters.IsoPlayer")
    }
    fn java_to_string(&self) -> String {
        format!("zombie.characters.IsoPlayer@{:x}", hash(self))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

fn me(cf: &crate::se::krka::kahlua::vm::coroutine::FrameRef) -> Result<Rc<dyn Userdata>, Fail> {
    this::<IsoPlayerObject>(cf)
}

fn not_ported(what: &str) -> Fail {
    Fail::Lua(Throwable::Java {
        class: "java.lang.RuntimeException",
        message: Some(format!("not ported: {what}")),
    })
}

macro_rules! player {
    ($cf:expr, $p:ident, $body:expr) => {{
        let u = me($cf)?;
        let $p = u
            .as_any()
            .downcast_ref::<IsoPlayerObject>()
            .ok_or_else(npe)?;
        $body
    }};
}

/// IsoGameCharacter.hasTrait(CharacterTrait...): any of them (`CharacterTrait.registerBase(id)`: the "base"
/// namespace).
fn has_trait(p: &IsoPlayerObject, ids: &[&str]) -> bool {
    let player = p.player.borrow();
    ids.iter()
        .any(|id| ResourceLocation::of(id).is_ok_and(|r| player.character.traits.get(&r)))
}

fn stack_method(name: &str) -> Option<Imp> {
    Some(match name {
        // Vector.isEmpty / size
        "isEmpty" | "empty" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let u = this::<StackObject>(cf)?;
            let s = u.as_any().downcast_ref::<StackObject>().ok_or_else(npe)?;
            let empty = s.0.borrow().is_empty();
            ret_bool(cf, empty)
        },
        "size" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let u = this::<StackObject>(cf)?;
            let s = u.as_any().downcast_ref::<StackObject>().ok_or_else(npe)?;
            let len = s.0.borrow().len() as i32;
            ret_int(cf, len)
        },
        _ => return None,
    })
}

pub fn instance_method(class: &str, name: &str) -> Option<Imp> {
    if class == "java.util.Stack" {
        return stack_method(name);
    }
    if class != "zombie.characters.IsoPlayer" {
        return None;
    }
    Some(match name {
        // IsoPlayer.getIndex / getPlayerNum: `playerIndex`
        "getIndex" | "getPlayerNum" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            player!(cf, p, ret_int(cf, p.player_index))
        },
        // CharacterInputComponentEntity.getJoypadBind: the input component's `joypadBind`
        "getJoypadBind" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            player!(cf, p, ret_int(cf, p.joypad_bind))
        },
        // IsoGameCharacter.isDead: `health <= 0 || bodyDamage != null && bodyDamage.getHealth() <= 0`
        // (BodyDamage.getHealth: getOverallBodyHealth)
        "isDead" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            player!(cf, p, {
                let dead = p.health <= 0.0
                    || p.player.borrow().character.body_damage.overall_body_health <= 0.0;
                ret_bool(cf, dead)
            })
        },
        // IsoGameCharacter.isInventive: hasTrait(INVENTIVE, INVENTIVE_PROF)
        "isInventive" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            player!(
                cf,
                p,
                ret_bool(cf, has_trait(p, &["Inventive", "Inventive_prof"]))
            )
        },
        // IsoGameCharacter.getPrimaryHandItem: `leftHandItem`; an item object is NOT PORTED yet, so only null returns
        "getPrimaryHandItem" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            player!(cf, p, {
                if p.player.borrow().character.left_hand.is_some() {
                    return Err(not_ported(
                        "zombie.characters.IsoGameCharacter.getPrimaryHandItem (an item)",
                    ));
                }
                ret(cf, Object::Nil)
            })
        },
        // IsoGameCharacter.getVehicle: `vehicle`, null after IsoPlayer.load (a saved vehicle seat is restored when
        // the vehicle loads, NOT PORTED)
        "getVehicle" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            player!(cf, p, {
                if p.player.borrow().saved_vehicle.is_some() {
                    return Err(not_ported(
                        "zombie.characters.IsoGameCharacter.getVehicle (a saved seat)",
                    ));
                }
                ret(cf, Object::Nil)
            })
        },
        // IsoMovingObject.getX / getY / getZ
        "getX" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            player!(cf, p, {
                let v = p.player.borrow().character.moving.x;
                super::exposed_methods::ret_float(cf, v)
            })
        },
        "getY" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            player!(cf, p, {
                let v = p.player.borrow().character.moving.y;
                super::exposed_methods::ret_float(cf, v)
            })
        },
        "getZ" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            player!(cf, p, {
                let v = p.player.borrow().character.moving.z;
                super::exposed_methods::ret_float(cf, v)
            })
        },
        // IsoGameCharacter.getCurrentState: the state machine's `currentState`, null until a changeState. PLACEHOLDER
        // in time: the session runs no IsoPlayer.update, which in the original enters a state on the first update
        "getCurrentState" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            player!(cf, p, {
                let _ = p;
                ret(cf, Object::Nil)
            })
        },
        // IsoPlayer.isLocalPlayer: one of players[0..numPlayers) (numPlayers 1) is this one; never on a server
        "isLocalPlayer" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let me = me(cf)?;
            let local = s.state.iso_players.borrow()[..1]
                .iter()
                .flatten()
                .any(|o| matches!(o, Object::Userdata(u) if Rc::ptr_eq(u, &me)));
            ret_bool(cf, local)
        },
        // IsoGameCharacter.getCharacterActions: `characterActions`
        "getCharacterActions" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            player!(
                cf,
                p,
                ret(cf, Object::Userdata(p.character_actions.clone()))
            )
        },
        // IsoGameCharacter.getPerkLevel: the level of `getPerkInfo(perk)` (the first perkList entry of that perk),
        // 0 when none
        "getPerkLevel" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let perk = match cf.get(1) {
                Object::Userdata(u)
                    if u.class().name == "zombie.characters.skills.PerkFactory$Perk" =>
                {
                    u.as_any()
                        .downcast_ref::<super::exposer::JavaObject>()
                        .map(|o| o.id)
                        .ok_or_else(npe)?
                }
                Object::Nil => "",
                o => return Err(super::exposed_methods::type_error("Perk", &o)),
            };
            player!(cf, p, {
                let level = p
                    .player
                    .borrow()
                    .character
                    .xp
                    .perk_list
                    .iter()
                    .find(|(id, _)| id == perk)
                    .map_or(0, |(_, l)| *l);
                ret_int(cf, level)
            })
        },
        _ => return None,
    })
}

/// The Lua object of players[0], made by `IsoCell.LoadPlayer`.
pub fn object(p: &Rc<IsoPlayerObject>) -> Object {
    Object::Userdata(p.clone())
}

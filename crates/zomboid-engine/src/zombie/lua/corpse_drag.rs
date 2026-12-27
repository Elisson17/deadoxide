//! IsoGameCharacter.pickUpCorpse and what the scripts ask about a dragged corpse. The body that drags and the corpse that
//! stands again as a zombie are the client's (`characters::grapple`); it tells the session `grapple.on`,
//! `grapple.dragging` and `grapple.state` (PlayerDraggingCorpse runs).
//! NOT PORTED: throwing the corpse over a fence, out of a window or into a container, and taking one out of a container.
use std::rc::Rc;

use super::exposed_doors::{map_object, path_owner, request, At, BehaviorResult, WorldRequest};
use super::exposed_methods::{
    bool_arg, npe, ret, ret_bool, string_arg_nn, want_args, ArrayListObject,
};
use super::exposed_player::{player_receiver, with_world, IsoPlayerObject, MapObjectObject};
use super::exposer::{Fail, Imp, JavaStatics};
use super::item_place::not_ported;
use crate::se::krka::kahlua::vm::kahlua_thread::KahluaThread;
use crate::se::krka::kahlua::vm::object::Object;
use crate::zombie::iso::iso_grid_square::GetSquare;

type Js = Rc<JavaStatics>;

/// IsoDeadBody.canPickUpBodyFromSquare
fn can_pick_up_from(s: &Js, from: At, to: At) -> Result<bool, Fail> {
    let reach = with_world(s, |g, sm| {
        let square = |(x, y, z): At| g.get_grid_square(x, y, z);
        Ok(match (square(from), square(to)) {
            (Some(a), Some(b)) => a.can_reach_to(b, sm, g),
            _ => false,
        })
    })?;
    Ok(reach && super::fire::fire_at(s, to).is_none())
}

/// IsoDeadBody.canBeGrabbed
fn can_be_grabbed(s: &Js, o: &MapObjectObject) -> bool {
    let person = (o.corpse.as_ref()).is_some_and(|c| c.animal.borrow().is_none());
    let here = super::corpse_object::on_square(s, o.at);
    person && here.iter().any(|v| std::ptr::eq(v.as_ref(), o))
}

/// IsoPlayer.findClosestCorpseOnGroundToPickup
fn closest(s: &Js, p: &IsoPlayerObject) -> Result<Option<Rc<MapObjectObject>>, Fail> {
    let Some(from) = super::world_click::current(p) else {
        return Ok(None);
    };
    let (x, y) = {
        let m = &p.player.borrow().character.moving;
        (m.x, m.y)
    };
    let mut best: Option<(f32, Rc<MapObjectObject>)> = None;
    for to_x in from.0 - 1..=from.0 + 1 {
        for to_y in from.1 - 1..=from.1 + 1 {
            let to = (to_x, to_y, from.2);
            if !can_pick_up_from(s, from, to)? {
                continue;
            }
            for o in super::corpse_object::on_square(s, to) {
                if !can_be_grabbed(s, &o) {
                    continue;
                }
                let [bx, by, ..] = o.corpse.as_ref().ok_or_else(npe)?.place();
                let (dx, dy) = (x - bx, y - by);
                let d = dx * dx + dy * dy;
                if !best.as_ref().is_some_and(|(b, _)| d >= *b) {
                    best = Some((d, o));
                }
            }
        }
    }
    Ok(best.map(|(_, o)| o))
}

pub(super) fn is_dragging(p: &IsoPlayerObject) -> bool {
    p.actions.is_true("grapple.dragging")
}

pub(super) fn is_grappling(p: &IsoPlayerObject) -> bool {
    p.actions.is_true("grapple.on")
}

pub(super) fn player_method(name: &str) -> Option<Imp> {
    Some(match name {
        "isDraggingCorpse" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = is_dragging(&*player_receiver(cf)?);
            ret_bool(cf, v)
        },
        "isGrappling" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = is_grappling(&*player_receiver(cf)?);
            ret_bool(cf, v)
        },
        // IsoGameCharacter.pickUpCorpse: IsoDeadBody.Grappled and what follows are the client's
        "pickUpCorpse" => |s, _, cf, n| {
            want_args(n, true, 2)?;
            player_receiver(cf)?;
            let Object::Userdata(u) = cf.get(1) else {
                return Ok(0); // "Body is null."
            };
            let kind = string_arg_nn(cf, 2)?;
            let o = map_object(&u)?;
            let c = o.corpse.as_ref().ok_or_else(npe)?;
            // reanimateZombieForGrapple of an animal, or a fake dead: no grapple
            if c.animal.borrow().is_some() || c.body().fake_dead {
                return Ok(0);
            }
            let (at, place) = (o.at, c.place());
            request(s, WorldRequest::PickUpCorpse { at, place, kind });
            Ok(0)
        },
        // IGrappleable.setDoGrappleLetGo: setDoContinueGrapple(false)
        "setDoGrappleLetGo" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            player_receiver(cf)?;
            request(s, WorldRequest::LetGoOfCorpse);
            Ok(0)
        },
        // `true` is what a grapple starts with
        "setDoContinueGrapple" => |s, _, cf, n| {
            want_args(n, true, 1)?;
            player_receiver(cf)?;
            if !bool_arg(cf, 1)? {
                request(s, WorldRequest::LetGoOfCorpse);
            }
            Ok(0)
        },
        "setDoGrapple" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            player_receiver(cf)?;
            if bool_arg(cf, 1)? {
                return Err(not_ported("IsoGameCharacter.setDoGrapple(true)"));
            }
            Ok(0)
        },
        // PLACEHOLDER: no container takes a corpse or holds one, so the menu offers neither
        "getContextWorldSuitableContainersToDropCorpseInObjects"
        | "getSuitableContainersToDropCorpseInSquare"
        | "getContextWorldContainersWithHumanCorpse"
        | "getSuitableContainersWithHumanCorpseInSquare" => |_, _, cf, _| {
            player_receiver(cf)?;
            ret(cf, Object::Userdata(Rc::new(ArrayListObject::default())))
        },
        "findClosestCorpseOnGroundToPickup" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let p = player_receiver(cf)?;
            let found = if is_dragging(&p) {
                None
            } else {
                closest(s, &p)?
            };
            ret(cf, found.map_or(Object::Nil, |o| Object::Userdata(o)))
        },
        _ => return None,
    })
}

pub(super) fn body_method(name: &str) -> Option<Imp> {
    Some(match name {
        "canBeGrabbed" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let Object::Userdata(u) = cf.get(0) else {
                return Err(npe());
            };
            let v = can_be_grabbed(s, map_object(&u)?);
            ret_bool(cf, v)
        },
        _ => return None,
    })
}

/// PathFindBehavior2.getGrabCorpseLocations of a person's corpse: its head, its legs, else itself
fn grab_places(s: &Js, o: &MapObjectObject) -> Result<Vec<[f32; 3]>, Fail> {
    let c = o.corpse.as_ref().ok_or_else(npe)?;
    let [x, y, z, angle] = c.place();
    let turned = f64::from(angle) + std::f64::consts::FRAC_PI_2;
    // the second column of the rotation
    let forward = [-(turned.sin() as f32) * 0.9, turned.cos() as f32 * 0.9];
    let (ahead, behind) = (
        [x + forward[0], y + forward[1], z],
        [x - forward[0], y - forward[1], z],
    );
    let (head, legs) = if c.body().fall_on_front {
        (behind, ahead)
    } else {
        (ahead, behind)
    };
    let square = |p: [f32; 3]| {
        let [x, y, z] = p.map(|v| v.floor() as i32);
        (x, y, z)
    };
    let usable = |p: [f32; 3]| -> Result<bool, Fail> {
        Ok(can_be_grabbed(s, o) && can_pick_up_from(s, square(p), o.at)?)
    };
    let mut to = Vec::new();
    for p in [head, legs] {
        if usable(p)? {
            to.push(p);
        }
    }
    if to.is_empty() && usable([x, y, z])? {
        to.push([x, y, z]);
    }
    Ok(to)
}

pub(super) fn path_method(name: &str) -> Option<Imp> {
    Some(match name {
        "pathToGrabCorpse" => |s, _, cf, n| {
            want_args(n, true, 1)?;
            let p = path_owner(cf)?;
            let Object::Userdata(body) = cf.get(1) else {
                return Err(npe());
            };
            let o = map_object(&body)?;
            if o.corpse
                .as_ref()
                .is_some_and(|c| c.animal.borrow().is_some())
            {
                return Err(not_ported("pathToGrabCorpse to an animal's corpse"));
            }
            let to = grab_places(s, o)?;
            let w = &p.walk;
            w.number.set(w.number.get().wrapping_add(1));
            // the original keeps its last goal when there is no place to grab from; that walk has ended
            let Some(first) = to.first() else {
                w.result.set(BehaviorResult::Failed);
                return Ok(0);
            };
            w.result.set(BehaviorResult::Working);
            w.target_z.set(first[2]);
            let number = w.number.get();
            let direct = false;
            request(s, WorldRequest::WalkToPoint { number, to, direct });
            Ok(0)
        },
        _ => return None,
    })
}

/// The Lua event of IsoGameCharacter.OnAnimEvent_GrapplerLetGo
pub(super) fn anim_event(
    s: &Js,
    t: &mut KahluaThread,
    p: &Rc<IsoPlayerObject>,
    name: &str,
    parameter: &str,
) -> Result<(), Fail> {
    if name.eq_ignore_ascii_case("GrapplerLetGo") {
        let args = [Object::Userdata(p.clone()), Object::str(parameter)];
        s.events
            .trigger_event("GrapplerLetGo", &s.env()?, t, &args)?;
    }
    Ok(())
}

/// The Lua event of zombie.characters.IsoPlayer.doContext with nothing to use at hand
pub(super) fn context_key(
    s: &Js,
    t: &mut KahluaThread,
    p: &Rc<IsoPlayerObject>,
    ms: i32,
) -> Result<(), Fail> {
    super::timed_action::retrigger_first(p);
    let args = [Object::Userdata(p.clone()), Object::Number(f64::from(ms))];
    s.events
        .trigger_event("OnContextKey", &s.env()?, t, &args)?;
    Ok(())
}

/// PlayerDraggingCorpse.execute
pub(super) fn update(t: &mut KahluaThread, p: &IsoPlayerObject) -> Result<(), Fail> {
    if p.actions.is_true("grapple.state")
        && !(is_dragging(p) && super::timed_action::first_allowed_while_dragging(p)?)
    {
        super::timed_action::stop_all_actions(t, p)?;
    }
    Ok(())
}

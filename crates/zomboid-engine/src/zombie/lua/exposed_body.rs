//! What the character window's tabs read of a character, on the session's player: its XP (IsoGameCharacter.XP), the
//! injuries of a BodyPart and of the BodyDamage, the Thermoregulator with its nodes, and
//! IsoGameCharacter.getBodyPartClothingDefense.
use super::exposed_character::{
    body_part_type_arg, owner, owner_index, part_object, BODY_DAMAGE, BODY_PART,
};
use super::exposed_methods::{
    bool_arg, npe, ret, ret_bool, ret_float, ret_int, ret_str, type_error, want_args,
};
use super::exposed_player::{script_of, IsoPlayerObject};
use super::exposer::{Fail, Imp, JavaObject, JavaStatics};
use crate::se::krka::kahlua::j2se::kahlua_table_impl::KahluaTableImpl;
use crate::se::krka::kahlua::vm::coroutine::FrameRef;
use crate::se::krka::kahlua::vm::object::Object;
use crate::zombie::characters::body_damage::body_part::BodyPart;
use crate::zombie::characters::body_damage::body_part_type as bpt;
use crate::zombie::characters::body_damage::metabolics::Metabolics;
use crate::zombie::characters::body_damage::thermoregulator::{ThermalNode, Thermoregulator, CORE};
use crate::zombie::core::math::pz_math::{clamp, lerp};
use crate::zombie::inventory::inventory_item::ItemKind;
use crate::zombie::inventory::item_picker_roll::{script_complex, script_float};
use std::rc::Rc;

pub const XP: &str = "zombie.characters.IsoGameCharacter$XP";
const THERMOREGULATOR: &str = "zombie.characters.BodyDamage.Thermoregulator";
const THERMAL_NODE: &str = "zombie.characters.BodyDamage.Thermoregulator$ThermalNode";
const PERK: &str = "zombie.characters.skills.PerkFactory$Perk";

pub fn instance_method(class: &str, name: &str) -> Option<Imp> {
    match class {
        XP => xp_method(name),
        BODY_DAMAGE => body_damage_method(name),
        BODY_PART => body_part_method(name),
        THERMOREGULATOR => thermoregulator_method(name),
        THERMAL_NODE => thermal_node_method(name),
        "zombie.audio.MusicIntensityConfig" => music_method(name),
        "zombie.characters.IsoPlayer" => player_method(name),
        _ => None,
    }
}

/// A PerkFactory.Perk argument's id; None for null.
fn perk_arg(cf: &FrameRef, i: i32) -> Result<Option<&'static str>, Fail> {
    match cf.get(i) {
        Object::Nil => Ok(None),
        Object::Userdata(u) if u.class().name == PERK => Ok(Some(
            u.as_any().downcast_ref::<JavaObject>().ok_or_else(npe)?.id,
        )),
        o => Err(type_error("Perk", &o)),
    }
}

fn xp_method(name: &str) -> Option<Imp> {
    Some(match name {
        // IsoGameCharacter.XP.getXP(Perk): `xpMap.get(type)`, 0 without an entry
        "getXP" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let (p, perk) = (owner(cf, XP)?, perk_arg(cf, 1)?);
            let player = p.player.borrow();
            let v = perk.and_then(|k| player.character.xp.xp_map.get(k).copied());
            ret_float(cf, v.unwrap_or(0.0))
        },
        // IsoGameCharacter.XP.getMultiplier(Perk): `xpMapMultiplier.get(perk).multiplier`, 0 without an entry
        "getMultiplier" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let (p, perk) = (owner(cf, XP)?, perk_arg(cf, 1)?);
            let player = p.player.borrow();
            let v = perk.and_then(|k| player.character.xp.xp_map_multiplier.get(k));
            ret_float(cf, v.map_or(0.0, |m| m.multiplier))
        },
        // IsoGameCharacter.XP.getPerkBoost(Perk): the descriptor's `xpBoostMap`, 0 without an entry
        "getPerkBoost" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let (p, perk) = (owner(cf, XP)?, perk_arg(cf, 1)?);
            let player = p.player.borrow();
            let desc = player.character.descriptor.as_ref().ok_or_else(npe)?;
            let v = desc.xp_boosts.iter().find(|(k, _)| perk == Some(k));
            ret_int(cf, v.map_or(0, |(_, level)| *level))
        },
        // IsoGameCharacter.XP.getLevel, getTotalXp: the fields
        "getLevel" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = owner(cf, XP)?.player.borrow().character.xp.level;
            ret_int(cf, v)
        },
        "getTotalXp" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = owner(cf, XP)?.player.borrow().character.xp.total_xp;
            ret_float(cf, v)
        },
        _ => return None,
    })
}

/// zombie.characters.BodyDamage.BodyPart.HasInjury
fn has_injury(b: &BodyPart) -> bool {
    b.bitten
        | b.scratched
        | b.deep_wounded
        | b.bleeding
        | (b.bite_time > 0.0)
        | (b.scratch_time > 0.0)
        | (b.cut_time > 0.0)
        | (b.fracture_time > 0.0)
        | b.have_bullet
        | (b.burn_time > 0.0)
}

/// zombie.characters.BodyDamage.BodyPart.getBandageNeededDamageLevel
fn bandage_needed_damage_level(b: &BodyPart) -> f32 {
    if b.bandaged {
        return 0.0;
    }
    let bleed_damage = if b.bleeding_time > 0.0 {
        0.285_714_3 * (b.bleeding_time / 10.0)
    } else {
        0.0
    };
    let of = |hurt: bool, damage: f32| if hurt { damage } else { 0.0 };
    let bite_damage = of(b.bitten, 2.1875);
    let burn_damage = of(b.burn_time > 0.0, 3.75);
    let cut_damage = of(b.cut, 1.875);
    let deep_wound_damage = of((b.deep_wound_time > 0.0) & !b.stitched, 3.125);
    let scratch_damage = of(b.scratched, 0.9375);
    let damage = bite_damage
        .max(burn_damage)
        .max(cut_damage)
        .max(deep_wound_damage)
        .max(scratch_damage)
        + bleed_damage;
    damage * b.damage_scaler
}

fn body_damage_method(name: &str) -> Option<Imp> {
    Some(match name {
        // BodyDamage.HasInjury: a BodyPart's HasInjury
        "HasInjury" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let p = owner(cf, BODY_DAMAGE)?;
            let player = p.player.borrow();
            let v = player
                .character
                .body_damage
                .body_parts
                .iter()
                .any(has_injury);
            ret_bool(cf, v)
        },
        // BodyDamage.getThermoregulator: `thermoregulator` (one object), null for a character without one
        "getThermoregulator" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let p = owner(cf, BODY_DAMAGE)?;
            let some = p
                .player
                .borrow()
                .character
                .body_damage
                .thermoregulator
                .is_some();
            let o = if some {
                part_object(&p, THERMOREGULATOR, 0)
            } else {
                Object::Nil
            };
            ret(cf, o)
        },
        _ => return None,
    })
}

/// A BodyPart getter: `$f` of the receiver's part.
macro_rules! of_part {
    ($ret:ident, $f:expr) => {
        |_, _, cf, n| {
            want_args(n, true, 0)?;
            let (p, i) = owner_index(cf, BODY_PART)?;
            let player = p.player.borrow();
            let parts = &player.character.body_damage.body_parts;
            let f: fn(&BodyPart) -> _ = $f;
            $ret(cf, f(parts.get(i).ok_or_else(npe)?))
        }
    };
}

fn body_part_method(name: &str) -> Option<Imp> {
    Some(match name {
        "HasInjury" => of_part!(ret_bool, has_injury),
        "isDeepWounded" => of_part!(ret_bool, |b| b.deep_wounded),
        "isBurnt" => of_part!(ret_bool, |b| b.burn_time > 0.0),
        "isGetBandageXp" => of_part!(ret_bool, |b| b.get_bandage_xp),
        "isGetStitchXp" => of_part!(ret_bool, |b| b.get_stitch_xp),
        "isGetSplintXp" => of_part!(ret_bool, |b| b.get_splint_xp),
        "getLastTimeBurnWash" => of_part!(ret_float, |b| b.last_time_burn_wash),
        "getBandageNeededDamageLevel" => of_part!(ret_float, bandage_needed_damage_level),
        "getBandageType" => |_, _, cf, n| part_text(cf, n, |b| &b.bandage_type),
        "getSplintItem" => |_, _, cf, n| part_text(cf, n, |b| &b.splint_item),
        // BodyPart.getSkinSurface, getDistToCore: the thermal node's, which has the BodyPartType's
        "getSkinSurface" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let (_, i) = owner_index(cf, BODY_PART)?;
            ret_float(cf, bpt::get_skin_surface(i))
        },
        "getDistToCore" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let (_, i) = owner_index(cf, BODY_PART)?;
            ret_float(cf, bpt::get_dist_to_core(i))
        },
        // BodyPart.getAdditionalPain([includeStiffness])
        "getAdditionalPain" => |_, _, cf, n| {
            let stiffness = match n {
                2 => bool_arg(cf, 1)?,
                _ => {
                    want_args(n, true, 0)?;
                    false
                }
            };
            let (p, i) = owner_index(cf, BODY_PART)?;
            let player = p.player.borrow();
            let parts = &player.character.body_damage.body_parts;
            let b = parts.get(i).ok_or_else(npe)?;
            ret_float(cf, b.get_additional_pain(stiffness))
        },
        _ => return None,
    })
}

/// A BodyPart's text field.
fn part_text(cf: &FrameRef, n: i32, f: fn(&BodyPart) -> &Option<String>) -> super::exposer::Ret {
    want_args(n, true, 0)?;
    let (p, i) = owner_index(cf, BODY_PART)?;
    let player = p.player.borrow();
    let parts = &player.character.body_damage.body_parts;
    ret_str(cf, f(parts.get(i).ok_or_else(npe)?).as_deref())
}

/// A Thermoregulator getter of a float.
macro_rules! of_regulator {
    ($f:expr) => {
        |_, _, cf, n| {
            want_args(n, true, 0)?;
            let p = owner(cf, THERMOREGULATOR)?;
            let player = p.player.borrow();
            let t = player.character.body_damage.thermoregulator.as_ref();
            let f: fn(&Thermoregulator) -> f32 = $f;
            ret_float(cf, f(t.ok_or_else(npe)?))
        }
    };
}

/// zombie.characters.BodyDamage.Thermoregulator.getCoreTemperatureUI
fn core_temperature_ui(t: &Thermoregulator) -> f32 {
    let v = clamp(t.nodes[&CORE].celcius, 20.0, 42.0);
    if v < 37.0 {
        (v - 20.0) / 17.0 * 0.5
    } else {
        0.5 + (v - 37.0) / 5.0 * 0.5
    }
}

/// zombie.characters.BodyDamage.Thermoregulator.getHeatGenerationUI
fn heat_generation_ui(t: &Thermoregulator) -> f32 {
    let (max, default) = (Metabolics::Max.get_met(), Metabolics::Default.get_met());
    let v = clamp(t.metabolic_rate_real, 0.0, max);
    if v < default {
        v / default * 0.5
    } else {
        0.5 + (v - default) / (max - default) * 0.5
    }
}

fn thermoregulator_method(name: &str) -> Option<Imp> {
    Some(match name {
        "getCoreTemperature" => of_regulator!(|t| t.nodes[&CORE].celcius),
        "getCoreTemperatureUI" => of_regulator!(core_temperature_ui),
        "getHeatGeneration" | "getMetabolicRateReal" => of_regulator!(|t| t.metabolic_rate_real),
        "getHeatGenerationUI" => of_regulator!(heat_generation_ui),
        "getMetabolicRate" => of_regulator!(|t| t.metabolic_rate),
        "getMetabolicTarget" => of_regulator!(|t| t.metabolic_target),
        "getSetPoint" => of_regulator!(|t| t.set_point),
        "getCoreHeatDelta" => of_regulator!(|t| t.core_heat_delta),
        "getCoreRateOfChange" => of_regulator!(|t| t.core_rate_of_change),
        "getBodyHeatDelta" => of_regulator!(|t| t.body_heat_delta),
        "getExternalAirTemperature" => of_regulator!(|t| t.external_air_temperature),
        // Thermoregulator.getNodeForType(BodyPartType): the node of the type (one object), null without one
        "getNodeForType" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let p = owner(cf, THERMOREGULATOR)?;
            let i = match cf.get(1) {
                Object::Nil => return ret(cf, Object::Nil),
                o => body_part_type_arg(&o)?,
            };
            node(cf, &p, i)
        },
        // Thermoregulator.getNodeSize: `nodes.length`
        "getNodeSize" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let p = owner(cf, THERMOREGULATOR)?;
            let player = p.player.borrow();
            let t = player.character.body_damage.thermoregulator.as_ref();
            ret_int(cf, t.ok_or_else(npe)?.nodes.len() as i32)
        },
        _ => return None,
    })
}

fn node(cf: &FrameRef, p: &Rc<IsoPlayerObject>, i: usize) -> super::exposer::Ret {
    let some = {
        let player = p.player.borrow();
        let t = player.character.body_damage.thermoregulator.as_ref();
        t.ok_or_else(npe)?.nodes.contains_key(&i)
    };
    let o = if some {
        part_object(p, THERMAL_NODE, i)
    } else {
        Object::Nil
    };
    ret(cf, o)
}

/// A ThermalNode getter of a float.
macro_rules! of_node {
    ($f:expr) => {
        |_, _, cf, n| {
            want_args(n, true, 0)?;
            let (p, i) = owner_index(cf, THERMAL_NODE)?;
            let player = p.player.borrow();
            let t = player.character.body_damage.thermoregulator.as_ref();
            let node = t.and_then(|t| t.nodes.get(&i)).ok_or_else(npe)?;
            let f: fn(&ThermalNode, usize) -> f32 = $f;
            ret_float(cf, f(node, i))
        }
    };
}

/// zombie.characters.BodyDamage.Thermoregulator.ThermalNode.insulationLayerMultiplierUI, as initNodes gives it
fn insulation_layer_multiplier_ui(part: usize) -> f32 {
    match bpt::BODY_PART_TYPES[part].0 {
        "Head" | "Hand_L" | "Hand_R" => 1.0,
        "Torso_Upper" | "Torso_Lower" | "UpperArm_L" | "UpperArm_R" | "ForeArm_L" | "ForeArm_R" => {
            0.25
        }
        _ => 0.5,
    }
}

/// zombie.characters.BodyDamage.Thermoregulator.ThermalNode.getSkinCelciusUI
fn skin_celcius_ui(t: &ThermalNode) -> f32 {
    let v = clamp(t.skin_celcius, 20.0, 42.0);
    if v < 33.0 {
        (v - 20.0) / 13.0 * 0.5
    } else {
        0.5 + (v - 33.0) / 9.0
    }
}

fn thermal_node_method(name: &str) -> Option<Imp> {
    Some(match name {
        "getDistToCore" => of_node!(|_, i| bpt::get_dist_to_core(i)),
        "getSkinSurface" => of_node!(|_, i| bpt::get_skin_surface(i)),
        "getInsulation" => of_node!(|t, _| t.insulation),
        "getWindresist" => of_node!(|t, _| t.windresist),
        "getCelcius" => of_node!(|t, _| t.celcius),
        "getSkinCelcius" => of_node!(|t, _| t.skin_celcius),
        "getHeatDelta" => of_node!(|t, _| t.heat_delta),
        "getPrimaryDelta" => of_node!(|t, _| t.primary_delta),
        "getSecondaryDelta" => of_node!(|t, _| t.secondary_delta),
        "getClothingWetness" => of_node!(|t, _| t.clothing_wetness),
        "getBodyWetness" => of_node!(|t, _| t.body_wetness),
        "getBodyResponse" => of_node!(|t, _| lerp(t.primary_delta, t.secondary_delta, 0.5)),
        "getSkinCelciusUI" => of_node!(|t, _| skin_celcius_ui(t)),
        "getHeatDeltaUI" => of_node!(|t, _| clamp((t.heat_delta * 0.2 + 1.0) / 2.0, 0.0, 1.0)),
        "getPrimaryDeltaUI" => of_node!(|t, _| clamp((t.primary_delta + 1.0) / 2.0, 0.0, 1.0)),
        "getSecondaryDeltaUI" => of_node!(|t, _| clamp((t.secondary_delta + 1.0) / 2.0, 0.0, 1.0)),
        "getInsulationUI" => {
            of_node!(|t, i| clamp(t.insulation * insulation_layer_multiplier_ui(i), 0.0, 1.0))
        }
        "getWindresistUI" => {
            of_node!(|t, i| clamp(t.windresist * insulation_layer_multiplier_ui(i), 0.0, 1.0))
        }
        "getClothingWetnessUI" => of_node!(|t, _| clamp(t.clothing_wetness, 0.0, 1.0)),
        "getBodyWetnessUI" => of_node!(|t, _| clamp(t.body_wetness, 0.0, 1.0)),
        "getBodyResponseUI" => of_node!(|t, _| clamp(
            (lerp(t.primary_delta, t.secondary_delta, 0.5) + 1.0) / 2.0,
            0.0,
            1.0
        )),
        _ => return None,
    })
}

/// zombie.characters.IsoGameCharacter.getBodyPartClothingDefense, with zombie.inventory.types.Clothing.getDefForPart:
/// the worn clothes that cover the part and have no hole there, the last one first.
fn body_part_clothing_defense(
    s: &Rc<JavaStatics>,
    p: &IsoPlayerObject,
    part: usize,
    bite: bool,
    bullet: bool,
) -> Result<f32, Fail> {
    let fail = |e: String| Fail::Lua(crate::se::krka::kahlua::vm::object::Throwable::runtime(e));
    let client = s.state.client.borrow().clone().ok_or_else(npe)?;
    let shared = client.shared.get().ok_or_else(npe)?;
    let player = p.player.borrow();
    let mut result = 0.0f32;
    for (_, i) in player.worn_items.iter().rev() {
        let Some(item) = player
            .character
            .saved_items
            .get(*i)
            .and_then(|i| i.as_ref())
        else {
            continue;
        };
        let (ItemKind::Clothing(clothing, _), Some(visual)) = (&item.kind, &item.visual) else {
            continue;
        };
        let script = script_of(&shared.scripts, item).map_err(fail)?;
        if !crate::zombie::characters::player_combat::script_covers_body_part(script, part)
            .map_err(fail)?
            || visual.holes.as_ref().is_some_and(|h| h[part] != 0)
        {
            continue;
        }
        // the item's defenses are the script's, 0 when it is broken
        let of_script = |key| {
            let v = script_complex(script, key).and_then(|v| v.trim().parse::<f32>().ok());
            if item.condition <= 0 {
                0.0
            } else {
                v.unwrap_or(0.0).min(100.0)
            }
        };
        let mut defense = of_script("scratchdefense");
        if bite {
            defense = of_script("bitedefense");
        }
        if bullet {
            defense = of_script("bulletdefense");
        }
        let neck = script_float(script, "neckProtectionModifier");
        if part == bpt::NECK && neck < 1.0 {
            defense *= neck;
        }
        let patch = clothing
            .patches
            .as_ref()
            .and_then(|m| m.get(&(part as i32)));
        if let Some(patch) = patch {
            let mut patch_defense = patch.scratch_defense;
            if bite {
                patch_defense = patch.bite_defense;
            }
            if bullet {
                patch_defense = patch.bite_defense;
            }
            if !patch.has_hole {
                defense += patch_defense as f32;
            } else {
                defense = patch_defense as f32;
            }
        }
        result += defense;
    }
    Ok(result.min(100.0))
}

fn music_method(name: &str) -> Option<Imp> {
    Some(match name {
        // MusicIntensityConfig.checkHealthPanelVisible(IsoGameCharacter): the first time a bitten player looks at the
        // panel, the player's mod data keeps the hour
        "checkHealthPanelVisible" => |s, _, cf, n| {
            want_args(n, true, 1)?;
            let p = match cf.get(1) {
                Object::Nil => return Ok(0),
                Object::Userdata(u) => u
                    .as_any()
                    .downcast_ref::<IsoPlayerObject>()
                    .and_then(|p| p.inventory.owner.upgrade())
                    .ok_or_else(|| type_error("IsoGameCharacter", &Object::Userdata(u.clone())))?,
                o => return Err(type_error("IsoGameCharacter", &o)),
            };
            let data = super::exposed_player::mod_data(&p);
            let key = Object::str("MusicIntensityEvent");
            let mark = Object::str("HealthPanel_SeeBite");
            let table = match KahluaTableImpl::rawget(&data, &key)? {
                Object::Table(t) => Some(t),
                _ => None,
            };
            if let Some(t) = &table {
                if !matches!(KahluaTableImpl::rawget(t, &mark)?, Object::Nil) {
                    return Ok(0);
                }
            }
            let player = p.player.borrow();
            if player
                .character
                .body_damage
                .body_parts
                .iter()
                .any(|b| b.bitten)
            {
                let table = table.unwrap_or_else(|| {
                    let t = KahluaTableImpl::new_ref();
                    KahluaTableImpl::rawset(&data, key, Object::Table(t.clone()));
                    t
                });
                let mut hours = 0.0;
                super::exposed_game_time::with_game_time(s, |g| hours = g.get_world_age_hours());
                KahluaTableImpl::rawset(&table, mark, Object::Number(hours));
                if let Some(h) = &*s.state.audio.borrow() {
                    h.ambience.borrow_mut().music.trigger("HealthPanel_SeeBite");
                }
            }
            Ok(0)
        },
        _ => return None,
    })
}

fn player_method(name: &str) -> Option<Imp> {
    Some(match name {
        // IsoGameCharacter.getXp: `xp` (one object)
        "getXp" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let p = super::exposed_player::player_receiver(cf)?;
            ret(cf, part_object(&p, XP, 0))
        },
        // IsoGameCharacter.getBodyPartClothingDefense(Integer part, boolean bite, boolean bullet)
        "getBodyPartClothingDefense" => |s, _, cf, n| {
            want_args(n, true, 3)?;
            let p = super::exposed_player::player_receiver(cf)?;
            let part = super::exposed_methods::int_arg(cf, 1)?;
            let (bite, bullet) = (bool_arg(cf, 2)?, bool_arg(cf, 3)?);
            // no garment covers a part outside BloodBodyPartType
            let v = match usize::try_from(part) {
                Ok(i) if i < bpt::MAX + 1 => body_part_clothing_defense(s, &p, i, bite, bullet)?,
                _ => 0.0,
            };
            ret_float(cf, v)
        },
        _ => return None,
    })
}

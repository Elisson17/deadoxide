//! zombie.iso.LightingJNI: the Java side of the native lighting library. `updateChunk` copies every square of a chunk
//! into the library (`squareSet`, `squareAddCurtain/Door/Thumpable/Window`); `updatePlayer` hands it the player.
//! Only the inputs of the visibility half (`lighting_native`) are fed here: the colour inputs (`lightLevel`, open air,
//! light transmission, the 8-direction unblocked bits) belong to slices B and C.
use super::iso_directions::IsoDirections;
use super::iso_grid_square::{GetSquare, IsoGridSquare};
use super::iso_object::{IsoBarricade, ObjectKind};
use super::lighting_native::{
    VisObject, VisSquare, LEVEL_OFFSET, OBJ_CURTAIN, OBJ_DOOR, OBJ_THUMPABLE, OBJ_WINDOW,
};
use super::sprite::iso_sprite_manager::IsoSpriteManager;
use super::sprite_details::iso_object_type::IsoObjectType as T;
use crate::zombie::core::properties::iso_property_type as pt;
use crate::zombie::core::tile_property_alias_map::TilePropertyAliasMap;

/// zombie.iso.objects.IsoBarricade.GetBarricadeOnSquare
fn barricade_on_square(sq: Option<&IsoGridSquare>, dir: IsoDirections) -> Option<&IsoBarricade> {
    sq?.objects.iter().filter(|o| o.special).find_map(|o| match &o.kind {
        ObjectKind::IsoBarricade(b) if b.direction == dir => Some(b),
        _ => None,
    })
}

/// `getBarricadeOnSameSquare` / `getBarricadeOnOppositeSquare` of doors, thumpables and windows: do either block
/// vision (`isBlockVision`)? Returns (same square, opposite square).
fn barricades_block_vision<G: GetSquare>(g: &G, sq: &IsoGridSquare, north: bool) -> (bool, bool) {
    let same = barricade_on_square(Some(sq), if north { IsoDirections::N } else { IsoDirections::W });
    let opposite = if north {
        g.get_grid_square(sq.x, sq.y - 1, sq.z)
    } else {
        g.get_grid_square(sq.x - 1, sq.y, sq.z)
    };
    let opp = barricade_on_square(opposite, if north { IsoDirections::S } else { IsoDirections::E });
    (
        same.is_some_and(IsoBarricade::blocks_vision),
        opp.is_some_and(IsoBarricade::blocks_vision),
    )
}

/// zombie.iso.objects.IsoDoor.getGarageDoorIndex != -1 for an open door: the garage door tile index 4..6 (1..3 when
/// closed is not asked here).
fn open_garage_door(sm: &IsoSpriteManager, alias: &TilePropertyAliasMap, o: &super::iso_object::IsoObject) -> bool {
    let Some(sprite) = o.sprite else { return false };
    let Some(v) = sm.sprite(sprite).properties.get(alias, pt::GARAGE_DOOR) else {
        return false;
    };
    crate::java::parse_int(v).is_some_and(|i| (4..=6).contains(&i))
}

/// zombie.iso.LightingJNI.updateChunk, per square: what the library is given for the visibility pass. `player` is the
/// local player index (the `1 << 27 + player` seen bit of the fed vision matrix). `seen_bits` is the square's saved
/// `vis` byte (`IsoGridSquare.isSeen(player)` of a chunk loaded by a client or in single player).
pub fn feed_square<G: GetSquare>(
    sm: &IsoSpriteManager,
    alias: &TilePropertyAliasMap,
    g: &G,
    sq: &IsoGridSquare,
    player: usize,
) -> VisSquare {
    let seen_fed = sq.save.as_ref().is_some_and(|s| (s.vis >> player) & 1 != 0);
    let mut objects = Vec::new();
    let owner = (sq.x, sq.y, sq.z + LEVEL_OFFSET);
    let mut add = |kind: u8, flags: u16| objects.push(VisObject { kind, flags, owner });
    for o in sq.objects.iter().filter(|o| o.special) {
        match &o.kind {
            ObjectKind::IsoCurtain(c) => {
                let ty = o.get_type(sm);
                let wnes: u16 = if ty == T::curtainW {
                    4
                } else if ty == T::curtainN {
                    8
                } else if ty == T::curtainE {
                    16
                } else if ty == T::curtainS {
                    32
                } else {
                    0
                };
                // squareAddCurtain 0x180015... : wnes | (2 if N or S) | (1 if open)
                add(
                    OBJ_CURTAIN,
                    wnes | if wnes & 0x28 != 0 { 2 } else { 0 } | u16::from(c.open),
                );
            }
            ObjectKind::IsoDoor(d) => {
                // door curtains are not modelled in the engine (PLACEHOLDER: no curtain)
                let mut trans = o.has_property_str(sm, alias, pt::DOOR_TRANS);
                if d.open {
                    trans = true;
                }
                let (b1, b2) = barricades_block_vision(g, sq, d.north);
                if b1 || b2 {
                    trans = false;
                }
                if d.open && open_garage_door(sm, alias, o) {
                    trans = true;
                }
                add(
                    OBJ_DOOR,
                    u16::from(d.north) << 1 | u16::from(d.open) | u16::from(trans) << 2,
                );
            }
            ObjectKind::IsoThumpable(t) => {
                let mut door_trans = o.has_property_str(sm, alias, pt::DOOR_TRANS);
                if t.is_door && t.open {
                    door_trans = true;
                }
                add(
                    OBJ_THUMPABLE,
                    u16::from(t.north) << 1
                        | u16::from(t.open)
                        | u16::from(t.is_door) << 2
                        | u16::from(door_trans) << 3,
                );
                let (b1, b2) = barricades_block_vision(g, sq, t.north);
                add(
                    OBJ_WINDOW,
                    u16::from(t.north) << 1 | u16::from(t.open) | u16::from(b1 || b2) << 2,
                );
            }
            ObjectKind::IsoWindow(w) => {
                let (b1, b2) = barricades_block_vision(g, sq, w.north);
                add(
                    OBJ_WINDOW,
                    u16::from(w.north) << 1 | u16::from(w.open) | u16::from(b1 || b2) << 2,
                );
            }
            _ => {}
        }
    }
    VisSquare {
        x: sq.x,
        y: sq.y,
        z: sq.z + LEVEL_OFFSET,
        vision_matrix: sq.vision_matrix as u32,
        seen_fed,
        elevated: sq.has_elevated_floor(),
        room_id: if sq.room.is_some() || sq.room_id != -1 { sq.room_id } else { -1 },
        objects,
        flags: 0,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// LightingJNI.updatePlayer: what the player hands the library each frame
// ---------------------------------------------------------------------------------------------------------------

use super::lighting_native::VisPlayer;
use super::vector2::Vector2;
use crate::zombie::characters::moodles::moodles::Moodles;
use crate::zombie::characters::stats::{CharacterStat, Stats};
use crate::zombie::characters::traits::character_traits::CharacterTraits;
use crate::zombie::core::math::pz_math;
use crate::zombie::scripting::objects::moodle_type::MoodleType;
use crate::zombie::scripting::objects::resource_location::ResourceLocation;

/// The two static floats of `LightingJNI` that smooth the vision cone (`visionConeLerp`, `lumaInvertedLerp`); both
/// start at 0 in the game and move a fraction of the way to the target on every `calculateVisionCone` call.
#[derive(Clone, Copy, Debug, Default)]
pub struct VisionLerp {
    pub vision_cone_lerp: f32,
    pub luma_inverted_lerp: f32,
}

/// What `calculateVisionCone` and `updatePlayer` read from a vehicle the player sits in.
#[derive(Clone, Copy, Debug, Default)]
pub struct VehicleFacts {
    /// `vehicle.isDriver(player)`
    pub is_driver: bool,
    /// `vehicle.getCurrentSpeedKmHour() < -1.0F`
    pub reversing: bool,
    /// `getHeadlightsOn() && getHeadlightCanEmmitLight()`
    pub headlights_light: bool,
    /// `player.isAiming() || player.isLookingWhileInVehicle()`
    pub aiming_or_looking: bool,
}

/// The character state `LightingJNI.updatePlayer` reads (the original calls the live `IsoPlayer`).
pub struct PlayerVisionFacts<'a> {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// `getLookAngleRadians()`: the animation angle plus twist plus head look, or the forward direction's angle
    pub look_angle: f32,
    pub stats: &'a Stats,
    pub moodles: &'a Moodles,
    pub traits: &'a CharacterTraits,
    /// `ClimateManager.getDayLightStrength()` (1 for an always-day cheat)
    pub day_light_strength: f32,
    /// `getWornItemsVisionMultiplier()` (`1 / wornItemsVisionModifier`)
    pub worn_vision_multiplier: f32,
    /// `getWornItemsHearingMultiplier()`
    pub worn_hearing_multiplier: f32,
    pub vehicle: Option<VehicleFacts>,
    /// `getSquare().isInARoom()`
    pub in_a_room: bool,
    /// `testSquare.getLightInfo(playerIndex)` of the player's square and of the one in front (`getAdjacentSquare(dir)`);
    /// `None` without that square
    pub light_here: Option<[f32; 3]>,
    pub light_ahead: Option<[f32; 3]>,
    /// `player.reanimatedCorpse != null`
    pub reanimated: bool,
    /// `player.isGhostMode()`
    pub ghost: bool,
}

fn has_trait(t: &CharacterTraits, id: &str) -> bool {
    ResourceLocation::of(id).is_ok_and(|r| t.get(&r))
}

/// zombie.iso.LightingJNI.degreesToCone
pub fn degrees_to_cone(degrees: f32) -> f32 {
    (degrees - 180.0) / 180.0
}

/// zombie.iso.LightingJNI.getLumaInverted: `1 - max(luma(here), luma(ahead))`, a missing square counting as 0.
fn get_luma_inverted(f: &PlayerVisionFacts) -> f32 {
    let luma = |c: Option<[f32; 3]>| c.map_or(0.0, |c| c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114);
    1.0 - pz_math::max(luma(f.light_here), luma(f.light_ahead))
}

/// zombie.iso.LightingJNI.calculateVisionCone: the cone in `degreesToCone` units, smoothed in `lerp`.
pub fn calculate_vision_cone(f: &PlayerVisionFacts, lerp: &mut VisionLerp) -> f32 {
    let day_light_strength = f.day_light_strength;
    let day_light_strength_inverted = 1.0 - day_light_strength;
    let fatigue_max = f.stats.is_at_maximum(CharacterStat::Fatigue);
    let drunk = f.moodles.get_moodle_level(MoodleType::Drunk) >= 2;
    let panic = f.moodles.get_moodle_level(MoodleType::Panic) == 4;
    let mut cone;
    match f.vehicle {
        None => {
            cone = 144.0f32;
            cone -= 72.0 * f.stats.get(CharacterStat::Fatigue);
            if cone > 144.0 {
                cone = 144.0;
            }
            if fatigue_max {
                cone -= 36.0;
            }
            if drunk {
                cone -= 0.36 * f.stats.get(CharacterStat::Intoxication);
            }
            if panic {
                cone -= 36.0;
            }
            let luma_inverted = get_luma_inverted(f);
            if !pz_math::equal(lerp.luma_inverted_lerp, luma_inverted, 0.1) {
                lerp.luma_inverted_lerp = pz_math::lerp(lerp.luma_inverted_lerp, luma_inverted, 0.1);
            }
            if f.in_a_room {
                cone -= 126.0 * lerp.luma_inverted_lerp;
            } else {
                cone -= 126.0 * pz_math::min(day_light_strength_inverted, lerp.luma_inverted_lerp);
            }
            cone = pz_math::clamp(cone, 18.0, 180.0);
            if has_trait(f.traits, "EagleEyed") {
                cone += 36.0 * day_light_strength;
            }
            if has_trait(f.traits, "NightVision") {
                cone += 36.0 * day_light_strength_inverted;
            }
        }
        Some(v) => {
            cone = 324.0f32;
            cone -= 540.0 * day_light_strength_inverted;
            if fatigue_max {
                cone -= 36.0;
            }
            if drunk {
                cone -= 0.36 * f.stats.get(CharacterStat::Intoxication);
            }
            if panic {
                cone -= 36.0;
            }
            if has_trait(f.traits, "NightVision") {
                cone += 36.0 * day_light_strength_inverted;
            }
            if v.headlights_light && cone < 36.0 {
                cone = 36.0;
            }
        }
    }
    cone *= f.worn_vision_multiplier;
    cone = pz_math::clamp(cone, 18.0, 360.0);
    if !pz_math::equal(lerp.vision_cone_lerp, cone, 0.033) {
        lerp.vision_cone_lerp = pz_math::lerp(lerp.vision_cone_lerp, cone, 0.033);
    }
    degrees_to_cone(lerp.vision_cone_lerp)
}

/// zombie.characters.IsoGameCharacter.getEffectiveFatigue
pub fn get_effective_fatigue(stats: &Stats) -> f32 {
    (stats.get(CharacterStat::Fatigue) - 0.6).max(0.0) * 2.5
}

/// zombie.characters.IsoGameCharacter.getDetectionRange
pub fn get_detection_range(stats: &Stats, traits: &CharacterTraits, worn_hearing_multiplier: f32) -> f32 {
    let mut range = if has_trait(traits, "Deaf") { 2.0f32 } else { 3.5 };
    range += if has_trait(traits, "KeenHearing") { 3.0 } else { 0.0 };
    range -= if has_trait(traits, "HardOfHearing") { 1.0 } else { 0.0 };
    let adjustable = range.max(2.0) - 2.0;
    range = 2.0 + adjustable * worn_hearing_multiplier;
    range -= stats.get(CharacterStat::Fatigue);
    range - stats.get(CharacterStat::Intoxication) * 0.01
}

/// zombie.iso.LightingJNI.updatePlayer: the arguments of `playerSet`. The `see all` flag is the constant `false` of the
/// call; `ghost` and `shortSighted` are stored by the library (+0x27, +0x28) and are returned for the caller to print.
pub fn update_player(f: &PlayerVisionFacts, lerp: &mut VisionLerp) -> PlayerSetArgs {
    let mut look = Vector2::default();
    look.set_length_and_direction(f.look_angle, 1.0);
    if let Some(v) = f.vehicle {
        if !v.aiming_or_looking && v.is_driver && v.reversing {
            look.rotate(std::f32::consts::PI);
        }
    }
    let cone = calculate_vision_cone(f, lerp);
    let fatigue = get_effective_fatigue(f.stats);
    let perception = get_detection_range(f.stats, f.traits, f.worn_hearing_multiplier);
    PlayerSetArgs {
        player: VisPlayer {
            x: f.x,
            y: f.y,
            z: f.z + 32.0,
            look_x: look.x,
            look_y: look.y,
            see_all: false,
            reanimated: f.reanimated,
            fatigue,
            perception_distance: perception,
            cone,
        },
        ghost: f.ghost,
        short_sighted: has_trait(f.traits, "ShortSighted"),
    }
}

/// The twelve arguments of `LightingJNI.playerSet`.
#[derive(Clone, Copy, Debug)]
pub struct PlayerSetArgs {
    pub player: VisPlayer,
    pub ghost: bool,
    pub short_sighted: bool,
}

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

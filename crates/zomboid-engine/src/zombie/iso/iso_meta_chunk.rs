use super::building_def::BuildingDef;
use super::iso_meta_grid::{BuildingRef, RoomRef, ZoneRef};
use super::room_def::RoomDef;

/// zombie.iso.IsoMetaChunk: per-chunk meta data: zombie intensity and the rooms and zones overlapping the chunk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IsoMetaChunk {
    zombie_intensity: u8,
    rooms: Vec<RoomRef>,
    zones: Vec<ZoneRef>,
}

impl IsoMetaChunk {
    /// zombie.iso.IsoMetaChunk.getZonesSize
    pub fn get_zones_size(&self) -> usize {
        self.zones.len()
    }
    pub fn zones(&self) -> &[ZoneRef] {
        &self.zones
    }
    /// zombie.iso.IsoMetaChunk.addZone
    pub fn add_zone(&mut self, zone: ZoneRef) {
        self.zones.push(zone);
    }
    /// zombie.iso.IsoMetaChunk.removeZone: the first occurrence.
    pub fn remove_zone(&mut self, zone: ZoneRef) {
        if let Some(i) = self.zones.iter().position(|z| *z == zone) {
            self.zones.remove(i);
        }
    }
    /// zombie.iso.IsoMetaChunk.clearZones
    pub fn clear_zones(&mut self) {
        self.zones.clear();
    }
    /// zombie.iso.IsoMetaChunk.getRoomsSize
    pub fn get_rooms_size(&self) -> usize {
        self.rooms.len()
    }
    pub fn rooms(&self) -> &[RoomRef] {
        &self.rooms
    }
    /// zombie.iso.IsoMetaChunk.setZombieIntensity
    pub fn set_zombie_intensity(&mut self, v: u8) {
        self.zombie_intensity = v;
    }
    /// zombie.iso.IsoMetaChunk.getUnadjustedZombieIntensity
    pub fn get_unadjusted_zombie_intensity(&self) -> i32 {
        self.zombie_intensity as i32
    }
    /// zombie.iso.IsoMetaChunk.addRoom
    pub fn add_room(&mut self, room: RoomRef) {
        self.rooms.push(room);
    }
    /// zombie.iso.IsoMetaChunk.removeRoom
    pub fn remove_room(&mut self, room: RoomRef) {
        if let Some(i) = self.rooms.iter().position(|r| *r == room) {
            self.rooms.remove(i);
        }
    }
    /// zombie.iso.IsoMetaChunk.getRoomAt: the room added last wins, a user-defined one before any other.
    pub fn get_room_at(&self, defs: &[RoomDef], x: i32, y: i32, z: i32) -> Option<RoomRef> {
        let mut non_user_defined = None;
        for &r in self.rooms.iter().rev() {
            let room = &defs[r.0 as usize];
            if !room.is_empty_outside() && room.level == z && room.contains(x, y) {
                if room.user_defined {
                    return Some(r);
                }
                if non_user_defined.is_none() {
                    non_user_defined = Some(r);
                }
            }
        }
        non_user_defined
    }
    /// zombie.iso.IsoMetaChunk.getEmptyOutsideAt
    pub fn get_empty_outside_at(
        &self,
        defs: &[RoomDef],
        x: i32,
        y: i32,
        z: i32,
    ) -> Option<RoomRef> {
        self.rooms.iter().copied().find(|r| {
            let room = &defs[r.0 as usize];
            room.is_empty_outside() && room.level == z && room.contains(x, y)
        })
    }
}

impl IsoMetaChunk {
    /// zombie.iso.IsoMetaChunk.getAssociatedBuildingAt: the building of the first room (in the order they were added)
    /// whose rect, widened by one square on the north and west sides, holds the tile; only buildings that reach the
    /// ground level count.
    pub fn get_associated_building_at(
        &self,
        defs: &[RoomDef],
        buildings: &[BuildingDef],
        x: i32,
        y: i32,
    ) -> Option<BuildingRef> {
        for &r in &self.rooms {
            let room = &defs[r.0 as usize];
            let b = room.building?;
            if buildings[b.0 as usize].get_max_level(defs) >= 0 {
                for rr in &room.rects {
                    if rr.x - 1 <= x && rr.y - 1 <= y && x <= rr.get_x2() && y <= rr.get_y2() {
                        return room.building;
                    }
                }
            }
        }
        None
    }
}

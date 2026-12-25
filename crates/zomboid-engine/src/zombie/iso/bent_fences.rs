//! zombie.iso.BentFences: the stages a fence bends through under zombie thumping, its collapsed sprites and debris.
//! `media/lua/server/Items/BentFences.lua` hands its table to `addFenceTiles`.
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::iso_directions::{IsoDirections, VALUES};
use super::iso_grid_square::{GetSquare, IsoGridSquare};
use super::sprite::iso_sprite_manager::IsoSpriteManager;
use super::sprite_details::iso_flag_type::IsoFlagType as F;
use super::tile_overlays::npe;
use crate::se::krka::kahlua::j2se::kahlua_table_impl::KahluaTableImpl;
use crate::se::krka::kahlua::vm::object::{cast_table, TableRef, Throwable, R};
use crate::zombie::core::tile_property_alias_map::TilePropertyAliasMap;

/// zombie.iso.BentFences.Entry
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub dir: IsoDirections,
    pub health: i32,
    /// HashMap<Integer, ArrayList<String>>: read by stage number only.
    pub stages: HashMap<i32, Vec<String>>,
    pub collapsed: Vec<String>,
    pub debris: Vec<String>,
    pub length: i32,
    pub collapsed_offset: i32,
    pub collapsed_size_x: i32,
    pub collapsed_size_y: i32,
    pub do_smash: bool,
}

/// zombie.iso.BentFences (one instance: BentFences.getInstance()).
#[derive(Clone, Debug, Default)]
pub struct BentFences {
    pub entries: Vec<Rc<Entry>>,
    /// HashSets/HashMap in the original: their order is not observable through the class.
    pub collapsed_tiles: HashSet<String>,
    pub debris_tiles: HashSet<String>,
    pub fence_map: HashMap<String, Vec<Rc<Entry>>>,
}

/// zombie.iso.BentFences.tableToTiles(KahluaTable, String): the values of `table[key]` as strings, empty for a
/// missing table.
fn table_to_tiles(table: &TableRef, key: &str) -> R<Vec<String>> {
    let mut result = Vec::new();
    if let Some(tiles) = KahluaTableImpl::rawget_table(table, key)? {
        for (_, v) in KahluaTableImpl::iterate_snapshot(&tiles) {
            result.push(v.java_to_string());
        }
    }
    Ok(result)
}

/// `IsoDirections.valueOf(name)`
fn iso_directions_value_of(name: Option<&str>) -> R<IsoDirections> {
    let name = name.ok_or_else(|| Throwable::npe("Name is null"))?;
    VALUES
        .iter()
        .copied()
        .find(|d| d.name() == name)
        .ok_or_else(|| Throwable::Java {
            class: "java.lang.IllegalArgumentException",
            message: Some(format!("No enum constant zombie.iso.IsoDirections.{name}")),
        })
}

impl BentFences {
    /// zombie.iso.BentFences.addFenceTiles: one entry per value (`dir`, `health` (100 when absent),
    /// `collapsedOffset`, `collapsedSizeX/Y`, `doSmash`, `stages = { { stage, tiles } }`, `collapsed`, `debris`).
    /// An entry without stages, or whose collapsed list does not hold sizeX * sizeY sprites, is dropped before its
    /// debris is read; one whose stages turn out empty is dropped after. A kept entry is listed under every sprite
    /// of stages 0 .. count-1. `version` is not read.
    pub fn add_fence_tiles(&mut self, _version: i32, tiles: &TableRef) -> R<()> {
        for (_, value) in KahluaTableImpl::iterate_snapshot(tiles) {
            let value = cast_table(&value)?.ok_or_else(npe)?;
            let dir =
                iso_directions_value_of(KahluaTableImpl::rawget_str(&value, "dir")?.as_deref())?;
            let health = match KahluaTableImpl::rawget_int_of(&value, "health")? {
                -1 => 100,
                h => h,
            };
            let mut entry = Entry {
                dir,
                health,
                stages: HashMap::new(),
                collapsed: Vec::new(),
                debris: Vec::new(),
                length: -1,
                collapsed_offset: KahluaTableImpl::rawget_int_of(&value, "collapsedOffset")?,
                collapsed_size_x: KahluaTableImpl::rawget_int_of(&value, "collapsedSizeX")?,
                collapsed_size_y: KahluaTableImpl::rawget_int_of(&value, "collapsedSizeY")?,
                do_smash: KahluaTableImpl::rawget_bool(&value, "doSmash")?,
            };
            let stage_table = KahluaTableImpl::rawget_table(&value, "stages")?;
            let collapsed_table = KahluaTableImpl::rawget_table(&value, "collapsed")?;
            let debris_table = KahluaTableImpl::rawget_table(&value, "debris")?;
            let Some(stage_table) = stage_table else {
                continue;
            };
            for (_, next) in KahluaTableImpl::iterate_snapshot(&stage_table) {
                let next = cast_table(&next)?.ok_or_else(npe)?;
                let stage = KahluaTableImpl::rawget_int_of(&next, "stage")?;
                entry.stages.insert(stage, table_to_tiles(&next, "tiles")?);
            }
            if collapsed_table.is_some() {
                entry.collapsed.extend(table_to_tiles(&value, "collapsed")?);
                if entry.collapsed_size_x.wrapping_mul(entry.collapsed_size_y)
                    != entry.collapsed.len() as i32
                {
                    continue;
                }
                self.collapsed_tiles.extend(entry.collapsed.iter().cloned());
            }
            if debris_table.is_some() {
                entry.debris.extend(table_to_tiles(&value, "debris")?);
                self.debris_tiles.extend(entry.debris.iter().cloned());
            }
            if !entry.stages.is_empty() {
                entry.length = entry.stages.get(&0).ok_or_else(npe)?.len() as i32;
                let count = entry.stages.len() as i32;
                let entry = Rc::new(entry);
                self.entries.push(entry.clone());
                for i in 0..count {
                    for sprite_name in entry.stages.get(&i).ok_or_else(npe)? {
                        self.fence_map
                            .entry(sprite_name.clone())
                            .or_default()
                            .push(entry.clone());
                    }
                }
            }
        }
        Ok(())
    }
}

impl Entry {
    /// The signs of the collapsed rectangle for a direction
    pub fn rev(&self, dir: IsoDirections) -> (i32, i32) {
        (
            if dir == IsoDirections::W { -1 } else { 1 },
            if dir == IsoDirections::N { -1 } else { 1 },
        )
    }

    /// `offsetX`, `offsetY` of checkCanCollapse, collapse and removeCollapsedTiles
    pub fn collapse_corner(
        &self,
        (x, y): (i32, i32),
        dir: IsoDirections,
        index: i32,
    ) -> (i32, i32) {
        let off = self.collapsed_offset;
        if self.is_north() {
            (
                x + off - index,
                y + if dir == IsoDirections::N { -1 } else { 0 },
            )
        } else {
            (
                x + if dir == IsoDirections::W { -1 } else { 0 },
                y + off - index,
            )
        }
    }

    /// zombie.iso.BentFences.isWallBlockingObjectOnTile
    fn wall_blocks(&self, dir: IsoDirections, x: i32, y: i32, north: bool, west: bool) -> bool {
        match dir {
            IsoDirections::E => x != 0,
            IsoDirections::S => y != 0,
            IsoDirections::W if x + 1 == self.collapsed_size_x => !west,
            IsoDirections::N if y + 1 == self.collapsed_size_y => !north,
            _ => true,
        }
    }

    /// zombie.iso.BentFences.Entry.isNorth
    pub fn is_north(&self) -> bool {
        self.dir == IsoDirections::N || self.dir == IsoDirections::S
    }

    /// zombie.iso.BentFences.getBendStage: the first stage whose tiles hold the sprite, -1 for none.
    pub fn bend_stage(&self, name: &str) -> i32 {
        for i in 0..self.stages.len() as i32 {
            if self
                .stages
                .get(&i)
                .is_some_and(|t| t.iter().any(|n| n == name))
            {
                return i;
            }
        }
        -1
    }
}

/// The sprite name of an object (`obj.sprite.name`).
fn sprite_name<'a>(
    sm: &'a IsoSpriteManager,
    obj: &super::iso_object::IsoObject,
) -> Option<&'a str> {
    obj.sprite.and_then(|s| sm.sprite(s).name.as_deref())
}

impl BentFences {
    /// zombie.iso.BentFences.getObjectForEntry: the square has an object with the sprite of `tiles[index]`.
    fn has_object_for_entry(
        sm: &IsoSpriteManager,
        square: &IsoGridSquare,
        tiles: &[String],
        index: usize,
    ) -> bool {
        square
            .objects
            .iter()
            .any(|o| sprite_name(sm, o) == Some(tiles[index].as_str()))
    }

    /// zombie.iso.BentFences.isValidSpan: every tile of the fence span has a square, and an object with its sprite.
    fn is_valid_span<G: GetSquare + ?Sized>(
        sm: &IsoSpriteManager,
        g: &G,
        sq: &IsoGridSquare,
        tiles: &[String],
        entry: &Entry,
        index: usize,
    ) -> bool {
        for i in 0..tiles.len() {
            let d = i as i32 - index as i32;
            let (x, y) = if entry.is_north() {
                (sq.x + d, sq.y)
            } else {
                (sq.x, sq.y + d)
            };
            let Some(square) = g.get_grid_square(x, y, sq.z) else {
                return false;
            };
            if index != i && !Self::has_object_for_entry(sm, square, tiles, i) {
                return false;
            }
        }
        true
    }

    /// zombie.iso.BentFences.getTileIndex(tiles, obj, entry, forceFirst).
    #[allow(clippy::too_many_arguments)]
    pub fn tile_index<G: GetSquare + ?Sized>(
        sm: &IsoSpriteManager,
        g: &G,
        sq: &IsoGridSquare,
        name: &str,
        tiles: &[String],
        entry: &Entry,
        force_first: bool,
    ) -> i32 {
        let (mut index, mut last_index) = (-1i32, -1i32);
        let center = tiles.len() / 2;
        for (i, t) in tiles.iter().enumerate() {
            if t == name && Self::is_valid_span(sm, g, sq, tiles, entry, i) {
                if force_first || i == center {
                    return i as i32;
                }
                last_index = index;
                index = i as i32;
            }
        }
        if entry.bend_stage(name) == 0 {
            if last_index == -1 {
                index
            } else {
                last_index
            }
        } else {
            index
        }
    }

    /// zombie.iso.BentFences.isValidObject
    fn is_valid_object<G: GetSquare + ?Sized>(
        sm: &IsoSpriteManager,
        g: &G,
        sq: &IsoGridSquare,
        name: &str,
        entry: &Entry,
    ) -> bool {
        let stage = entry.bend_stage(name);
        stage != -1
            && entry
                .stages
                .get(&stage)
                .is_some_and(|t| Self::tile_index(sm, g, sq, name, t, entry, false) != -1)
    }

    /// zombie.iso.BentFences.getEntryForObject(obj, dir): of the entries listing the sprite, the valid one with the
    /// longest span (the first of equals). `alias` is only read for a direction (checkCanCollapse).
    pub fn entry_for_object<G: GetSquare + ?Sized>(
        &self,
        sm: &IsoSpriteManager,
        g: &G,
        sq: &IsoGridSquare,
        obj: &super::iso_object::IsoObject,
        dir: Option<(IsoDirections, &TilePropertyAliasMap)>,
    ) -> Option<Rc<Entry>> {
        let name = sprite_name(sm, obj)?;
        let mut matched: Option<Rc<Entry>> = None;
        for entry in self.fence_map.get(name)? {
            let longer = |m: &Option<Rc<Entry>>| m.as_ref().is_none_or(|m| m.length < entry.length);
            let ok = match dir {
                None => Self::is_valid_object(sm, g, sq, name, entry),
                Some((d, alias)) => {
                    entry.dir == d
                        && Self::is_valid_object(sm, g, sq, name, entry)
                        && (entry.bend_stage(name) < entry.stages.len() as i32
                            || entry.collapsed.is_empty()
                            || Self::check_can_collapse(sm, alias, g, sq, name, d, entry))
                }
            };
            if ok && longer(&matched) {
                matched = Some(entry.clone());
            }
        }
        matched
    }

    /// zombie.iso.BentFences.checkCanCollapse
    pub fn check_can_collapse<G: GetSquare + ?Sized>(
        sm: &IsoSpriteManager,
        alias: &TilePropertyAliasMap,
        g: &G,
        sq: &IsoGridSquare,
        name: &str,
        dir: IsoDirections,
        entry: &Entry,
    ) -> bool {
        if entry.collapsed.is_empty() {
            return false;
        }
        let Some(tiles) = entry.stages.get(&entry.bend_stage(name)) else {
            return false;
        };
        let index = Self::tile_index(sm, g, sq, name, tiles, entry, false);
        let (rev_x, rev_y) = entry.rev(dir);
        let (offset_x, offset_y) = entry.collapse_corner((sq.x, sq.y), dir, index);
        for x in 0..entry.collapsed_size_x {
            for y in 0..entry.collapsed_size_y {
                let Some(square) =
                    g.get_grid_square(offset_x + x * rev_x, offset_y + y * rev_y, sq.z)
                else {
                    return false;
                };
                if !square.treat_as_solid_floor(alias) {
                    return false;
                }
                for object in square.objects.iter().skip(1).rev() {
                    let Some(s) = object.sprite.map(|r| sm.sprite(r)) else {
                        continue;
                    };
                    use super::sprite_details::iso_object_type::IsoObjectType as T;
                    if matches!(
                        s.tile_type,
                        T::stairsTN
                            | T::stairsTW
                            | T::stairsMN
                            | T::stairsMW
                            | T::stairsBN
                            | T::stairsBW
                    ) {
                        return false;
                    }
                    let has = |f| s.properties.has(f);
                    let north = has(F::WallN) || has(F::WallNTrans);
                    let west = has(F::WallW) || has(F::WallWTrans);
                    if (north || west) && entry.wall_blocks(dir, x, y, north, west) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// zombie.iso.BentFences.isUnbentObject(obj): a fence object that has bend stages left.
    pub fn is_unbent_object<G: GetSquare + ?Sized>(
        &self,
        sm: &IsoSpriteManager,
        g: &G,
        sq: &IsoGridSquare,
        obj: &super::iso_object::IsoObject,
    ) -> bool {
        let Some(entry) = self.entry_for_object(sm, g, sq, obj, None) else {
            return false;
        };
        let Some(name) = sprite_name(sm, obj) else {
            return false;
        };
        entry.bend_stage(name) < entry.stages.len() as i32 - 1
    }
}

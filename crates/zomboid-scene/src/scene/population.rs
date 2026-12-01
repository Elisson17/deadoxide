//! Resident indoor population triggers from IsoRoom.onSee,
//! FBORenderCell.checkSeenRooms, IsoCell.ProcessSpottedRooms and
//! IsoChunk.randomizeBuildingsEtc. No outdoor population synthesis.
use super::{ChunkSave, GetSquare, SceneState};
use zomboid_engine::{
    java::JavaRandom,
    zombie::{
        core::random::rand_abstract::RandAbstract,
        iso::{
            iso_directions::IsoDirections,
            iso_meta_grid::{BuildingRef, RoomRef},
            room_def::RoomDef,
        },
        population_spawn::{self, RoomSpawnFacts, RoomSpawned, SpawnSquare},
    },
};

#[derive(Clone, Copy, Debug)]
pub struct PopulationRules {
    pub zombies_disabled: bool,
    pub client: bool,
    pub last_stand: bool,
    pub tutorial: bool,
    pub zombies: i32,
}

impl SceneState {
    fn population_runtime_room(&self, room: RoomRef) -> Option<usize> {
        let grid = &self.world.meta_grid;
        let id = grid.room_defs.get(room.0 as usize)?.id;
        grid.iso_room_by_id.get(&id).copied()
    }

    /// FBORenderCell.checkSeenRooms: the player's actual current building,
    /// not a synthetic view cone. Return the roomSpotted queue in building
    /// runtime room order. Caller retains these until processed.
    pub fn population_check_seen_rooms(&mut self, player_square: [i32; 3]) -> Vec<RoomRef> {
        let [x, y, z] = player_square;
        let Some(room) = self.get_grid_square(x, y, z).and_then(|s| s.room) else {
            return Vec::new();
        };
        let grid = &self.world.meta_grid;
        let Some(building) = grid
            .iso_rooms
            .get(room)
            .and_then(|r| grid.iso_buildings.get(r.building))
        else {
            return Vec::new();
        };
        let refs: Vec<_> = building
            .rooms
            .iter()
            .filter_map(|i| grid.iso_rooms.get(*i).map(|r| r.def))
            .collect();
        let mut result = Vec::new();
        for r in refs {
            let def = &mut self.world.meta_grid.room_defs[r.0 as usize];
            if !def.explored && (def.level - z).abs() <= 1 {
                def.explored = true;
                result.push(r);
            }
        }
        result
    }

    /// IsoRoom.onSee. Only call on an actual seen-room event supplied by
    /// the host. This marks every runtime room in the same building at an
    /// admitted player level, just like Java, not arbitrary nearby rooms.
    pub fn population_room_seen(&mut self, room: RoomRef, player_levels: &[i32]) -> Vec<RoomRef> {
        let Some(index) = self.population_runtime_room(room) else {
            return Vec::new();
        };
        let grid = &self.world.meta_grid;
        let Some(building) = grid
            .iso_rooms
            .get(index)
            .and_then(|r| grid.iso_buildings.get(r.building))
        else {
            return Vec::new();
        };
        let refs: Vec<_> = building
            .rooms
            .iter()
            .filter_map(|i| grid.iso_rooms.get(*i).map(|r| r.def))
            .collect();
        let mut result = Vec::new();
        for r in refs {
            let def = &mut self.world.meta_grid.room_defs[r.0 as usize];
            if player_levels.iter().any(|z| (def.level - *z).abs() <= 1) {
                def.explored = true;
                if !result.contains(&r) {
                    result.push(r);
                }
            }
        }
        result
    }

    /// Loaded chunks of RoomDef.forEachChunk, in rectangle traversal order.
    /// Java's final HashSet iteration is identity-hash dependent; this
    /// deterministic order is not claimed RNG-identical across chunks.
    fn population_room_chunks(&self, room: &RoomDef) -> Vec<[i32; 2]> {
        let mut result = Vec::new();
        for r in &room.rects {
            let (x2, y2) = (r.get_x2(), r.get_y2());
            let max_x = x2 / 8 - i32::from(x2.rem_euclid(8) == 0);
            let max_y = y2 / 8 - i32::from(y2.rem_euclid(8) == 0);
            for cy in r.y / 8..=max_y {
                for cx in r.x / 8..=max_x {
                    let p = [cx, cy];
                    if self.chunk_index.contains_key(&(cx, cy)) && !result.contains(&p) {
                        result.push(p);
                    }
                }
            }
        }
        result
    }

    /// IsoChunk.randomizeBuildingsEtc: call for an actual loaded chunk,
    /// after its rooms have been instantiated. Uses saved spawnedRooms,
    /// actual building rooms, doneSpawn, level and rectangle intersection.
    pub fn population_chunk_rooms(&self, chunk: [i32; 2], player_levels: &[i32]) -> Vec<RoomRef> {
        let [cx, cy] = chunk;
        let Some(&ix) = self.chunk_index.get(&(cx, cy)) else {
            return Vec::new();
        };
        let flags = self.chunks[ix]
            .save
            .as_ref()
            .map_or(&[][..], |s| s.spawned_rooms.as_slice());
        let grid = &self.world.meta_grid;
        let mut buildings = Vec::new();
        // Java asks metaGrid.getRoomsIntersecting(chunk origin - 1,9,9).
        // The runtime room list has the same identities, but cross-building
        // iteration order is not promised identical to Java's meta-cell list.
        for room in &grid.iso_rooms {
            if grid.room(room.def).intersects(cx * 8 - 1, cy * 8 - 1, 9, 9)
                && !buildings.contains(&room.building)
            {
                buildings.push(room.building);
            }
        }
        let mut result = Vec::new();
        for b in buildings {
            if let Some(building) = grid.iso_buildings.get(b) {
                for &i in &building.rooms {
                    if let Some(room) = grid.iso_rooms.get(i) {
                        if population_spawn::should_spawn_chunk_room(
                            grid.room(room.def),
                            chunk,
                            flags,
                            player_levels,
                            false,
                        ) {
                            result.push(room.def);
                        }
                    }
                }
            }
        }
        result
    }

    /// Original isFree(false), floor material Water and pathMatrix cardinal
    /// neighbours. Recompute the path matrix against the actual resident
    /// getter (including adjacent chunks), not the renderer collision grid.
    pub fn population_spawn_square(&self, p: [i32; 3], seen: bool) -> Option<SpawnSquare> {
        let [x, y, z] = p;
        let sq = self.get_grid_square(x, y, z)?;
        let (_, matrix, _) = sq.calculate_matrices(&self.world.alias, self);
        let adjacent = [(0, -1), (0, 1), (-1, 0), (1, 0)].map(|(dx, dy)| {
            self.get_grid_square(x + dx, y + dy, z)
                .map(|_| matrix & (1 << ((1 + dx) + (1 + dy) * 3 + 9)) != 0)
        });
        let water = sq
            .get_floor(&self.world.sprites)
            .and_then(|i| sq.objects[i].sprite)
            .and_then(|s| {
                self.world
                    .sprites
                    .sprite(s)
                    .properties
                    .get(&self.world.alias, "FloorMaterial")
            })
            == Some("Water");
        Some(SpawnSquare {
            free: sq.is_free(false, false),
            seen,
            water,
            adjacent,
        })
    }

    pub fn population_room_facts(
        &self,
        room: RoomRef,
        rules: PopulationRules,
    ) -> Result<RoomSpawnFacts, String> {
        let grid = &self.world.meta_grid;
        let def = grid
            .room_defs
            .get(room.0 as usize)
            .ok_or("missing population room definition")?;
        let building_rooms = self
            .population_runtime_room(room)
            .and_then(|i| grid.iso_rooms.get(i))
            .and_then(|r| grid.iso_buildings.get(r.building))
            .map(|b| b.rooms.len() as i32);
        let meta_intensity = grid
            .get_chunk_data(def.x / 8, def.y / 8)
            .map(|m| m.get_unadjusted_zombie_intensity() as u8);
        Ok(RoomSpawnFacts {
            zombies_disabled: rules.zombies_disabled,
            client: rules.client,
            last_stand: rules.last_stand,
            tutorial: rules.tutorial,
            zombies: rules.zombies,
            building_rooms,
            meta_intensity,
        })
    }

    fn population_fully_streamed(&self, building: BuildingRef) -> bool {
        self.world
            .meta_grid
            .building(building)
            .overlapped_chunks
            .chunks_exact(2)
            .all(|p| {
                self.chunk_index
                    .contains_key(&(i32::from(p[0]), i32::from(p[1])))
            })
    }

    fn population_mark_chunk(&mut self, chunk: [i32; 2], id: i64) {
        let key = (chunk[0], chunk[1]);
        if let Some(&i) = self.chunk_index.get(&key) {
            let save = self.chunks[i]
                .save
                .get_or_insert_with(|| Box::new(ChunkSave::default()));
            if !save.spawned_rooms.contains(&id) {
                save.spawned_rooms.push(id);
                if let Some(stream) = self.stream.as_mut() {
                    stream.dirty.insert(key);
                }
            }
        }
    }

    /// Process a queued roomSpotted (chunk=None), or a previously spotted
    /// room's new loaded chunk (Some). Exact seen bits are needed only for
    /// the full-building branch. Unknown visibility returns an error BEFORE
    /// consuming RNG or committing flags, allowing a deferred retry.
    /// Host create callback owns actual zombie construction and its RNG.
    pub fn population_spawn_room<R: JavaRandom, T>(
        &mut self,
        room: RoomRef,
        chunk: Option<[i32; 2]>,
        rules: PopulationRules,
        rand: &mut RandAbstract<R>,
        seen: impl Fn([i32; 3]) -> Option<bool>,
        mut create: impl FnMut(
            &mut RandAbstract<R>,
            [i32; 3],
            IsoDirections,
        ) -> Result<Option<T>, String>,
    ) -> Result<Vec<RoomSpawned<T>>, String> {
        if rules.client {
            return Ok(Vec::new());
        }
        let mut def = self
            .world
            .meta_grid
            .room_defs
            .get(room.0 as usize)
            .ok_or("missing population room")?
            .clone();
        if chunk.is_none() && def.done_spawn {
            return Ok(Vec::new());
        }
        if let Some([cx, cy]) = chunk {
            let Some(&i) = self.chunk_index.get(&(cx, cy)) else {
                return Ok(Vec::new());
            };
            if !def.done_spawn
                || population_spawn::chunk_area_fraction(&def, [cx, cy]) <= 0.0
                || self.chunks[i]
                    .save
                    .as_ref()
                    .is_some_and(|s| s.spawned_rooms.contains(&def.id))
            {
                return Ok(Vec::new());
            }
        }
        let building = def.building.ok_or("population room has no building")?;
        let facts = self.population_room_facts(room, rules)?;
        let full = chunk.is_none() && self.population_fully_streamed(building);
        let chunks = chunk.map_or_else(|| self.population_room_chunks(&def), |p| vec![p]);
        // Preflight only real candidates; never infer isSeen from proximity,
        // LOS or current room membership. Unseen-weighted branch cannot run
        // until caller has actual visibility flags.
        let mut seen_bits = std::collections::HashMap::new();
        if full
            && !rules.zombies_disabled
            && !rules.last_stand
            && !rules.tutorial
            && def.spawn_count != 0
            && !def.is_empty_outside()
        {
            for r in &def.rects {
                for x in r.x..r.get_x2() {
                    for y in r.y..r.get_y2() {
                        let p = [x, y, def.level];
                        if population_spawn::can_spawn_at(p, &|p| {
                            self.population_spawn_square(p, false)
                        }) {
                            let value = seen(p).ok_or_else(|| {
                                format!("missing original seen flag for indoor spawn square {p:?}")
                            })?;
                            seen_bits.insert(p, value);
                        }
                    }
                }
            }
        }
        if chunk.is_none() {
            self.world.meta_grid.room_defs[room.0 as usize].done_spawn = true;
        }
        // roomSpotted marks every currently resident room chunk before count.
        for &c in &chunks {
            self.population_mark_chunk(c, def.id);
        }
        let count = population_spawn::cached_room_count(
            &mut self.world.meta_grid.room_defs[room.0 as usize],
            facts,
            rand,
        )?;
        if count <= 0 {
            return Ok(Vec::new());
        }
        def.spawn_count = count;
        let groups = if full {
            vec![None]
        } else {
            chunks.into_iter().map(Some).collect()
        };
        let mut out = Vec::new();
        for group in groups {
            let eligible =
                |p| self.population_spawn_square(p, seen_bits.get(&p).copied().unwrap_or(false));
            // The Java method clears building.alarmed when it has at least
            // one choice (even if all constructor attempts fail).
            let has_choice = !rules.zombies_disabled
                && !(group.is_none() && rules.tutorial)
                && def.rects.iter().any(|r| {
                    let (mut x1, mut y1, mut x2, mut y2) = (r.x, r.y, r.get_x2(), r.get_y2());
                    if let Some([cx, cy]) = group {
                        x1 = x1.max(cx * 8);
                        y1 = y1.max(cy * 8);
                        x2 = x2.min((cx + 1) * 8);
                        y2 = y2.min((cy + 1) * 8);
                    }
                    (x1..x2).any(|x| {
                        (y1..y2)
                            .any(|y| population_spawn::can_spawn_at([x, y, def.level], &eligible))
                    })
                });
            if has_choice {
                self.world.meta_grid.building_defs[building.0 as usize].alarmed = false;
            }
            let mut batch = population_spawn::spawn_room(
                &def,
                count,
                group,
                facts,
                rand,
                |p| self.population_spawn_square(p, seen_bits.get(&p).copied().unwrap_or(false)),
                &mut create,
            )?;
            out.append(&mut batch);
        }
        Ok(out)
    }
}

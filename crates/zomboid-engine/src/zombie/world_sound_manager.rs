//! zombie.WorldSoundManager: world sounds (gunshots, footsteps, shouts, hits, repeating alarms/radios),
//! per-chunk sound indexing in single-player, hearing attenuation by distance and room boundaries, and sound life decay.
use std::collections::HashMap;

use crate::zombie::core::math::pz_math;
use crate::zombie::iso::iso_grid_square::GetSquare;

/// zombie.WorldSoundManager.MUFFLE_SOUND_DIFFERENT_ROOMS
const MUFFLE_SOUND_DIFFERENT_ROOMS: f32 = 1.2;
/// zombie.WorldSoundManager.MUFFLE_SOUND_INSIDE_OUTSIDE
const MUFFLE_SOUND_INSIDE_OUTSIDE: f32 = 1.4;

/// Identifies the source object of a `WorldSound` (matching Java reference identity `zom.soundSourceTarget == sound.source`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SoundSource {
    /// `source == null`
    #[default]
    None,
    /// The single-player stand-in `IsoPlayer`
    Player,
    /// A zombie (distinguished by id)
    Zombie(usize),
    /// A player-base appliance (`IsoRadio`/`IsoTelevision`/`IsoGenerator`/...)
    PlayerBase(u64),
    /// Any other world object / synthetic source
    Object(u64),
}

/// zombie.WorldSoundManager.WorldSound
#[derive(Clone, Debug, PartialEq)]
pub struct WorldSound {
    pub source: SoundSource,
    pub life: i32,
    pub radius: i32,
    pub stress_humans: bool,
    pub stress_zombies: bool,
    pub stress_animals: bool,
    pub volume: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub zombie_ignore_dist: f32,
    pub source_is_zombie: bool,
    pub source_is_player: bool,
    pub source_is_player_base: bool,
    pub stress_mod: f32,
    pub repeating: bool,
}

impl WorldSound {
    /// zombie.WorldSoundManager.WorldSound.init(Object, int, int, int, int, int, float, float, short)
    #[allow(clippy::too_many_arguments)]
    pub fn init(
        source: SoundSource,
        x: i32,
        y: i32,
        z: i32,
        radius: i32,
        volume: i32,
        zombie_ignore_dist: f32,
        stress_mod: f32,
        flags: i16,
    ) -> Self {
        WorldSound {
            source,
            life: 16,
            radius,
            stress_humans: (flags & 2) != 0,
            stress_zombies: (flags & 4) != 0,
            stress_animals: (flags & 1) != 0,
            volume,
            x,
            y,
            z,
            zombie_ignore_dist,
            source_is_player: matches!(source, SoundSource::Player),
            source_is_player_base: matches!(source, SoundSource::PlayerBase(_)),
            source_is_zombie: matches!(source, SoundSource::Zombie(_)),
            stress_mod,
            repeating: false,
        }
    }
}

/// zombie.WorldSoundManager.ResultBiggestSound
#[derive(Clone, Debug, Default)]
pub struct ResultBiggestSound {
    pub sound_id: Option<usize>,
    pub attract: f32,
}

/// zombie.iso.IsoUtils.DistanceToSquared(float, float, float, float, float, float)
pub fn distance_to_squared_3d(x1: f32, y1: f32, z1: f32, x2: f32, y2: f32, z2: f32) -> f32 {
    let dx = f64::from(x2 - x1);
    let dy = f64::from(y2 - y1);
    let dz = f64::from(z2 - z1);
    (dx * dx + dy * dy + dz * dz) as f32
}

/// zombie.iso.IsoUtils.DistanceManhatten(float, float, float, float)
pub fn distance_manhatten_2d(x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    (x2 - x1).abs() + (y2 - y1).abs()
}

/// zombie.WorldSoundManager
#[derive(Clone, Debug, Default)]
pub struct WorldSoundManager {
    /// Arena of sounds (alive or released; active entries are referenced by `sound_list` and `chunk_sounds`).
    arena: Vec<WorldSound>,
    /// Indices into `arena` matching `WorldSoundManager.soundList` order.
    pub sound_list: Vec<usize>,
    /// Indices into `arena` matching each `IsoChunk.soundList` in single-player.
    pub chunk_sounds: HashMap<(i32, i32), Vec<usize>>,
}

impl WorldSoundManager {
    /// zombie.WorldSoundManager.KillCell
    pub fn kill_cell(&mut self) {
        self.arena.clear();
        self.sound_list.clear();
        self.chunk_sounds.clear();
    }

    pub fn get(&self, id: usize) -> Option<&WorldSound> {
        self.arena.get(id)
    }

    /// zombie.WorldSoundManager.getHearingMultiplier(int)
    pub fn get_hearing_multiplier_int(hearing: i32) -> f32 {
        if hearing == 1 {
            3.0
        } else if hearing == 3 {
            0.45
        } else {
            1.0
        }
    }

    /// zombie.WorldSoundManager.getHearingMultiplier(IsoZombie)
    pub fn get_hearing_multiplier_zombie(
        zombie_hearing: i32,
        worn_items_hearing_mult: f32,
        weather_hearing_mult: f32,
    ) -> f32 {
        Self::get_hearing_multiplier_int(zombie_hearing)
            * worn_items_hearing_mult
            * weather_hearing_mult
    }

    /// zombie.WorldSoundManager.addSound(Object, int, int, int, int, int, float, float, boolean, boolean, boolean, boolean, short)
    #[allow(clippy::too_many_arguments)]
    pub fn add_sound(
        &mut self,
        source: SoundSource,
        x: i32,
        y: i32,
        z: i32,
        radius: i32,
        volume: i32,
        zombie_ignore_dist: f32,
        stress_mod: f32,
        source_is_zombie: bool,
        repeating: bool,
        flags: i16,
        lore_hearing: i32,
        has_chunk: impl Fn(i32, i32) -> bool,
        server: bool,
    ) -> Option<usize> {
        if radius <= 0 {
            return None;
        }
        let mut s = WorldSound::init(
            source,
            x,
            y,
            z,
            radius,
            volume,
            zombie_ignore_dist,
            stress_mod,
            flags,
        );
        s.repeating = repeating;
        if source == SoundSource::None {
            s.source_is_zombie = source_is_zombie;
        }
        let stress_humans = s.stress_humans;
        let stress_animals = s.stress_animals;
        let id = self.arena.len();
        self.arena.push(s);
        if !server {
            let mut hearing = lore_hearing;
            if hearing == 4 {
                hearing = 1;
            }
            if hearing == 5 {
                hearing = 2;
            }
            let animal_hearing_mult = if !stress_humans && !stress_animals {
                1.0f32
            } else {
                3.0f32
            };
            let zombie_hearing_mult = Self::get_hearing_multiplier_int(hearing);
            let radius_mult = pz_math::max(animal_hearing_mult, zombie_hearing_mult);
            let radius_max = f64::from(radius as f32 * radius_mult).ceil() as i32;
            // Java integer division truncates toward zero; upper bound is exclusive.
            let chunk_min_x = (x - radius_max) / 8;
            let chunk_min_y = (y - radius_max) / 8;
            let chunk_max_x = f64::from((x as f32 + radius_max as f32) / 8.0f32).ceil() as i32;
            let chunk_max_y = f64::from((y as f32 + radius_max as f32) / 8.0f32).ceil() as i32;
            for xx in chunk_min_x..chunk_max_x {
                for yy in chunk_min_y..chunk_max_y {
                    if has_chunk(xx, yy) {
                        self.chunk_sounds.entry((xx, yy)).or_default().push(id);
                    }
                }
            }
        }
        self.sound_list.push(id);
        Some(id)
    }

    /// zombie.WorldSoundManager.addSound(Object, int, int, int, int, int, boolean, float, float)
    #[allow(clippy::too_many_arguments)]
    pub fn add_sound_simple(
        &mut self,
        source: SoundSource,
        x: i32,
        y: i32,
        z: i32,
        radius: i32,
        volume: i32,
        stress_humans: bool,
        zombie_ignore_dist: f32,
        stress_mod: f32,
        repeating: bool,
        lore_hearing: i32,
        has_chunk: impl Fn(i32, i32) -> bool,
    ) -> Option<usize> {
        let mut flags = 4i16;
        if stress_humans {
            flags |= 2;
        }
        self.add_sound(
            source,
            x,
            y,
            z,
            radius,
            volume,
            zombie_ignore_dist,
            stress_mod,
            false,
            repeating,
            flags,
            lore_hearing,
            has_chunk,
            false,
        )
    }

    /// zombie.WorldSoundManager.getSoundZomb(IsoZombie)
    pub fn get_sound_zomb(
        &self,
        sound_source_target: SoundSource,
        cur_sq: Option<(i32, i32, i32)>,
        server: bool,
    ) -> Option<usize> {
        if sound_source_target == SoundSource::None {
            return None;
        }
        let (cx, cy, _) = cur_sq?;
        let chunk_key = (cx.div_euclid(8), cy.div_euclid(8));
        let list: &[usize] = if !server {
            self.chunk_sounds.get(&chunk_key).map_or(&[], Vec::as_slice)
        } else {
            &self.sound_list
        };
        for &id in list {
            let sound = &self.arena[id];
            if sound.source == sound_source_target && sound.stress_zombies {
                return Some(id);
            }
        }
        None
    }

    /// zombie.WorldSoundManager.getBiggestSoundZomb(int, int, int, boolean, IsoZombie)
    #[allow(clippy::too_many_arguments)]
    pub fn get_biggest_sound_zomb(
        &self,
        x: i32,
        y: i32,
        z: i32,
        ignore_by_same_type: bool,
        cur_sq: Option<(i32, i32, i32)>,
        hearing_mult: f32,
        squares: &dyn GetSquare,
        server: bool,
    ) -> ResultBiggestSound {
        let Some((cx, cy, _)) = cur_sq else {
            return ResultBiggestSound {
                sound_id: None,
                attract: 0.0,
            };
        };
        let chunk_key = (cx.div_euclid(8), cy.div_euclid(8));
        let list: &[usize] = if !server {
            self.chunk_sounds.get(&chunk_key).map_or(&[], Vec::as_slice)
        } else {
            &self.sound_list
        };
        let mut largest_sound = -1_000_000.0f32;
        let mut largest: Option<usize> = None;
        for &id in list {
            let sound = &self.arena[id];
            if !sound.stress_zombies || sound.radius == 0 {
                continue;
            }
            let dist = distance_to_squared_3d(
                x as f32,
                y as f32,
                (z * 3) as f32,
                sound.x as f32,
                sound.y as f32,
                (sound.z * 3) as f32,
            );
            let radius = sound.radius as f32 * hearing_mult;
            if dist > radius * radius {
                continue;
            }
            if dist < sound.zombie_ignore_dist * sound.zombie_ignore_dist && z == sound.z {
                continue;
            }
            if ignore_by_same_type && sound.source_is_zombie {
                continue;
            }
            let sq = squares.get_grid_square(sound.x, sound.y, sound.z);
            let sq2 = squares.get_grid_square(x, y, z);
            let mut delta = dist / (radius * radius);
            if let (Some(sq), Some(sq2)) = (sq, sq2) {
                if sq.room != sq2.room {
                    delta *= MUFFLE_SOUND_DIFFERENT_ROOMS;
                    if sq2.room.is_none() || sq.room.is_none() {
                        delta *= MUFFLE_SOUND_INSIDE_OUTSIDE;
                    }
                }
            }
            delta = 1.0f32 - delta;
            if delta <= 0.0f32 {
                continue;
            }
            if delta > 1.0f32 {
                delta = 1.0f32;
            }
            let tot = sound.volume as f32 * delta;
            if tot > largest_sound {
                largest_sound = tot;
                largest = Some(id);
            }
        }
        ResultBiggestSound {
            sound_id: largest,
            attract: largest_sound,
        }
    }

    /// zombie.WorldSoundManager.getSoundAttract(WorldSound, IsoZombie)
    pub fn get_sound_attract(
        &self,
        sound_id: Option<usize>,
        zom_x: f32,
        zom_y: f32,
        zom_z: f32,
        hearing_mult: f32,
        squares: &dyn GetSquare,
    ) -> f32 {
        let Some(id) = sound_id else {
            return 0.0;
        };
        let Some(sound) = self.arena.get(id) else {
            return 0.0;
        };
        if sound.radius == 0 || sound.source_is_zombie {
            return 0.0;
        }
        let dist_sq = distance_to_squared_3d(
            zom_x,
            zom_y,
            zom_z * 3.0f32,
            sound.x as f32,
            sound.y as f32,
            (sound.z * 3) as f32,
        );
        let radius = sound.radius as f32 * hearing_mult;
        if dist_sq > radius * radius {
            return 0.0;
        }
        if dist_sq < sound.zombie_ignore_dist * sound.zombie_ignore_dist && zom_z == sound.z as f32
        {
            return 0.0;
        }
        let sq = squares.get_grid_square(sound.x, sound.y, sound.z);
        let sq2 = squares.get_grid_square(
            pz_math::fastfloor(zom_x),
            pz_math::fastfloor(zom_y),
            pz_math::fastfloor(zom_z),
        );
        let mut delta = dist_sq / (radius * radius);
        if let (Some(sq), Some(sq2)) = (sq, sq2) {
            if sq.room != sq2.room {
                delta *= MUFFLE_SOUND_DIFFERENT_ROOMS;
                if sq2.room.is_none() || sq.room.is_none() {
                    delta *= MUFFLE_SOUND_INSIDE_OUTSIDE;
                }
            }
        }
        delta = pz_math::clamp_01(1.0f32 - delta);
        sound.volume as f32 * delta
    }

    /// zombie.WorldSoundManager.getStressFromSounds(int, int, int)
    pub fn get_stress_from_sounds(&self, x: i32, y: i32, _z: i32) -> f32 {
        let mut ret = 0.0f32;
        for &id in &self.sound_list {
            let sound = &self.arena[id];
            if sound.stress_humans && sound.radius != 0 {
                let dist =
                    distance_manhatten_2d(x as f32, y as f32, sound.x as f32, sound.y as f32);
                let mut delta = 1.0f32 - dist / sound.radius as f32;
                if delta <= 0.0f32 {
                    continue;
                }
                if delta > 1.0f32 {
                    delta = 1.0f32;
                }
                ret += delta * sound.stress_mod;
            }
        }
        ret
    }

    /// zombie.WorldSoundManager.update + zombie.iso.IsoChunk.updateSounds
    pub fn update(&mut self, server: bool) {
        if !server {
            for list in self.chunk_sounds.values_mut() {
                let mut i = 0;
                while i < list.len() {
                    let id = list[i];
                    if self.arena[id].life <= 0 {
                        list.remove(i);
                    } else {
                        i += 1;
                    }
                }
            }
        }
        let mut i = 0;
        while i < self.sound_list.len() {
            let id = self.sound_list[i];
            if self.arena[id].life > 0 {
                self.arena[id].life -= 1;
                i += 1;
            } else {
                self.sound_list.remove(i);
            }
        }
    }
}

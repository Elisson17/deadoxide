//! zombie.inventory.types.HandWeapon and zombie.inventory.types.WeaponPart: weapon state, attachments, and serialization.
use super::item::ItemId;

/// zombie.inventory.types.WeaponPart: the fields that class adds to `InventoryItem`.
#[derive(Clone, Debug)]
pub struct WeaponPartData {
    pub part_type: Option<String>,
    pub weight_modifier: f32,
    pub use_delta: f32,
}

/// zombie.inventory.types.HandWeapon: the fields that class adds to `InventoryItem`.
#[derive(Clone, Debug)]
pub struct HandWeaponData {
    pub max_range: f32,
    pub min_range_ranged: f32,
    pub clip_size: i32,
    pub min_damage: f32,
    pub max_damage: f32,
    pub recoil_delay: i32,
    pub aiming_time: i32,
    pub reload_time: i32,
    pub hit_chance: i32,
    pub min_angle: f32,
    pub max_angle: f32,
    pub fire_mode: Option<String>,
    pub cyclic_rate_multiplier: f32,
    pub explosion_timer: i32,
    pub blood_level: f32,
    pub contains_clip: bool,
    pub round_chambered: bool,
    pub is_jammed: bool,
    pub weapon_sprite: Option<String>,
    pub min_sight_range: f32,
    pub max_sight_range: f32,
    pub have_chamber: bool,
    pub magazine_type: Option<String>,
    pub ranged: bool,
    /// `weaponSpritesByIndex` when the script specifies `WeaponSpritesByIndex` (`None` = null).
    pub weapon_sprites_by_index: Option<Vec<String>>,
    /// `attachmentList`: attached `WeaponPart` items in insertion order.
    pub attachments: Vec<ItemId>,
}

impl HandWeaponData {
    /// zombie.inventory.types.HandWeapon.setBloodLevel
    pub fn set_blood_level(&mut self, level: f32) {
        self.blood_level = level.clamp(0.0f32, 1.0f32);
    }

    /// zombie.inventory.types.HandWeapon.getWeaponSprite
    pub fn weapon_sprite(&self, model_index: i32) -> Option<&str> {
        if model_index != -1 {
            if let Some(list) = &self.weapon_sprites_by_index {
                if let Some(s) = list.get(model_index as usize) {
                    return Some(s.as_str());
                }
            }
        }
        self.weapon_sprite.as_deref()
    }
}

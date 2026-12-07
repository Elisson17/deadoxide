//! zombie.core.skinnedmodel.visual.ItemVisual as a live item holds it: how a bag (and later clothing) looks. The load-only
//! `item_visual::ItemVisual` keeps the colour as the three bytes a save holds; here it is the `ImmutableColor` the class
//! holds (a picked tint is a float colour, and `save` turns it into bytes the way `getRedByte` does).
use crate::java_nio::{write_string, ByteBufferWriter};
use crate::zombie::core::immutable_color::ImmutableColor;
use crate::zombie::core::skinnedmodel::population::clothing_decals::ClothingDecals;
use crate::zombie::core::skinnedmodel::population::clothing_item::ClothingItem;
use crate::zombie::core::skinnedmodel::population::outfit_rng::OutfitRng;
use crate::zombie::core::skinnedmodel::visual::item_visual::{
    ItemVisual as LoadedVisual, BLOOD_BODY_PART_COUNT,
};
use crate::zombie::util::string_utils::is_null_or_whitespace;

/// zombie.core.skinnedmodel.visual.ItemVisual: the fields `save` writes. A null string of the original is the empty
/// string here (it is written as one, and every test of it is `isNullOrWhitespace` or `equalsIgnoreCase`).
#[derive(Clone, Debug, PartialEq)]
pub struct Visual {
    pub full_type: String,
    pub clothing_item_name: String,
    pub alternate_model_name: String,
    pub hue: f32,
    pub tint: Option<ImmutableColor>,
    pub base_texture: i32,
    pub texture_choice: i32,
    pub decal: Option<String>,
    pub blood: Option<[i8; BLOOD_BODY_PART_COUNT]>,
    pub dirt: Option<[i8; BLOOD_BODY_PART_COUNT]>,
    pub holes: Option<[i8; BLOOD_BODY_PART_COUNT]>,
    pub basic_patches: Option<[i8; BLOOD_BODY_PART_COUNT]>,
    pub denim_patches: Option<[i8; BLOOD_BODY_PART_COUNT]>,
    pub leather_patches: Option<[i8; BLOOD_BODY_PART_COUNT]>,
}

impl Default for Visual {
    /// The field initialisers of zombie.core.skinnedmodel.visual.ItemVisual.
    fn default() -> Self {
        Visual {
            full_type: String::new(),
            clothing_item_name: String::new(),
            alternate_model_name: String::new(),
            hue: f32::INFINITY,
            tint: None,
            base_texture: -1,
            texture_choice: -1,
            decal: None,
            blood: None,
            dirt: None,
            holes: None,
            basic_patches: None,
            denim_patches: None,
            leather_patches: None,
        }
    }
}

/// `(byte)((int)(c * 255.0F) & 0xFF)`: ImmutableColor.getRedByte, getGreenByte and getBlueByte.
fn color_byte(c: f32) -> i8 {
    ((c * 255.0f32) as i32 & 0xFF) as u8 as i8
}

impl Visual {
    /// What `ItemVisual.load` made: the tint is `new ImmutableColor(int r, int g, int b)` (`r / 255.0F`, alpha 1).
    pub fn from_loaded(v: &LoadedVisual) -> Visual {
        Visual {
            full_type: v.full_type.clone(),
            clothing_item_name: v.clothing_item_name.clone(),
            alternate_model_name: v.alternate_model_name.clone(),
            hue: v.hue,
            tint: v.tint.map(|[r, g, b]| ImmutableColor {
                r: r as f32 / 255.0f32,
                g: g as f32 / 255.0f32,
                b: b as f32 / 255.0f32,
                a: 1.0,
            }),
            base_texture: v.base_texture,
            texture_choice: v.texture_choice,
            decal: v.decal.clone(),
            blood: v.blood,
            dirt: v.dirt,
            holes: v.holes,
            basic_patches: v.basic_patches,
            denim_patches: v.denim_patches,
            leather_patches: v.leather_patches,
        }
    }

    /// ItemVisual.getHue(ClothingItem): a clothing item that allows a random hue gets one (once), else the hue is 0.
    pub fn pick_hue(&mut self, ci: &ClothingItem, rng: &mut OutfitRng) {
        if ci.allow_random_hue {
            if self.hue == f32::INFINITY {
                self.hue = rng.next(200) as f32 / 100.0f32 - 1.0f32;
            }
        } else {
            self.hue = 0.0;
        }
    }

    /// ItemVisual.getTint(ClothingItem) (the visual's `inventoryItem`, which only a vehicle part sets, is null here): a
    /// random tint where the clothing item allows it, else white.
    pub fn pick_tint(&mut self, ci: &ClothingItem, rng: &mut OutfitRng, no_black_clothes: bool) {
        if ci.allow_random_tint {
            if self.tint.is_none() {
                self.tint = Some(rng.random_immutable_color(no_black_clothes, false));
            }
        } else {
            self.tint = Some(ImmutableColor::WHITE);
        }
    }

    /// ItemVisual.getBaseTexture(ClothingItem)
    pub fn pick_base_texture(&mut self, ci: &ClothingItem, rng: &mut OutfitRng) {
        if ci.base_textures.is_empty() {
            self.base_texture = -1;
        } else if self.base_texture < 0 || self.base_texture as usize >= ci.base_textures.len() {
            self.base_texture = rng.next(ci.base_textures.len() as i32);
        }
    }

    /// ItemVisual.getTextureChoice(ClothingItem)
    pub fn pick_texture_choice(&mut self, ci: &ClothingItem, rng: &mut OutfitRng) {
        if ci.texture_choices.is_empty() {
            self.texture_choice = -1;
        } else if self.texture_choice < 0
            || self.texture_choice as usize >= ci.texture_choices.len()
        {
            self.texture_choice = rng.next(ci.texture_choices.len() as i32);
        }
    }

    /// ItemVisual.getDecal(ClothingItem): `ClothingDecals.instance.getRandomDecal(group)` once, where the clothing
    /// item names a decal group (a null `ClothingDecals.instance` is the original's NullPointerException).
    pub fn pick_decal(
        &mut self,
        ci: &ClothingItem,
        rng: &mut OutfitRng,
        decals: Option<&ClothingDecals>,
    ) -> Result<(), String> {
        if is_null_or_whitespace(ci.decal_group.as_deref()) {
            self.decal = None;
        } else if self.decal.is_none() {
            let Some(d) = decals else {
                return Err("java.lang.NullPointerException: ClothingDecals.instance".to_string());
            };
            self.decal = d.get_random_decal(ci.decal_group.as_deref().unwrap_or(""), rng)?;
        }
        Ok(())
    }

    /// ItemVisual.pickUninitializedValues for a clothing item that is ready: the hue, tint, base texture, texture choice
    /// and decal, in that order.
    pub fn pick_uninitialized_values(
        &mut self,
        ci: &ClothingItem,
        rng: &mut OutfitRng,
        decals: Option<&ClothingDecals>,
        no_black_clothes: bool,
    ) -> Result<(), String> {
        self.pick_hue(ci, rng);
        self.pick_tint(ci, rng, no_black_clothes);
        self.pick_base_texture(ci, rng);
        self.pick_texture_choice(ci, rng);
        self.pick_decal(ci, rng, decals)
    }

    /// ItemVisual.save
    pub fn save(&self, w: &mut ByteBufferWriter) {
        let mut flags1: i8 = 0;
        if self.tint.is_some() {
            flags1 |= 1;
        }
        if self.base_texture != -1 {
            flags1 |= 2;
        }
        if self.texture_choice != -1 {
            flags1 |= 4;
        }
        if self.hue != f32::INFINITY {
            flags1 |= 8;
        }
        if !is_null_or_whitespace(self.decal.as_deref()) {
            flags1 |= 16;
        }
        w.put(flags1);
        write_string(w, Some(&self.full_type));
        write_string(w, Some(&self.alternate_model_name));
        write_string(w, Some(&self.clothing_item_name));
        if let Some(t) = &self.tint {
            w.put(color_byte(t.r));
            w.put(color_byte(t.g));
            w.put(color_byte(t.b));
        }
        if self.base_texture != -1 {
            w.put(self.base_texture as i8);
        }
        if self.texture_choice != -1 {
            w.put(self.texture_choice as i8);
        }
        if self.hue != f32::INFINITY {
            w.put_float(self.hue);
        }
        if !is_null_or_whitespace(self.decal.as_deref()) {
            write_string(w, self.decal.as_deref());
        }
        for part in [
            &self.blood,
            &self.dirt,
            &self.holes,
            &self.basic_patches,
            &self.denim_patches,
            &self.leather_patches,
        ] {
            match part {
                Some(a) => {
                    w.put(a.len() as i8);
                    for &v in a {
                        w.put(v);
                    }
                }
                None => w.put(0),
            }
        }
    }
}

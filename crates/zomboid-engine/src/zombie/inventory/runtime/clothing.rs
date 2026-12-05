//! zombie.inventory.types.Clothing and zombie.characterTextures.BloodClothingType for live items.
use super::visual::Visual;
use crate::java_nio::{ByteBuffer, ByteBufferWriter};

/// zombie.characterTextures.BloodBodyPartType ordinals (0..18).
const HAND_L: usize = 0;
const HAND_R: usize = 1;
const FORE_ARM_L: usize = 2;
const FORE_ARM_R: usize = 3;
const UPPER_ARM_L: usize = 4;
const UPPER_ARM_R: usize = 5;
const TORSO_UPPER: usize = 6;
const TORSO_LOWER: usize = 7;
const HEAD: usize = 8;
const NECK: usize = 9;
const GROIN: usize = 10;
const UPPER_LEG_L: usize = 11;
const UPPER_LEG_R: usize = 12;
const LOWER_LEG_L: usize = 13;
const LOWER_LEG_R: usize = 14;
const FOOT_L: usize = 15;
const FOOT_R: usize = 16;
const BACK: usize = 17;

/// zombie.characterTextures.BloodClothingType
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BloodClothingType {
    Apron,
    ShirtNoSleeves,
    JumperNoSleeves,
    Shirt,
    ShirtLongSleeves,
    Jumper,
    Jacket,
    LongJacket,
    ShortsShort,
    Trousers,
    Shoes,
    FullHelmet,
    Bag,
    Hands,
    Head,
    Neck,
    Groin,
    UpperBody,
    LowerBody,
    LowerLegs,
    UpperLegs,
    LowerArms,
    UpperArms,
    HandL,
    HandR,
    ForeArmL,
    ForeArmR,
    UpperArmL,
    UpperArmR,
    UpperLegL,
    UpperLegR,
    LowerLegL,
    LowerLegR,
    FootL,
    FootR,
}

impl BloodClothingType {
    /// zombie.characterTextures.BloodClothingType.fromString
    pub fn from_str_name(s: &str) -> Option<Self> {
        Some(match s {
            "Apron" => Self::Apron,
            "ShirtNoSleeves" => Self::ShirtNoSleeves,
            "JumperNoSleeves" => Self::JumperNoSleeves,
            "Shirt" => Self::Shirt,
            "ShirtLongSleeves" => Self::ShirtLongSleeves,
            "Jumper" => Self::Jumper,
            "Jacket" => Self::Jacket,
            "LongJacket" => Self::LongJacket,
            "ShortsShort" => Self::ShortsShort,
            "Trousers" => Self::Trousers,
            "Shoes" => Self::Shoes,
            "FullHelmet" => Self::FullHelmet,
            "Bag" => Self::Bag,
            "Hands" => Self::Hands,
            "Head" => Self::Head,
            "Neck" => Self::Neck,
            "Groin" => Self::Groin,
            "UpperBody" => Self::UpperBody,
            "LowerBody" => Self::LowerBody,
            "LowerLegs" => Self::LowerLegs,
            "UpperLegs" => Self::UpperLegs,
            "LowerArms" => Self::LowerArms,
            "UpperArms" => Self::UpperArms,
            "Hand_L" => Self::HandL,
            "Hand_R" => Self::HandR,
            "ForeArm_L" => Self::ForeArmL,
            "ForeArm_R" => Self::ForeArmR,
            "UpperArm_L" => Self::UpperArmL,
            "UpperArm_R" => Self::UpperArmR,
            "UpperLeg_L" => Self::UpperLegL,
            "UpperLeg_R" => Self::UpperLegR,
            "LowerLeg_L" => Self::LowerLegL,
            "LowerLeg_R" => Self::LowerLegR,
            "Foot_L" => Self::FootL,
            "Foot_R" => Self::FootR,
            _ => return None,
        })
    }

    /// zombie.characterTextures.BloodClothingType.coveredParts
    pub fn covered_parts(self) -> &'static [usize] {
        match self {
            Self::Apron => &[TORSO_UPPER, TORSO_LOWER, UPPER_LEG_L, UPPER_LEG_R],
            Self::ShirtNoSleeves | Self::JumperNoSleeves => &[TORSO_UPPER, TORSO_LOWER, BACK],
            Self::Shirt => &[TORSO_UPPER, TORSO_LOWER, BACK, UPPER_ARM_L, UPPER_ARM_R],
            Self::ShirtLongSleeves | Self::Jumper => &[
                TORSO_UPPER,
                TORSO_LOWER,
                BACK,
                UPPER_ARM_L,
                UPPER_ARM_R,
                FORE_ARM_L,
                FORE_ARM_R,
            ],
            Self::Jacket => &[
                TORSO_UPPER,
                TORSO_LOWER,
                BACK,
                UPPER_ARM_L,
                UPPER_ARM_R,
                FORE_ARM_L,
                FORE_ARM_R,
                NECK,
            ],
            Self::LongJacket => &[
                TORSO_UPPER,
                TORSO_LOWER,
                BACK,
                UPPER_ARM_L,
                UPPER_ARM_R,
                FORE_ARM_L,
                FORE_ARM_R,
                NECK,
                GROIN,
                UPPER_LEG_L,
                UPPER_LEG_R,
            ],
            Self::ShortsShort => &[GROIN, UPPER_LEG_L, UPPER_LEG_R],
            Self::Trousers => &[GROIN, UPPER_LEG_L, UPPER_LEG_R, LOWER_LEG_L, LOWER_LEG_R],
            Self::Shoes => &[FOOT_L, FOOT_R],
            Self::FullHelmet | Self::Head => &[HEAD],
            Self::Bag => &[BACK],
            Self::Hands => &[HAND_L, HAND_R],
            Self::Neck => &[NECK],
            Self::Groin => &[GROIN],
            Self::UpperBody => &[TORSO_UPPER],
            Self::LowerBody => &[TORSO_LOWER],
            Self::LowerLegs => &[LOWER_LEG_L, LOWER_LEG_R],
            Self::UpperLegs => &[UPPER_LEG_L, UPPER_LEG_R],
            Self::LowerArms => &[FORE_ARM_L, FORE_ARM_R],
            Self::UpperArms => &[UPPER_ARM_L, UPPER_ARM_R],
            Self::HandL => &[HAND_L],
            Self::HandR => &[HAND_R],
            Self::ForeArmL => &[FORE_ARM_L],
            Self::ForeArmR => &[FORE_ARM_R],
            Self::UpperArmL => &[UPPER_ARM_L],
            Self::UpperArmR => &[UPPER_ARM_R],
            Self::UpperLegL => &[UPPER_LEG_L],
            Self::UpperLegR => &[UPPER_LEG_R],
            Self::LowerLegL => &[LOWER_LEG_L],
            Self::LowerLegR => &[LOWER_LEG_R],
            Self::FootL => &[FOOT_L],
            Self::FootR => &[FOOT_R],
        }
    }
}

/// zombie.scripting.objects.Item.DoParam("BloodLocation"): `;`-separated `BloodClothingType` names.
pub fn parse_blood_location(val: &str) -> Vec<Option<BloodClothingType>> {
    crate::java::split_char(val, ';')
        .into_iter()
        .map(|s| BloodClothingType::from_str_name(crate::java::trim(s)))
        .collect()
}

/// zombie.characterTextures.BloodClothingType.getCoveredParts
pub fn covered_parts(types: &[Option<BloodClothingType>]) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    for t in types {
        let Some(bct) = t else {
            return Err("java.lang.NullPointerException: BloodClothingType".to_string());
        };
        out.extend_from_slice(bct.covered_parts());
    }
    Ok(out)
}

/// zombie.inventory.types.Clothing.ClothingPatch
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClothingPatch {
    pub tailor_lvl: i32,
    pub fabric_type: i32,
    pub scratch_defense: i32,
    pub bite_defense: i32,
    pub has_hole: bool,
    pub condition_gain: i32,
}

impl ClothingPatch {
    /// zombie.inventory.types.Clothing.ClothingPatch.save
    pub fn save(&self, w: &mut ByteBufferWriter) {
        w.put(self.tailor_lvl as i8);
        w.put(self.fabric_type as i8);
        w.put(self.scratch_defense as i8);
        w.put(self.bite_defense as i8);
        w.put(i8::from(self.has_hole));
        w.put_short(self.condition_gain as i16);
    }

    /// zombie.inventory.types.Clothing.ClothingPatch.load
    pub fn load(buf: &mut ByteBuffer) -> Result<Self, String> {
        Ok(Self {
            tailor_lvl: i32::from(buf.get()?),
            fabric_type: i32::from(buf.get()?),
            scratch_defense: i32::from(buf.get()?),
            bite_defense: i32::from(buf.get()?),
            has_hole: buf.get()? != 0,
            condition_gain: i32::from(buf.get_short()?),
        })
    }
}

/// zombie.inventory.types.Clothing: the fields that class adds to `InventoryItem`.
#[derive(Clone, Debug)]
pub struct ClothingData {
    pub temperature: f32,
    pub insulation: f32,
    pub windresistance: f32,
    pub water_resistance: f32,
    /// `HashMap<Integer, ClothingPatch>` stored as `(part_index, patch)` in insertion order.
    pub patches: Option<Vec<(i32, ClothingPatch)>>,
    pub sprite_name: Option<String>,
    pub palette: Option<String>,
    pub blood_level: f32,
    pub dirtyness: f32,
    pub wetness: f32,
    pub weight_wet: f32,
    pub last_wetness_update: f32,
    pub condition_lower_chance: i32,
    pub stomp_power: f32,
    pub run_speed_modifier: f32,
    pub combat_speed_modifier: f32,
    pub remove_on_broken: bool,
    pub can_have_holes: bool,
    pub bite_defense: f32,
    pub scratch_defense: f32,
    pub bullet_defense: f32,
    pub neck_protection_modifier: f32,
    pub chance_to_fall: i32,
    pub blood_clothing_type: Option<Vec<Option<BloodClothingType>>>,
}

impl ClothingData {
    /// zombie.characterTextures.BloodClothingType.calcTotalBloodLevel
    pub fn calc_total_blood_level(&mut self, visual: Option<&Visual>) -> Result<(), String> {
        let Some(vis) = visual else {
            self.blood_level = 0.0;
            return Ok(());
        };
        let Some(types) = self.blood_clothing_type.as_deref() else {
            self.blood_level = 0.0;
            return Ok(());
        };
        let parts = covered_parts(types)?;
        if parts.is_empty() {
            self.blood_level = 0.0;
            return Ok(());
        }
        let mut total = 0.0f32;
        for &part in &parts {
            let v = vis
                .blood
                .map_or(0.0f32, |a| f32::from(a[part] as u8) / 255.0f32);
            total += v * 100.0f32;
        }
        self.blood_level = total / parts.len() as f32;
        Ok(())
    }

    /// zombie.characterTextures.BloodClothingType.calcTotalDirtLevel
    pub fn calc_total_dirt_level(&mut self, visual: Option<&Visual>) -> Result<(), String> {
        let Some(vis) = visual else {
            self.dirtyness = 0.0;
            return Ok(());
        };
        let Some(types) = self.blood_clothing_type.as_deref() else {
            self.dirtyness = 0.0;
            return Ok(());
        };
        let parts = covered_parts(types)?;
        if parts.is_empty() {
            self.dirtyness = 0.0;
            return Ok(());
        }
        let mut total = 0.0f32;
        for &part in &parts {
            let v = vis
                .dirt
                .map_or(0.0f32, |a| f32::from(a[part] as u8) / 255.0f32);
            total += v * 100.0f32;
        }
        self.dirtyness = total / parts.len() as f32;
        Ok(())
    }
}

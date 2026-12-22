//! zombie.iso.IsoPuddles: the state its constructor (the client's branch) and `applyPuddlesQuality` leave. NOT PORTED:
//! `apiId`, the vertex buffers and the shader program (GL), RenderData, and everything that runs in the world
//! (`update`, `render`, the network values).
use crate::zombie::core::textures::texture::TextureRef;

/// zombie.iso.IsoPuddles.PuddlesFloat (`min` 0, `max` 1 and `delta` 0.01 are constants).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PuddlesFloat {
    pub final_value: f32,
    pub is_admin_override: bool,
    pub admin_value: f32,
    pub id: i32,
    pub name: String,
}

/// zombie.iso.IsoPuddles.FLOAT_RAIN .. FLOAT_RAININTENSITY's names, the translation keys `setup` reads in order.
const FLOAT_NAMES: [&str; 5] = [
    "IGUI_PuddlesControl_Rain",
    "IGUI_PuddlesControl_WetGround",
    "IGUI_PuddlesControl_MudPuddle",
    "IGUI_PuddlesControl_PuddleSize",
    "IGUI_PuddlesControl_RainIntensity",
];

/// zombie.iso.IsoPuddles
#[derive(Clone, Default)]
pub struct IsoPuddles {
    /// `effect`: the name `new PuddlesShader(name)` was given (None is null)
    pub effect: Option<&'static str>,
    pub puddles_param_wind_int: (f32, f32),
    pub tex_hm: Option<TextureRef>,
    /// `leakingPuddlesInTheRoom` and `isShaderEnable` (statics, false until the first `applyPuddlesQuality`)
    pub leaking_puddles_in_the_room: bool,
    pub is_shader_enable: bool,
    /// `climateFloats`: rain, wetGround, muddyPuddles, puddlesSize, rainIntensity
    pub climate_floats: [PuddlesFloat; 5],
}

impl IsoPuddles {
    /// zombie.iso.IsoPuddles(), not on a server: `texture` is Texture.getSharedTexture, `get_text`
    /// Translator.getText; the two numbers as in `apply_puddles_quality`.
    pub fn new(
        texture: &mut dyn FnMut(&str) -> Option<TextureRef>,
        get_text: &dyn Fn(&str) -> String,
        perf_puddles: i32,
        puddles_quality: i32,
    ) -> IsoPuddles {
        let mut puddles = IsoPuddles {
            tex_hm: texture("media/textures/puddles_hm.png"),
            ..Default::default()
        };
        puddles.apply_puddles_quality(perf_puddles, puddles_quality);
        puddles.puddles_param_wind_int = (0.0, 0.0);
        puddles.setup(get_text);
        puddles
    }

    /// zombie.iso.IsoPuddles.setup: five new PuddlesFloats with their ids and translated names.
    fn setup(&mut self, get_text: &dyn Fn(&str) -> String) {
        for (id, key) in FLOAT_NAMES.into_iter().enumerate() {
            self.climate_floats[id] = PuddlesFloat {
                id: id as i32,
                name: get_text(key),
                ..Default::default()
            };
        }
    }

    /// zombie.iso.IsoPuddles.applyPuddlesQuality: `perf_puddles` (Core.getPerfPuddles) 0 lets rooms leak and 3 turns
    /// the shader off; otherwise `puddles_quality` (PerformanceSettings.puddlesQuality) 2, 1, 0 picks the program.
    pub fn apply_puddles_quality(&mut self, perf_puddles: i32, puddles_quality: i32) {
        self.leaking_puddles_in_the_room = perf_puddles == 0;
        if perf_puddles == 3 {
            self.is_shader_enable = false;
        } else {
            self.is_shader_enable = true;
            if puddles_quality == 2 {
                self.effect = Some("puddles_lq");
            }
            if puddles_quality == 1 {
                self.effect = Some("puddles_mq");
            }
            if puddles_quality == 0 {
                self.effect = Some("puddles_hq");
            }
        }
    }
}

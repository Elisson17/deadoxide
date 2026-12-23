//! zombie.iso.weather.fog.ImprovedFog: the statics `init` sets. NOT PORTED: the drawing (`startRender` to `endRender`).
use crate::zombie::iso::weather::fx::stepped_update_float::SteppedUpdateFloat;

/// zombie.iso.weather.fog.ImprovedFog's statics (`climateManager` is the caller's).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImprovedFog {
    pub fog_intensity: SteppedUpdateFloat,
    pub base_alpha: f32,
}

impl Default for ImprovedFog {
    fn default() -> Self {
        ImprovedFog {
            fog_intensity: SteppedUpdateFloat::new(0.0, 0.005, 0.0, 1.0),
            base_alpha: 0.0,
        }
    }
}

impl ImprovedFog {
    /// zombie.iso.weather.fog.ImprovedFog.init, `climate_fog`: `ClimateManager.getInstance().getFogIntensity()`
    pub fn init(&mut self, climate_fog: f32) {
        self.fog_intensity.set_target(climate_fog);
        self.fog_intensity.override_current_value(climate_fog);
        self.base_alpha = self.fog_intensity.value();
    }
}

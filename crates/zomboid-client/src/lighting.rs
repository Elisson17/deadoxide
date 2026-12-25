//! The light colours the original puts on every sprite of a chunk, from the per-square result of the ported `Lighting64.dll`
//! colour half (`zomboid_scene::cutaway_view::SquareLight`, the `JNILighting` cache).
//!
//! Four colours per drawn quad, ABGR ints in the order of `TextureDraw.col0..col3` (top-left, top-right, bottom-right,
//! bottom-left of the sprite quad). Which ones the original sets depends on what is drawn:
//!
//! * floor tiles: `FBORenderCell.renderFloor` hands the four corner colours to `FloorShaperDeDiamond`, which replaces the
//!   quad colours with the corner colours rotated half a step (`FloorShaper.accept`, `FloorShaperDeDiamond.accept`);
//!   attached sprites of the floor use `FloorShaperAttachedSprites` (the corners unrotated);
//! * walls, door frames: `IsoGridSquare.DoWallLightingN/W` (and `DoWallLightingNW`) fill `WallShaperWhole.col` from the
//!   lower and upper vertex lights, with the 1.045 / 0.955 edge adjustment;
//! * everything else: `IsoObject.render(..., lightInfo, ...)`, one colour for the whole sprite (`prepareToRender`).
//!
//! The texture is multiplied by this colour in `world_fbo.wgsl` (`chunkShader.vert` passes `vCol`, `chunkShader.frag`
//! multiplies `texture * col`), the same texture × vertex colour the original does.
//!
//! PLACEHOLDER (not ported, listed in docs/COMPATIBILITY.md): the `unlit` sprite flag, `customColor`/`tintMod` of objects,
//! `forceAmbient` sprites, the blacked-out building fade, the water shore alpha, the diamond floor shaper (water), and the
//! split of a NW wall into its two halves (one quad gets the four outer corner colours).

use zomboid_engine::zombie::core::opengl::render_settings::{
    sky_light_level, update_render_settings, RenderSettingsInput,
};
use zomboid_engine::zombie::iso::iso_chunk::GeneratorRange;
use zomboid_engine::zombie::iso::lighting_lights::LightPower;
use zomboid_engine::zombie::iso::weather::climate_live::LiveClimate;
use zomboid_engine::zombie::iso::weather::climate_manager::{
    COLOR_GLOBAL_LIGHT, FLOAT_AMBIENT, FLOAT_DAYLIGHT_STRENGTH, FLOAT_DESATURATION,
    FLOAT_FOG_INTENSITY, FLOAT_NIGHT_STRENGTH, FLOAT_VIEW_DISTANCE,
};
use zomboid_engine::zombie::iso::weather::thunder_storm::PlayerLightning;
use zomboid_engine::zombie::sandbox_options::SandboxOptions;
use zomboid_scene::cutaway_view::{LightMap, SquareLight};
use zomboid_scene::scene::{SpriteDepthKind, StaticRenderLayer};
use zomboid_scene::sim::GameClock;

/// The climate-driven inputs of the lighting: what `RenderSettings` gives `LightingJNI.stateEndFrame` and the screen shader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClimateLight {
    /// `GameTime.getSkyLightLevel()`: the sky colour of the open-air squares
    pub sky: i32,
    /// `DesaturationVal` of `screen.frag`
    pub desaturation: f32,
    /// what `LightingJNI.checkLights` reads to switch room lights and lamps on
    pub power: LightPower,
}

/// `IsoWorld.isHydroPowerOn()` (`SandboxOptions.doesPowerGridExist()` at the load of the world): the world age in days since
/// the beginning (`GameTime.getWorldAgeDaysSinceBegin`: the hours since the start plus 30 days per month of TimeSinceApo
/// above 1) is not past ElecShutModifier. A sandbox without those options counts as the defaults (TimeSinceApo 1, 14 days).
pub fn power_grid_exists(clock: &GameClock, sandbox: &SandboxOptions) -> bool {
    let mut hours = clock.nights_survived as f32 * 24.0;
    if clock.time >= 7.0 {
        hours += clock.time - 7.0;
    } else {
        hours += clock.time + 17.0;
    }
    let since_apo = sandbox.get_int("TimeSinceApo").unwrap_or(1);
    let elec_shut = sandbox.get_int("ElecShutModifier").unwrap_or(14);
    let days = f64::from(hours) / 24.0 + f64::from((since_apo - 1) * 30);
    days <= f64::from(elec_shut)
}

/// `RenderSettings.update` for player 0 over the live climate, then `GameTime.getSkyLightLevel`. `night_darkness` is
/// `SandboxOptions.nightDarkness` (default 3). `lightning`: the flash of a strike. PLACEHOLDER: the night-vision
/// trait and goggles, last stand and flares are not read.
pub fn climate_light(
    climate: &LiveClimate,
    night_darkness: i32,
    power_grid: bool,
    lightning: Option<&PlayerLightning>,
) -> ClimateLight {
    let m = &climate.manager;
    let f = |id| m.get_climate_float(id).get_final_value();
    let mut input = RenderSettingsInput {
        global_light_exterior: m.get_climate_color(COLOR_GLOBAL_LIGHT).final_value.exterior,
        ambient: f(FLOAT_AMBIENT),
        night_strength: f(FLOAT_NIGHT_STRENGTH),
        desaturation: f(FLOAT_DESATURATION),
        day_light_strength: f(FLOAT_DAYLIGHT_STRENGTH),
        view_distance: f(FLOAT_VIEW_DISTANCE),
        fog_intensity: f(FLOAT_FOG_INTENSITY),
        night_darkness,
        moon_float: m.moon.get_moon_float(),
        night_vision_trait: false,
        night_vision_goggles: false,
        last_stand: false,
    };
    if let Some(l) = lightning {
        l.apply(&mut input);
    }
    let settings = update_render_settings(&input);
    ClimateLight {
        sky: sky_light_level(&settings),
        desaturation: settings.desaturation,
        // GameTime.getNight() is ClimateManager.getNightStrength()
        power: LightPower {
            hydro: power_grid,
            night: f(FLOAT_NIGHT_STRENGTH),
            // the options' defaults; the window sets the save's
            generators: GeneratorRange {
                radius: 20,
                vertical: 3,
            },
            exterior_generators: true,
        },
    }
}

/// `Color.getRedChannelFromABGR` and friends: `byte * 0.003921569F`.
const BYTE_TO_FLOAT: f32 = 0.003921569;

/// Opaque white: what a sprite gets when nothing lights it (`--no-light`, or a square the library did not report).
pub const WHITE: [u32; 4] = [0xFFFF_FFFF; 4];

fn channel(abgr: u32, shift: u32) -> f32 {
    ((abgr >> shift) & 0xFF) as f32 * BYTE_TO_FLOAT
}

/// `Color.colorToABGR(float, float, float, float)`
fn to_abgr(r: f32, g: f32, b: f32, a: f32) -> u32 {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u32 & 0xFF;
    byte(a) << 24 | byte(b) << 16 | byte(g) << 8 | byte(r)
}

/// `Color.lerpABGR`
fn lerp_abgr(a: u32, b: u32, t: f32) -> u32 {
    let mix = |shift| channel(a, shift) * (1.0 - t) + channel(b, shift) * t;
    to_abgr(mix(0), mix(8), mix(16), mix(24))
}

/// `Color.blendBGR(value, target)`: the target replaces the value in proportion to the target's alpha; the value's alpha stays.
fn blend_bgr(value: u32, target: u32) -> u32 {
    let ta = channel(target, 24);
    let mix = |shift| channel(value, shift) * (1.0 - ta) + channel(target, shift) * ta;
    to_abgr(mix(0), mix(8), mix(16), channel(value, 24))
}

/// `FloorShaperDeDiamond.accept` over a white quad: the corner colours rotated half a step.
fn floor_rotated(v: &[u32; 8]) -> [u32; 4] {
    let (c0, c1, c2, c3) = (v[0], v[1], v[2], v[3]);
    [
        blend_bgr(WHITE[0], lerp_abgr(c0, c3, 0.5)),
        blend_bgr(WHITE[1], lerp_abgr(c1, c0, 0.5)),
        blend_bgr(WHITE[2], lerp_abgr(c2, c1, 0.5)),
        blend_bgr(WHITE[3], lerp_abgr(c3, c2, 0.5)),
    ]
}

/// `FloorShaper.accept` (attached sprites of a floor): the corner colours as they are.
fn floor_direct(v: &[u32; 8]) -> [u32; 4] {
    [
        blend_bgr(WHITE[0], v[0]),
        blend_bgr(WHITE[1], v[1]),
        blend_bgr(WHITE[2], v[2]),
        blend_bgr(WHITE[3], v[3]),
    ]
}

/// The `1.045 / 0.955` edge adjustment of `DoWallLightingN/W`: `value` scaled by 1.045 when it is not darker than `other`
/// (per channel), 0.955 otherwise, clamped; alpha 1.
fn wall_edge(value: u32, other: u32) -> u32 {
    let adjust = |shift| {
        let (v, o) = (channel(value, shift), channel(other, shift));
        (v * if v >= o { 1.045f32 } else { 0.955f32 }).clamp(0.0, 1.0)
    };
    to_abgr(adjust(0), adjust(8), adjust(16), 1.0)
}

/// `WallShaper.accept` over a white quad.
fn wall_blend(col: [u32; 4]) -> [u32; 4] {
    [
        blend_bgr(WHITE[0], col[0]),
        blend_bgr(WHITE[1], col[1]),
        blend_bgr(WHITE[2], col[2]),
        blend_bgr(WHITE[3], col[3]),
    ]
}

/// `IsoGridSquare.DoWallLightingN`: `WallShaperWhole.col = [colu2, coll2, coll, colu]`.
fn wall_n(v: &[u32; 8]) -> [u32; 4] {
    let colu = wall_edge(v[0], v[4]);
    let coll = v[1];
    let colu2 = v[4];
    let coll2 = wall_edge(v[5], v[1]);
    wall_blend([colu2, coll2, coll, colu])
}

/// `IsoGridSquare.DoWallLightingW` (also `isWallSE`): `WallShaperWhole.col = [coll2, colu2, colu, coll]`.
fn wall_w(v: &[u32; 8]) -> [u32; 4] {
    let colu = wall_edge(v[0], v[4]);
    let coll = v[3];
    let colu2 = v[4];
    let coll2 = wall_edge(v[7], v[3]);
    wall_blend([coll2, colu2, colu, coll])
}

/// `IsoGridSquare.DoWallLightingNW`, as one quad: the west half takes `[coll2, colu2, colu, coll]` and the north half
/// `[colu2, colr2, colr, colu]`; a single quad has no middle column, so it gets the four outer corners (PLACEHOLDER).
fn wall_nw(v: &[u32; 8]) -> [u32; 4] {
    let (colr, coll, colr2, coll2) = (v[1], v[3], v[5], v[7]);
    wall_blend([coll2, colr2, colr, coll])
}

/// `IsoObject.prepareToRender` + `IsoSprite.render`: the square's `lightInfo` for the whole sprite.
fn flat(l: &SquareLight) -> [u32; 4] {
    let c = to_abgr(l.light_info[0], l.light_info[1], l.light_info[2], 1.0);
    [c; 4]
}

/// The four quad colours of one drawn sprite at `square` (x, y, level). `layer` and `kind` come from the scene's render info,
/// `sprite_index` is 0 for the object's main sprite and above for overlays and attached sprites.
pub fn tile_colours(
    map: Option<&LightMap>,
    square: (i32, i32, i32),
    kind: SpriteDepthKind,
    layer: StaticRenderLayer,
    sprite_index: u8,
) -> [u32; 4] {
    let Some(l) = map.and_then(|m| m.get(&square)) else {
        return WHITE;
    };
    use SpriteDepthKind::*;
    if layer == StaticRenderLayer::Floor {
        return if sprite_index == 0 {
            floor_rotated(&l.verts)
        } else {
            floor_direct(&l.verts)
        };
    }
    // an attached sprite of a wall takes the wall's colours in the original (`texdModifier`); the scene gives its own kind
    // (PLACEHOLDER: it falls to the flat colour below)
    match kind {
        WallN | NDoorFrame => wall_n(&l.verts),
        WallW | WallSE | WDoorFrame => wall_w(&l.verts),
        WallNW => wall_nw(&l.verts),
        _ => flat(l),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn abgr(r: u32, g: u32, b: u32) -> u32 {
        0xFF00_0000 | b << 16 | g << 8 | r
    }

    fn light(verts: [u32; 8], info: [f32; 3]) -> LightMap {
        let mut m = LightMap::new();
        m.insert(
            (10, 20, 0),
            SquareLight {
                vis: 7,
                light_info: info,
                dark_multi: 0.0,
                target_dark_multi: 0.0,
                light_level: 0,
                verts,
                lights_count: 0,
                lights: Default::default(),
            },
        );
        m
    }

    #[test]
    fn no_map_or_unknown_square_is_unlit() {
        assert_eq!(
            tile_colours(
                None,
                (1, 2, 0),
                SpriteDepthKind::Floor,
                StaticRenderLayer::Floor,
                0
            ),
            WHITE
        );
        let m = light([abgr(9, 9, 9); 8], [0.5; 3]);
        assert_eq!(
            tile_colours(
                Some(&m),
                (0, 0, 0),
                SpriteDepthKind::Default,
                StaticRenderLayer::MinusFloor,
                0
            ),
            WHITE
        );
    }

    #[test]
    fn floor_quad_corners_are_midpoints_of_the_diamond_corners() {
        // red channels of the four diamond corners: 200, 100, 50, 101. Rotated by half a step the quad corners are
        // (200+101)/2 = 150.5, (100+200)/2 = 150, (50+100)/2 = 75, (101+50)/2 = 75.5 (the original truncates float products,
        // so a value may land one byte below)
        let m = light(
            [
                abgr(200, 0, 0),
                abgr(100, 0, 0),
                abgr(50, 0, 0),
                abgr(101, 0, 0),
                0,
                0,
                0,
                0,
            ],
            [0.0; 3],
        );
        let c = tile_colours(
            Some(&m),
            (10, 20, 0),
            SpriteDepthKind::Floor,
            StaticRenderLayer::Floor,
            0,
        );
        let red = |v: u32| (v & 0xFF) as i32;
        for (got, want) in [red(c[0]), red(c[1]), red(c[2]), red(c[3])]
            .into_iter()
            .zip([150, 150, 75, 75])
        {
            assert!((got - want).abs() <= 1, "{got} vs {want}");
        }
        // every colour is opaque
        assert!(c.iter().all(|v| v >> 24 == 0xFF));
    }

    #[test]
    fn attached_floor_sprites_take_the_corners_unrotated() {
        let m = light(
            [
                abgr(200, 0, 0),
                abgr(100, 0, 0),
                abgr(50, 0, 0),
                abgr(101, 0, 0),
                0,
                0,
                0,
                0,
            ],
            [0.0; 3],
        );
        let c = tile_colours(
            Some(&m),
            (10, 20, 0),
            SpriteDepthKind::Floor,
            StaticRenderLayer::Floor,
            1,
        );
        let red = |v: u32| (v & 0xFF) as i32;
        for (got, want) in [red(c[0]), red(c[1]), red(c[2]), red(c[3])]
            .into_iter()
            .zip([200, 100, 50, 101])
        {
            assert!((got - want).abs() <= 1, "{got} vs {want}");
        }
    }

    #[test]
    fn north_wall_brightens_the_lit_edge_and_darkens_the_shadowed_one() {
        // vertex lights: 0 = 128 (base, upper), 4 = 64, 1 = 100, 5 = 200 (all grey)
        let mut v = [abgr(0, 0, 0); 8];
        v[0] = abgr(128, 128, 128);
        v[4] = abgr(64, 64, 64);
        v[1] = abgr(100, 100, 100);
        v[5] = abgr(200, 200, 200);
        let m = light(v, [0.0; 3]);
        let c = tile_colours(
            Some(&m),
            (10, 20, 0),
            SpriteDepthKind::WallN,
            StaticRenderLayer::MinusFloor,
            0,
        );
        let red = |x: u32| (x & 0xFF) as i32;
        // col = [colu2 = 64, coll2 = 200 * 1.045 = 209, coll = 100, colu = 128 * 1.045 = 133]; byte -> float -> byte loses
        // at most one unit to truncation
        let near = |got: i32, want: i32| (got - want).abs() <= 1;
        assert!(near(red(c[0]), 64), "{}", red(c[0]));
        assert!(near(red(c[1]), 209), "{}", red(c[1]));
        assert!(near(red(c[2]), 100), "{}", red(c[2]));
        assert!(near(red(c[3]), 133), "{}", red(c[3]));
    }

    #[test]
    fn west_wall_orders_the_colours_differently_from_the_north_wall() {
        let mut v = [abgr(0, 0, 0); 8];
        v[0] = abgr(128, 128, 128);
        v[4] = abgr(128, 128, 128);
        v[3] = abgr(10, 10, 10);
        v[7] = abgr(250, 250, 250);
        let m = light(v, [0.0; 3]);
        let c = tile_colours(
            Some(&m),
            (10, 20, 0),
            SpriteDepthKind::WallW,
            StaticRenderLayer::MinusFloor,
            0,
        );
        let red = |x: u32| (x & 0xFF) as i32;
        // col = [coll2 = 250 * 1.045 clamped to 255, colu2 = 128, colu = 128 * 1.045 = 133, coll = 10]
        assert!((red(c[0]) - 255).abs() <= 1, "{}", red(c[0]));
        assert!((red(c[1]) - 128).abs() <= 1);
        assert!((red(c[2]) - 133).abs() <= 1);
        assert!((red(c[3]) - 10).abs() <= 1);
    }

    #[test]
    fn other_objects_get_one_flat_light_info_colour() {
        let m = light([abgr(1, 2, 3); 8], [0.5, 0.25, 1.0]);
        let c = tile_colours(
            Some(&m),
            (10, 20, 0),
            SpriteDepthKind::Default,
            StaticRenderLayer::MinusFloor,
            0,
        );
        // colorToABGR: (int)(0.5 * 255) = 127, (int)(0.25 * 255) = 63, 255
        assert_eq!(c, [abgr(127, 63, 255); 4]);
    }
}

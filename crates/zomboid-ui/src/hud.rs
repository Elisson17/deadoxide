//! Project Zomboid-style 2D HUD layout builder producing instanced screen-space quads, glyphs,
//! and real PZ UI texture sprites.
//!
//! Pure CPU layout (no GPU dependency) so it can be unit-tested headlessly and consumed by
//! [`crate::renderer::UiRenderer`].
use crate::assets::UiAssets;
use crate::font::{glyph_uv, measure_text, CELL_H, CELL_W, GLYPH_ADVANCE};
use crate::UiState;
use zomboid_game::{ContainerSnapshot, GameSnapshot, MoodleSnapshot};

/// Screen-space axis-aligned rectangle shared between HUD layout and click hit-testing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl UiRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// Returns `true` if `(px, py)` lies inside this rectangle.
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    /// Center `(cx, cy)` of this rectangle (useful for tests & click simulation).
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
}

/// Shared layout constants used by both `hud` and `input`.
pub const LEFT_RAIL_X: f32 = 14.0;
pub const LEFT_RAIL_Y: f32 = 14.0;
pub const LEFT_RAIL_BTN_SIZE: f32 = 38.0;
pub const LEFT_RAIL_GAP: f32 = 8.0;

pub const WATCH_W: f32 = 168.0;
pub const WATCH_H: f32 = 68.0;
pub const WATCH_MARGIN: f32 = 14.0;

pub const PANEL_X: f32 = 62.0;
pub const PANEL_TOP_Y: f32 = 14.0;
pub const INV_PANEL_W: f32 = 316.0;
pub const PANEL_HEADER_H: f32 = 26.0;
pub const INV_ROW_H: f32 = 22.0;
pub const INV_MAX_ROWS: usize = 10;

/// Left-rail Health toggle button rectangle.
pub fn health_button_rect() -> UiRect {
    UiRect::new(
        LEFT_RAIL_X,
        LEFT_RAIL_Y,
        LEFT_RAIL_BTN_SIZE,
        LEFT_RAIL_BTN_SIZE,
    )
}

/// Left-rail Inventory toggle button rectangle.
pub fn inventory_button_rect() -> UiRect {
    UiRect::new(
        LEFT_RAIL_X,
        LEFT_RAIL_Y + LEFT_RAIL_BTN_SIZE + LEFT_RAIL_GAP,
        LEFT_RAIL_BTN_SIZE,
        LEFT_RAIL_BTN_SIZE,
    )
}

/// Top-right digital watch speed control strip rectangle.
pub fn watch_speed_rect(vw: f32) -> UiRect {
    let x = vw - WATCH_W - WATCH_MARGIN;
    let y = WATCH_MARGIN;
    UiRect::new(x + 6.0, y + 45.0, WATCH_W - 12.0, 17.0)
}

/// Clickable rectangle for inventory item row `row` (`0..INV_MAX_ROWS`).
pub fn inventory_item_rect(row: usize) -> UiRect {
    let ry = PANEL_TOP_Y + PANEL_HEADER_H + 6.0 + row as f32 * INV_ROW_H;
    UiRect::new(PANEL_X + 4.0, ry - 1.0, INV_PANEL_W - 8.0, INV_ROW_H)
}

/// X coordinate of the nearby Loot container panel (positioned beside the Inventory panel).
pub fn loot_panel_x() -> f32 {
    PANEL_X + INV_PANEL_W + 10.0
}

/// Clickable rectangle for loot container item row `row` (`0..INV_MAX_ROWS`).
pub fn loot_item_rect(row: usize) -> UiRect {
    let ry = PANEL_TOP_Y + PANEL_HEADER_H + 6.0 + row as f32 * INV_ROW_H;
    UiRect::new(loot_panel_x() + 4.0, ry - 1.0, INV_PANEL_W - 8.0, INV_ROW_H)
}

/// Pause / main menu overlay button rectangles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PauseMenuLayout {
    pub modal: UiRect,
    pub resume: UiRect,
    pub save: UiRect,
    pub quit: UiRect,
}

/// Compute centered pause menu modal and button rectangles for viewport `(vw, vh)`.
pub fn pause_menu_layout(vw: f32, vh: f32) -> PauseMenuLayout {
    let mw = 240.0;
    let mh = 184.0;
    let mx = (vw - mw) * 0.5;
    let my = (vh - mh) * 0.5;
    let bw = 184.0;
    let bh = 32.0;
    let bx = mx + (mw - bw) * 0.5;
    let by0 = my + 48.0;
    let gap = 10.0;
    PauseMenuLayout {
        modal: UiRect::new(mx, my, mw, mh),
        resume: UiRect::new(bx, by0, bw, bh),
        save: UiRect::new(bx, by0 + (bh + gap), bw, bh),
        quit: UiRect::new(bx, by0 + 2.0 * (bh + gap), bw, bh),
    }
}

/// One instanced 2D UI primitive (solid/rounded rect, border ring, font glyph, or RGBA sprite).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct UiQuad {
    /// Screen-space rectangle in pixels: `[x, y, w, h]` (top-left origin).
    pub rect: [f32; 4],
    /// Normalized atlas UV rectangle: `[u0, v0, u1, v1]` (used when `params[0] > 0.5`).
    pub uv: [f32; 4],
    /// Straight RGBA color / tint in `0.0..=1.0`.
    pub color: [f32; 4],
    /// `[mode (0=rect, 1=5x7 glyph, 2=RGBA sprite, 3=BMFont glyph), corner_radius_px, border_width_px, 0.0]`.
    pub params: [f32; 4],
}

/// CPU-generated draw list for one HUD frame.
#[derive(Clone, Debug, Default)]
pub struct HudDrawList {
    /// Instanced quads in back-to-front painter's order.
    pub quads: Vec<UiQuad>,
    /// Logical text strings emitted during layout (useful for diagnostics & unit tests).
    pub texts: Vec<String>,
}

impl HudDrawList {
    /// Push a solid or rounded rectangle.
    pub fn push_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4], radius: f32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        self.quads.push(UiQuad {
            rect: [x, y, w, h],
            uv: [0.0; 4],
            color,
            params: [0.0, radius, 0.0, 0.0],
        });
    }

    /// Push a hollow border ring (rounded rectangle or circle outline).
    #[allow(clippy::too_many_arguments)]
    pub fn push_border(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
        radius: f32,
        thickness: f32,
    ) {
        if w <= 0.0 || h <= 0.0 || thickness <= 0.0 {
            return;
        }
        self.quads.push(UiQuad {
            rect: [x, y, w, h],
            uv: [0.0; 4],
            color,
            params: [0.0, radius, thickness, 0.0],
        });
    }

    /// Push an RGBA texture sprite from the packed UI atlas (mode `2.0`).
    pub fn push_sprite(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], tint: [f32; 4]) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        self.quads.push(UiQuad {
            rect: [x, y, w, h],
            uv,
            color: tint,
            params: [2.0, 0.0, 0.0, 0.0],
        });
    }

    /// Push a single-line bitmap text string at `(x, y)` using the embedded 5x7 font.
    pub fn push_text(&mut self, x: f32, y: f32, text: &str, scale: f32, color: [f32; 4]) {
        if text.is_empty() || scale <= 0.0 {
            return;
        }
        self.texts.push(text.to_string());
        let mut cursor_x = x;
        let gw = CELL_W as f32 * scale;
        let gh = CELL_H as f32 * scale;
        let step = GLYPH_ADVANCE * scale;
        for ch in text.chars() {
            if ch != ' ' {
                self.quads.push(UiQuad {
                    rect: [cursor_x, y, gw, gh],
                    uv: glyph_uv(ch),
                    color,
                    params: [1.0, 0.0, 0.0, 0.0],
                });
            }
            cursor_x += step;
        }
    }

    /// Push a single-line text string using BMFont when loaded in `assets`, falling back cleanly
    /// to the embedded 5x7 bitmap font.
    pub fn push_text_styled(
        &mut self,
        x: f32,
        y: f32,
        text: &str,
        scale: f32,
        color: [f32; 4],
        assets: Option<&UiAssets>,
    ) {
        if text.is_empty() || scale <= 0.0 {
            return;
        }
        if let Some(a) = assets {
            if let Some(font) = a.bmfont.as_ref() {
                self.texts.push(text.to_string());
                let s = font.scale_for_hud(scale);
                let mut cursor_x = x;
                // Offset upward slightly so BMFont ascenders align with legacy 5x7 top-left y.
                let baseline_y = y - (font.line_height as f32 * 0.18 * s);
                for ch in text.chars() {
                    if let Some(g) = font.glyph(ch) {
                        if g.width > 0 && g.height > 0 && ch != ' ' {
                            if let Some(uv) = a.bmfont_glyph_uv(g) {
                                self.quads.push(UiQuad {
                                    rect: [
                                        cursor_x + g.xoffset as f32 * s,
                                        baseline_y + g.yoffset as f32 * s,
                                        g.width as f32 * s,
                                        g.height as f32 * s,
                                    ],
                                    uv,
                                    color,
                                    params: [3.0, 0.0, 0.0, 0.0],
                                });
                            }
                        }
                        cursor_x += g.xadvance as f32 * s;
                    } else {
                        cursor_x += (font.line_height as f32 * 0.35) * s;
                    }
                }
                return;
            }
        }
        self.push_text(x, y, text, scale, color);
    }

    /// Push a centered single-line text string inside `[x..x+w]` (embedded 5x7 font).
    pub fn push_text_centered(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        text: &str,
        scale: f32,
        color: [f32; 4],
    ) {
        let tw = measure_text(text, scale);
        self.push_text(x + ((w - tw) * 0.5).max(0.0), y, text, scale, color);
    }

    /// Push a centered single-line text string using BMFont if available.
    #[allow(clippy::too_many_arguments)]
    pub fn push_text_centered_styled(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        text: &str,
        scale: f32,
        color: [f32; 4],
        assets: Option<&UiAssets>,
    ) {
        let tw = measure_text_styled(text, scale, assets);
        self.push_text_styled(x + ((w - tw) * 0.5).max(0.0), y, text, scale, color, assets);
    }

    /// Push a right-aligned single-line text string ending at `right_x` (embedded 5x7 font).
    pub fn push_text_right(
        &mut self,
        right_x: f32,
        y: f32,
        text: &str,
        scale: f32,
        color: [f32; 4],
    ) {
        let tw = measure_text(text, scale);
        self.push_text(right_x - tw, y, text, scale, color);
    }

    /// Push a right-aligned single-line text string using BMFont if available.
    pub fn push_text_right_styled(
        &mut self,
        right_x: f32,
        y: f32,
        text: &str,
        scale: f32,
        color: [f32; 4],
        assets: Option<&UiAssets>,
    ) {
        let tw = measure_text_styled(text, scale, assets);
        self.push_text_styled(right_x - tw, y, text, scale, color, assets);
    }

    /// Count of glyph quads (embedded 5x7 mode `1.0` or BMFont mode `3.0`).
    pub fn glyph_quad_count(&self) -> usize {
        self.quads
            .iter()
            .filter(|q| (q.params[0] >= 0.5 && q.params[0] < 1.5) || q.params[0] >= 2.5)
            .count()
    }

    /// Count of BMFont glyph quads (`params[0] >= 2.5`).
    pub fn bmfont_glyph_quad_count(&self) -> usize {
        self.quads.iter().filter(|q| q.params[0] >= 2.5).count()
    }

    /// Count of RGBA texture sprite quads (`1.5 <= params[0] < 2.5`).
    pub fn sprite_quad_count(&self) -> usize {
        self.quads
            .iter()
            .filter(|q| q.params[0] >= 1.5 && q.params[0] < 2.5)
            .count()
    }

    /// Count of solid/border rectangle quads (`params[0] < 0.5`).
    pub fn rect_quad_count(&self) -> usize {
        self.quads.iter().filter(|q| q.params[0] < 0.5).count()
    }
}

fn measure_text_styled(text: &str, scale: f32, assets: Option<&UiAssets>) -> f32 {
    if let Some(a) = assets {
        if let Some(font) = a.bmfont.as_ref() {
            return font.measure_text(text, scale);
        }
    }
    measure_text(text, scale)
}

// Project Zomboid HUD palette (muted survival charcoal, brushed steel bezel, LED amber/green)
const PANEL_BG: [f32; 4] = [0.07, 0.08, 0.09, 0.86];
const PANEL_HEADER_BG: [f32; 4] = [0.13, 0.14, 0.16, 0.94];
const PANEL_BORDER: [f32; 4] = [0.36, 0.38, 0.40, 0.90];
const TEXT_PRIMARY: [f32; 4] = [0.92, 0.93, 0.90, 1.0];
const TEXT_MUTED: [f32; 4] = [0.64, 0.67, 0.66, 1.0];
const WATCH_BG: [f32; 4] = [0.05, 0.07, 0.06, 0.92];
const WATCH_BEZEL: [f32; 4] = [0.42, 0.44, 0.42, 0.95];
const WATCH_LED: [f32; 4] = [0.58, 0.92, 0.54, 1.0];
const WATCH_AMBER: [f32; 4] = [0.95, 0.78, 0.34, 1.0];
const BAR_TRACK: [f32; 4] = [0.14, 0.15, 0.17, 0.95];

/// Build the complete Project Zomboid-style HUD draw list using the embedded fallback font.
pub fn build_hud(viewport: (u32, u32), snap: &GameSnapshot, state: &UiState) -> HudDrawList {
    build_hud_with_assets(viewport, snap, state, None)
}

/// Build the complete Project Zomboid-style HUD draw list, using real PZ PNG sprites and BMFont
/// when `assets` is `Some(...)`.
pub fn build_hud_with_assets(
    viewport: (u32, u32),
    snap: &GameSnapshot,
    state: &UiState,
    assets: Option<&UiAssets>,
) -> HudDrawList {
    let mut dl = HudDrawList::default();
    let vw = viewport.0.max(320) as f32;
    let vh = viewport.1.max(240) as f32;

    draw_watch_widget(&mut dl, vw, snap, assets);
    draw_moodle_badges(&mut dl, vw, &snap.player.moodles, assets);
    draw_bottom_hotbar(&mut dl, vw, vh, snap, assets);
    draw_left_rail(&mut dl, state, assets);

    let mut panel_y = PANEL_TOP_Y;
    if state.show_inventory {
        let inv_h = draw_container_panel(
            &mut dl,
            PANEL_X,
            panel_y,
            "INVENTORY",
            &snap.player.inventory,
            assets,
        );
        if let Some(loot) = snap.containers.first() {
            let title = if loot.label.is_empty() {
                "LOOT".to_string()
            } else {
                loot.label.to_ascii_uppercase()
            };
            draw_container_panel(&mut dl, loot_panel_x(), panel_y, &title, loot, assets);
        }
        panel_y += inv_h + 10.0;
    }
    if state.show_health {
        let health_y = if state.show_inventory {
            panel_y
        } else {
            panel_y.max(256.0)
        };
        draw_health_panel(&mut dl, PANEL_X, health_y, snap, assets);
    }

    if state.show_minimap {
        draw_minimap(&mut dl, vw, vh, snap, state, assets);
    }

    if snap.player.dead {
        draw_dead_banner(&mut dl, vw, vh, assets);
    }

    if state.show_main_menu {
        draw_pause_menu(&mut dl, vw, vh, assets);
    }

    dl
}

/// Format speed indicator string (`||`, `>`, `>>`, `>>>`).
pub fn speed_indicator(paused: bool, speed: u8) -> &'static str {
    if paused || speed == 0 {
        "||"
    } else if speed == 1 {
        ">"
    } else if speed == 2 {
        ">>"
    } else {
        ">>>"
    }
}

fn draw_watch_widget(
    dl: &mut HudDrawList,
    vw: f32,
    snap: &GameSnapshot,
    assets: Option<&UiAssets>,
) {
    let w = WATCH_W;
    let h = WATCH_H;
    let x = vw - w - WATCH_MARGIN;
    let y = WATCH_MARGIN;

    // Outer watch case + metallic bezel
    dl.push_rect(x, y, w, h, WATCH_BG, 6.0);
    dl.push_border(x, y, w, h, WATCH_BEZEL, 6.0, 2.0);
    // Inner LCD inset
    dl.push_rect(
        x + 6.0,
        y + 6.0,
        w - 12.0,
        34.0,
        [0.09, 0.13, 0.10, 0.95],
        3.0,
    );

    let tod = snap.time.time_of_day.rem_euclid(24.0);
    let hour = tod.floor() as i32;
    let minute = ((tod - hour as f32) * 60.0).floor() as i32;
    let time_str = format!("{hour:02}:{minute:02}");
    let date_str = format!("{:02}/{:02}", snap.time.day.max(1), snap.time.month.max(1));
    let temp_str = format!("{:.1}°C", snap.climate.temperature_c);
    let spd_str = speed_indicator(snap.paused, snap.speed);

    // Big digital clock: use real PZ ClockDigitsLarge0..9.png + ClockDivideLarge.png when loaded
    let drew_clock_sprites = if let Some(a) = assets {
        let h1 = ((hour / 10).rem_euclid(10)) as u8;
        let h2 = (hour.rem_euclid(10)) as u8;
        let m1 = ((minute / 10).rem_euclid(10)) as u8;
        let m2 = (minute.rem_euclid(10)) as u8;
        if let (Some(d0), Some(d1), Some(col), Some(d2), Some(d3)) = (
            a.clock_digit(h1),
            a.clock_digit(h2),
            a.clock_colon(),
            a.clock_digit(m1),
            a.clock_digit(m2),
        ) {
            dl.texts.push(time_str.clone());
            let digit_h = 24.0;
            let digit_w = 13.0;
            let colon_w = 7.0;
            let dy = y + 11.0;
            let mut cx = x + 12.0;
            dl.push_sprite(cx, dy, digit_w, digit_h, d0.uv, WATCH_LED);
            cx += digit_w + 2.0;
            dl.push_sprite(cx, dy, digit_w, digit_h, d1.uv, WATCH_LED);
            cx += digit_w + 2.0;
            dl.push_sprite(cx, dy, colon_w, digit_h, col.uv, WATCH_LED);
            cx += colon_w + 2.0;
            dl.push_sprite(cx, dy, digit_w, digit_h, d2.uv, WATCH_LED);
            cx += digit_w + 2.0;
            dl.push_sprite(cx, dy, digit_w, digit_h, d3.uv, WATCH_LED);
            true
        } else {
            false
        }
    } else {
        false
    };

    if !drew_clock_sprites {
        dl.push_text_styled(x + 12.0, y + 11.0, &time_str, 3.0, WATCH_LED, assets);
    }

    // Date & temp stacked on right inside LCD
    dl.push_text_right_styled(x + w - 12.0, y + 10.0, &date_str, 1.5, WATCH_LED, assets);
    dl.push_text_right_styled(x + w - 12.0, y + 25.0, &temp_str, 1.5, WATCH_AMBER, assets);

    // Bottom speed control strip
    let strip = watch_speed_rect(vw);
    dl.push_rect(strip.x, strip.y, strip.w, strip.h, PANEL_HEADER_BG, 3.0);
    let spd_color = if snap.paused {
        [0.95, 0.38, 0.34, 1.0]
    } else if snap.speed >= 2 {
        WATCH_AMBER
    } else {
        WATCH_LED
    };
    dl.push_text_styled(x + 12.0, strip.y + 3.0, "SPD", 1.5, TEXT_MUTED, assets);

    // Optional real speed control icon next to speed text
    if let Some(a) = assets {
        let icon_key = if snap.paused || snap.speed == 0 {
            "speed_pause"
        } else if snap.speed == 1 {
            "speed_play"
        } else if snap.speed == 2 {
            "speed_ff1"
        } else {
            "speed_ff2"
        };
        if let Some(sp) = a.sprite(icon_key) {
            dl.push_sprite(x + 52.0, strip.y + 2.0, 13.0, 13.0, sp.uv, [1.0; 4]);
        }
    }

    dl.push_text_right_styled(x + w - 12.0, strip.y + 3.0, spd_str, 1.5, spd_color, assets);
}

fn moodle_level_color(level: i32) -> [f32; 4] {
    match level.clamp(1, 4) {
        1 => [0.85, 0.78, 0.34, 1.0], // Mild yellow-tan
        2 => [0.92, 0.56, 0.22, 1.0], // Moderate orange
        3 => [0.90, 0.32, 0.18, 1.0], // Severe orange-red
        _ => [0.92, 0.14, 0.16, 1.0], // Critical crimson
    }
}

fn moodle_code_and_fill(id: &str) -> (&'static str, [f32; 4]) {
    match id {
        "Hungry" => ("HNG", [0.46, 0.32, 0.14, 0.92]),
        "Thirst" => ("THR", [0.16, 0.34, 0.52, 0.92]),
        "Endurance" => ("END", [0.24, 0.36, 0.44, 0.92]),
        "Panic" => ("PNC", [0.44, 0.16, 0.24, 0.92]),
        "Bleeding" => ("BLD", [0.55, 0.12, 0.12, 0.92]),
        "Tired" | "Fatigue" => ("TRD", [0.28, 0.26, 0.42, 0.92]),
        "Pain" => ("PAN", [0.50, 0.20, 0.16, 0.92]),
        _ => ("MDL", [0.24, 0.26, 0.28, 0.92]),
    }
}

fn draw_moodle_badges(
    dl: &mut HudDrawList,
    vw: f32,
    moodles: &[MoodleSnapshot],
    assets: Option<&UiAssets>,
) {
    let badge_size = 44.0;
    let x = vw - badge_size - 16.0;
    let mut y = 94.0;

    for m in moodles {
        let lvl = m.level.clamp(1, 4);
        let border_col = moodle_level_color(lvl);
        let (code, fill_col) = moodle_code_and_fill(&m.id);

        let drew_real_moodle = if let Some(a) = assets {
            if let Some(icon) = a.moodle_icon(&m.id) {
                // Background frame: prefer Mood_Bkg_Bad_{1..4}, else _Moodles_BGsolid + outline
                if let Some(bg_bad) = a.moodle_bg_bad(lvl) {
                    dl.push_sprite(x, y, badge_size, badge_size, bg_bad.uv, [1.0; 4]);
                } else if let Some(bg_solid) = a.moodle_bg_solid() {
                    dl.push_sprite(x, y, badge_size, badge_size, bg_solid.uv, border_col);
                    if let Some(outline) = a.moodle_bg_outline() {
                        dl.push_sprite(x, y, badge_size, badge_size, outline.uv, [1.0; 4]);
                    }
                } else {
                    let radius = badge_size * 0.5;
                    dl.push_rect(x, y, badge_size, badge_size, fill_col, radius);
                    dl.push_border(x, y, badge_size, badge_size, border_col, radius, 3.0);
                }
                // Original 64x64 PZ moodle icon centered inside badge
                let pad = 4.0;
                dl.push_sprite(
                    x + pad,
                    y + pad,
                    badge_size - pad * 2.0,
                    badge_size - pad * 2.0,
                    icon.uv,
                    [1.0; 4],
                );
                true
            } else {
                false
            }
        } else {
            false
        };

        if !drew_real_moodle {
            // Circular badge fill + level-coded thick ring
            let radius = badge_size * 0.5;
            dl.push_rect(x, y, badge_size, badge_size, fill_col, radius);
            dl.push_border(x, y, badge_size, badge_size, border_col, radius, 3.0);

            // Short icon code centered in badge
            dl.push_text_centered_styled(x, y + 11.0, badge_size, code, 1.5, TEXT_PRIMARY, assets);

            // Severity level pips (1..=4) at bottom of badge
            let pip_w = 5.0;
            let pip_gap = 2.0;
            let total_pips_w = 4.0 * pip_w + 3.0 * pip_gap;
            let pip_x0 = x + (badge_size - total_pips_w) * 0.5;
            let pip_y = y + 29.0;
            for i in 0..4 {
                let col = if i < lvl {
                    border_col
                } else {
                    [0.12, 0.13, 0.14, 0.8]
                };
                dl.push_rect(
                    pip_x0 + i as f32 * (pip_w + pip_gap),
                    pip_y,
                    pip_w,
                    4.0,
                    col,
                    1.0,
                );
            }
        }

        // Compact tag to the left of the badge: e.g. "Hungry L2"
        let tag = format!("{} L{}", m.id, lvl);
        let tag_w = measure_text_styled(&tag, 1.25, assets) + 10.0;
        let tag_x = x - tag_w - 6.0;
        let tag_y = y + 13.0;
        dl.push_rect(tag_x, tag_y, tag_w, 18.0, PANEL_BG, 3.0);
        dl.push_border(tag_x, tag_y, tag_w, 18.0, border_col, 3.0, 1.0);
        dl.push_text_styled(tag_x + 5.0, tag_y + 4.0, &tag, 1.25, TEXT_PRIMARY, assets);

        y += badge_size + 8.0;
    }
}

fn health_bar_color(hp_frac: f32) -> [f32; 4] {
    if hp_frac > 0.6 {
        [0.30, 0.78, 0.34, 1.0]
    } else if hp_frac > 0.3 {
        [0.92, 0.72, 0.22, 1.0]
    } else {
        [0.88, 0.22, 0.20, 1.0]
    }
}

fn draw_bottom_hotbar(
    dl: &mut HudDrawList,
    vw: f32,
    vh: f32,
    snap: &GameSnapshot,
    assets: Option<&UiAssets>,
) {
    let bar_w = 340.0;
    let bar_h = 62.0;
    let x = (vw - bar_w) * 0.5;
    let y = vh - bar_h - 14.0;

    dl.push_rect(x, y, bar_w, bar_h, PANEL_BG, 5.0);
    dl.push_border(x, y, bar_w, bar_h, PANEL_BORDER, 5.0, 1.5);

    // Primary equipped weapon slot on left of hotbar
    let slot_x = x + 8.0;
    let slot_y = y + 8.0;
    let slot_w = 136.0;
    let slot_h = 46.0;
    dl.push_rect(
        slot_x,
        slot_y,
        slot_w,
        slot_h,
        [0.11, 0.12, 0.14, 0.95],
        3.0,
    );
    dl.push_border(
        slot_x,
        slot_y,
        slot_w,
        slot_h,
        [0.46, 0.48, 0.50, 0.9],
        3.0,
        1.0,
    );
    dl.push_text_styled(
        slot_x + 6.0,
        slot_y + 5.0,
        "PRIMARY",
        1.25,
        TEXT_MUTED,
        assets,
    );
    let primary_label = snap.player.equipped_primary.as_deref().unwrap_or("Unarmed");
    let primary_trimmed = truncate_label(primary_label, 14);
    dl.push_text_styled(
        slot_x + 6.0,
        slot_y + 22.0,
        &primary_trimmed,
        1.5,
        TEXT_PRIMARY,
        assets,
    );

    // HP & Endurance bars on right of hotbar
    let vitals_x = slot_x + slot_w + 12.0;
    let vitals_w = bar_w - (vitals_x - x) - 10.0;

    let hp_frac = (snap.player.health / 100.0).clamp(0.0, 1.0);
    let end_frac = snap.player.endurance.clamp(0.0, 1.0);

    // HP bar
    let hp_y = y + 10.0;
    let hp_text = format!("HP {:3.0}", snap.player.health.clamp(0.0, 100.0));
    dl.push_text_styled(vitals_x, hp_y, &hp_text, 1.25, TEXT_PRIMARY, assets);
    let track_x = vitals_x + 56.0;
    let track_w = (vitals_w - 56.0).max(40.0);
    dl.push_rect(track_x, hp_y + 1.0, track_w, 12.0, BAR_TRACK, 2.0);
    dl.push_rect(
        track_x + 1.0,
        hp_y + 2.0,
        (track_w - 2.0) * hp_frac,
        10.0,
        health_bar_color(hp_frac),
        2.0,
    );

    // Endurance bar
    let end_y = y + 34.0;
    let end_text = format!("END {:3.0}%", end_frac * 100.0);
    dl.push_text_styled(vitals_x, end_y, &end_text, 1.25, TEXT_PRIMARY, assets);
    dl.push_rect(track_x, end_y + 1.0, track_w, 12.0, BAR_TRACK, 2.0);
    dl.push_rect(
        track_x + 1.0,
        end_y + 2.0,
        (track_w - 2.0) * end_frac,
        10.0,
        [0.28, 0.66, 0.88, 1.0],
        2.0,
    );
}

fn draw_left_rail(dl: &mut HudDrawList, state: &UiState, assets: Option<&UiAssets>) {
    // Health (Heart) icon button
    let hr = health_button_rect();
    let h_bg = if state.show_health {
        [0.34, 0.14, 0.16, 0.94]
    } else {
        PANEL_BG
    };
    let h_border = if state.show_health {
        [0.92, 0.34, 0.34, 1.0]
    } else {
        PANEL_BORDER
    };
    dl.push_rect(hr.x, hr.y, hr.w, hr.h, h_bg, 5.0);
    dl.push_border(hr.x, hr.y, hr.w, hr.h, h_border, 5.0, 1.5);

    let heart_key = if state.show_health {
        "rail_heart_on"
    } else {
        "rail_heart_off"
    };
    if let Some(sp) = assets.and_then(|a| a.sprite(heart_key)) {
        dl.push_sprite(
            hr.x + 4.0,
            hr.y + 4.0,
            hr.w - 8.0,
            hr.h - 8.0,
            sp.uv,
            [1.0; 4],
        );
    } else {
        dl.push_rect(
            hr.x + 15.0,
            hr.y + 7.0,
            8.0,
            16.0,
            [0.88, 0.24, 0.24, 1.0],
            1.0,
        );
        dl.push_rect(
            hr.x + 11.0,
            hr.y + 11.0,
            16.0,
            8.0,
            [0.88, 0.24, 0.24, 1.0],
            1.0,
        );
        dl.push_text_centered_styled(hr.x, hr.y + 25.0, hr.w, "HP", 1.25, TEXT_PRIMARY, assets);
    }

    // Inventory (Box) icon button
    let ir = inventory_button_rect();
    let i_bg = if state.show_inventory {
        [0.24, 0.22, 0.14, 0.94]
    } else {
        PANEL_BG
    };
    let i_border = if state.show_inventory {
        WATCH_AMBER
    } else {
        PANEL_BORDER
    };
    dl.push_rect(ir.x, ir.y, ir.w, ir.h, i_bg, 5.0);
    dl.push_border(ir.x, ir.y, ir.w, ir.h, i_border, 5.0, 1.5);

    let inv_key = if state.show_inventory {
        "rail_inv_on"
    } else {
        "rail_inv_off"
    };
    if let Some(sp) = assets.and_then(|a| a.sprite(inv_key)) {
        dl.push_sprite(
            ir.x + 4.0,
            ir.y + 4.0,
            ir.w - 8.0,
            ir.h - 8.0,
            sp.uv,
            [1.0; 4],
        );
    } else {
        dl.push_rect(
            ir.x + 11.0,
            ir.y + 7.0,
            16.0,
            14.0,
            [0.68, 0.52, 0.30, 1.0],
            1.0,
        );
        dl.push_border(
            ir.x + 11.0,
            ir.y + 7.0,
            16.0,
            14.0,
            [0.92, 0.78, 0.52, 1.0],
            1.0,
            1.0,
        );
        dl.push_text_centered_styled(ir.x, ir.y + 25.0, ir.w, "INV", 1.25, TEXT_PRIMARY, assets);
    }
}

fn draw_container_panel(
    dl: &mut HudDrawList,
    x: f32,
    y: f32,
    title: &str,
    container: &ContainerSnapshot,
    assets: Option<&UiAssets>,
) -> f32 {
    let w = INV_PANEL_W;
    let header_h = PANEL_HEADER_H;
    let row_h = INV_ROW_H;
    let visible_items = container.items.len().clamp(1, INV_MAX_ROWS);
    let h = header_h + 10.0 + visible_items as f32 * row_h;

    dl.push_rect(x, y, w, h, PANEL_BG, 5.0);
    dl.push_border(x, y, w, h, PANEL_BORDER, 5.0, 1.5);
    dl.push_rect(x + 1.0, y + 1.0, w - 2.0, header_h, PANEL_HEADER_BG, 4.0);

    dl.push_text_styled(x + 10.0, y + 7.0, title, 1.5, TEXT_PRIMARY, assets);
    let weight_str = format!("{:.1}/{:.1}", container.weight, container.capacity);
    let weight_col = if container.weight > container.capacity {
        [0.92, 0.30, 0.26, 1.0]
    } else {
        TEXT_MUTED
    };
    dl.push_text_right_styled(x + w - 10.0, y + 7.0, &weight_str, 1.5, weight_col, assets);

    let mut ry = y + header_h + 6.0;
    if container.items.is_empty() {
        dl.push_text_styled(x + 10.0, ry + 3.0, "(Empty)", 1.5, TEXT_MUTED, assets);
        return h;
    }

    for (idx, item) in container.items.iter().take(INV_MAX_ROWS).enumerate() {
        if idx % 2 == 1 {
            dl.push_rect(
                x + 4.0,
                ry - 1.0,
                w - 8.0,
                row_h - 1.0,
                [0.11, 0.12, 0.14, 0.6],
                2.0,
            );
        }
        let mut label = if item.equipped {
            format!("[E] {}", item.name)
        } else {
            item.name.clone()
        };
        if item.count > 1 {
            label.push_str(&format!(" x{}", item.count));
        }
        let label = truncate_label(&label, 22);
        let name_col = if item.equipped {
            WATCH_AMBER
        } else {
            TEXT_PRIMARY
        };
        dl.push_text_styled(x + 10.0, ry + 4.0, &label, 1.25, name_col, assets);

        // Weight column
        let wt = format!("{:.1}", item.weight);
        dl.push_text_right_styled(x + w - 64.0, ry + 4.0, &wt, 1.25, TEXT_MUTED, assets);

        // Condition column / mini bar
        let cond_frac = if item.condition_max > 0 {
            (item.condition as f32 / item.condition_max as f32).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let cond_x = x + w - 54.0;
        dl.push_rect(cond_x, ry + 5.0, 44.0, 8.0, BAR_TRACK, 2.0);
        dl.push_rect(
            cond_x + 1.0,
            ry + 6.0,
            42.0 * cond_frac,
            6.0,
            health_bar_color(cond_frac),
            1.0,
        );

        ry += row_h;
    }

    h
}

fn draw_health_panel(
    dl: &mut HudDrawList,
    x: f32,
    y: f32,
    snap: &GameSnapshot,
    assets: Option<&UiAssets>,
) -> f32 {
    let p = &snap.player;
    let w = 264.0;
    let h = 148.0;
    let header_h = PANEL_HEADER_H;

    dl.push_rect(x, y, w, h, PANEL_BG, 5.0);
    dl.push_border(x, y, w, h, PANEL_BORDER, 5.0, 1.5);
    dl.push_rect(x + 1.0, y + 1.0, w - 2.0, header_h, PANEL_HEADER_BG, 4.0);

    dl.push_text_styled(x + 10.0, y + 7.0, "HEALTH", 1.5, TEXT_PRIMARY, assets);

    let status = if p.dead || p.health <= 0.0 {
        "Deceased"
    } else if p.health < 35.0 {
        "Critical"
    } else if p.health < 75.0 {
        "Injured"
    } else {
        "Healthy"
    };
    let hp_frac = (p.health / 100.0).clamp(0.0, 1.0);
    dl.push_text_right_styled(
        x + w - 10.0,
        y + 7.0,
        status,
        1.5,
        health_bar_color(hp_frac),
        assets,
    );

    // Overall HP bar
    let row1_y = y + header_h + 10.0;
    let hp_str = format!("HP: {:.0}/100", p.health.clamp(0.0, 100.0));
    dl.push_text_styled(x + 10.0, row1_y, &hp_str, 1.5, TEXT_PRIMARY, assets);
    dl.push_rect(x + 10.0, row1_y + 18.0, w - 20.0, 12.0, BAR_TRACK, 2.0);
    dl.push_rect(
        x + 11.0,
        row1_y + 19.0,
        (w - 22.0) * hp_frac,
        10.0,
        health_bar_color(hp_frac),
        2.0,
    );

    // Body temperature
    let row2_y = row1_y + 38.0;
    let temp_str = format!("Body Temp: {:.1}°C", p.body_temp_c);
    dl.push_text_styled(x + 10.0, row2_y, &temp_str, 1.5, TEXT_PRIMARY, assets);

    // Compact vitals summary
    let row3_y = row2_y + 22.0;
    let needs1 = format!(
        "Hunger {:2.0}%  Thirst {:2.0}%",
        p.hunger.clamp(0.0, 1.0) * 100.0,
        p.thirst.clamp(0.0, 1.0) * 100.0
    );
    dl.push_text_styled(x + 10.0, row3_y, &needs1, 1.25, TEXT_MUTED, assets);

    let row4_y = row3_y + 18.0;
    let needs2 = format!(
        "Panic  {:2.0}%  Fatigue {:2.0}%",
        p.panic.clamp(0.0, 1.0) * 100.0,
        p.fatigue.clamp(0.0, 1.0) * 100.0
    );
    dl.push_text_styled(x + 10.0, row4_y, &needs2, 1.25, TEXT_MUTED, assets);

    h
}

fn draw_dead_banner(dl: &mut HudDrawList, vw: f32, vh: f32, assets: Option<&UiAssets>) {
    let w = 260.0;
    let h = 52.0;
    let x = (vw - w) * 0.5;
    let y = vh * 0.35;
    dl.push_rect(x, y, w, h, [0.16, 0.03, 0.03, 0.90], 6.0);
    dl.push_border(x, y, w, h, [0.90, 0.16, 0.16, 1.0], 6.0, 2.0);
    dl.push_text_centered_styled(
        x,
        y + 15.0,
        w,
        "YOU DIED",
        3.0,
        [0.96, 0.26, 0.24, 1.0],
        assets,
    );
}

fn draw_pause_menu(dl: &mut HudDrawList, vw: f32, vh: f32, assets: Option<&UiAssets>) {
    // Full-screen dim backdrop
    dl.push_rect(0.0, 0.0, vw, vh, [0.0, 0.0, 0.0, 0.55], 0.0);

    let layout = pause_menu_layout(vw, vh);
    let m = layout.modal;
    dl.push_rect(m.x, m.y, m.w, m.h, [0.08, 0.09, 0.11, 0.96], 6.0);
    dl.push_border(m.x, m.y, m.w, m.h, PANEL_BORDER, 6.0, 2.0);
    dl.push_rect(m.x + 1.0, m.y + 1.0, m.w - 2.0, 34.0, PANEL_HEADER_BG, 5.0);
    dl.push_text_centered_styled(m.x, m.y + 10.0, m.w, "PAUSED", 2.0, TEXT_PRIMARY, assets);

    for (rect, label, border) in [
        (layout.resume, "RESUME", WATCH_LED),
        (layout.save, "SAVE", WATCH_AMBER),
        (layout.quit, "QUIT", [0.92, 0.34, 0.34, 1.0]),
    ] {
        dl.push_rect(rect.x, rect.y, rect.w, rect.h, PANEL_HEADER_BG, 4.0);
        dl.push_border(rect.x, rect.y, rect.w, rect.h, border, 4.0, 1.5);
        dl.push_text_centered_styled(
            rect.x,
            rect.y + 10.0,
            rect.w,
            label,
            1.5,
            TEXT_PRIMARY,
            assets,
        );
    }
}

fn draw_minimap(
    dl: &mut HudDrawList,
    vw: f32,
    vh: f32,
    snap: &GameSnapshot,
    state: &UiState,
    assets: Option<&UiAssets>,
) {
    let w = 224.0;
    let h = 216.0;
    let x = vw - w - 14.0;
    let y = vh - h - 14.0;
    let header_h = 22.0;
    let footer_h = 20.0;
    let pad = 6.0;
    let map_x = x + pad;
    let map_y = y + header_h + 2.0;
    let map_w = w - pad * 2.0;
    let map_h = h - header_h - footer_h - 4.0;

    // Outer frame & header
    dl.push_rect(x, y, w, h, PANEL_BG, 6.0);
    dl.push_border(x, y, w, h, PANEL_BORDER, 6.0, 1.5);
    dl.push_rect(x + 1.0, y + 1.0, w - 2.0, header_h, PANEL_HEADER_BG, 5.0);
    dl.push_text_styled(x + 8.0, y + 5.0, "WORLD MAP", 1.5, TEXT_PRIMARY, assets);
    dl.push_text_right_styled(x + w - 8.0, y + 5.0, "N", 1.5, WATCH_AMBER, assets);

    // Parchment-dark map canvas
    dl.push_rect(map_x, map_y, map_w, map_h, [0.11, 0.12, 0.11, 0.96], 3.0);
    dl.push_border(map_x, map_y, map_w, map_h, [0.30, 0.32, 0.28, 0.85], 3.0, 1.0);

    // Subtle 4x4 grid lines
    let grid_col = [0.20, 0.22, 0.20, 0.45];
    for i in 1..4 {
        let gx = map_x + map_w * (i as f32 / 4.0);
        let gy = map_y + map_h * (i as f32 / 4.0);
        dl.push_rect(gx, map_y + 1.0, 1.0, map_h - 2.0, grid_col, 0.0);
        dl.push_rect(map_x + 1.0, gy, map_w - 2.0, 1.0, grid_col, 0.0);
    }

    // World -> minimap projection (radius +/- 90 tiles around player)
    let radius = 90.0f32;
    let px = snap.player.x;
    let py = snap.player.y;
    let scale_x = map_w / (radius * 2.0);
    let scale_y = map_h / (radius * 2.0);
    let map_cx = map_x + map_w * 0.5;
    let map_cy = map_y + map_h * 0.5;

    let project = |wx: f32, wy: f32| -> (f32, f32) {
        (map_cx + (wx - px) * scale_x, map_cy + (wy - py) * scale_y)
    };

    // Draw IsoMetaGrid buildings clipped to map canvas
    for b in &state.minimap.buildings {
        let (x0, y0) = project(b.x as f32, b.y as f32);
        let (x1, y1) = project((b.x + b.w) as f32, (b.y + b.h) as f32);
        let cx0 = x0.max(map_x + 1.0);
        let cy0 = y0.max(map_y + 1.0);
        let cx1 = x1.min(map_x + map_w - 1.0);
        let cy1 = y1.min(map_y + map_h - 1.0);
        let bw = cx1 - cx0;
        let bh = cy1 - cy0;
        if bw >= 1.5 && bh >= 1.5 {
            let fill = if b.visited {
                [0.72, 0.58, 0.34, 0.92]
            } else {
                [0.44, 0.40, 0.36, 0.86]
            };
            dl.push_rect(cx0, cy0, bw, bh, fill, 0.0);
            if bw >= 4.0 && bh >= 4.0 {
                dl.push_border(cx0, cy0, bw, bh, [0.16, 0.15, 0.13, 0.90], 0.0, 1.0);
            }
        }
    }

    // Draw saved vehicles from vehicles.db (cyan markers)
    for &(vx, vy) in &state.minimap.vehicles {
        let (sx, sy) = project(vx, vy);
        if sx >= map_x + 3.0 && sx <= map_x + map_w - 3.0 && sy >= map_y + 3.0 && sy <= map_y + map_h - 3.0 {
            dl.push_rect(sx - 2.5, sy - 2.5, 5.0, 5.0, [0.24, 0.78, 0.98, 1.0], 1.0);
        }
    }

    // Draw live 3D zombies (red dots)
    for &(zx, zy) in &state.minimap.zombies {
        let (sx, sy) = project(zx, zy);
        if sx >= map_x + 2.0 && sx <= map_x + map_w - 2.0 && sy >= map_y + 2.0 && sy <= map_y + map_h - 2.0 {
            dl.push_rect(sx - 2.0, sy - 2.0, 4.0, 4.0, [0.94, 0.24, 0.22, 0.95], 2.0);
        }
    }

    // Draw player marker at center (green dot with white border)
    dl.push_rect(map_cx - 3.5, map_cy - 3.5, 7.0, 7.0, [0.25, 0.92, 0.38, 1.0], 3.5);
    dl.push_border(map_cx - 3.5, map_cy - 3.5, 7.0, 7.0, [1.0, 1.0, 1.0, 0.95], 3.5, 1.2);

    // Footer coordinates & counts
    let footer_y = y + h - footer_h + 4.0;
    let coords = format!("{},{}", px.floor() as i32, py.floor() as i32);
    let counts = format!("B:{} V:{}", state.minimap.buildings.len(), state.minimap.vehicles.len());
    dl.push_text_styled(x + 8.0, footer_y, &coords, 1.3, TEXT_MUTED, assets);
    dl.push_text_right_styled(x + w - 8.0, footer_y, &counts, 1.3, WATCH_LED, assets);
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else if max_chars > 2 {
        let mut out: String = s.chars().take(max_chars - 2).collect();
        out.push_str("..");
        out
    } else {
        s.chars().take(max_chars).collect()
    }
}

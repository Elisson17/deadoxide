//! Project Zomboid-style 2D HUD layout builder producing instanced screen-space quads & glyphs.
//!
//! Pure CPU layout (no GPU dependency) so it can be unit-tested headlessly and consumed by
//! [`crate::renderer::UiRenderer`].
use crate::font::{glyph_uv, measure_text, CELL_H, CELL_W, GLYPH_ADVANCE};
use crate::UiState;
use zomboid_game::{GameSnapshot, MoodleSnapshot};

/// One instanced 2D UI primitive (solid/rounded rect, border ring, or bitmap font glyph).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct UiQuad {
    /// Screen-space rectangle in pixels: `[x, y, w, h]` (top-left origin).
    pub rect: [f32; 4],
    /// Normalized font atlas UV rectangle: `[u0, v0, u1, v1]` (used when `params[0] > 0.5`).
    pub uv: [f32; 4],
    /// Straight RGBA color in `0.0..=1.0`.
    pub color: [f32; 4],
    /// `[mode (0.0=rect, 1.0=glyph), corner_radius_px, border_width_px, 0.0]`.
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

    /// Push a single-line bitmap text string at `(x, y)` with pixel scale `scale`.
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

    /// Push a centered single-line text string inside `[x..x+w]`.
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

    /// Push a right-aligned single-line text string ending at `right_x`.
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

    /// Count of glyph quads (`params[0] > 0.5`).
    pub fn glyph_quad_count(&self) -> usize {
        self.quads.iter().filter(|q| q.params[0] > 0.5).count()
    }

    /// Count of solid/border rectangle quads (`params[0] <= 0.5`).
    pub fn rect_quad_count(&self) -> usize {
        self.quads.iter().filter(|q| q.params[0] <= 0.5).count()
    }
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

/// Build the complete Project Zomboid-style HUD draw list for the given viewport, snapshot, and UI state.
pub fn build_hud(viewport: (u32, u32), snap: &GameSnapshot, state: &UiState) -> HudDrawList {
    let mut dl = HudDrawList::default();
    let vw = viewport.0.max(320) as f32;
    let vh = viewport.1.max(240) as f32;

    draw_watch_widget(&mut dl, vw, snap);
    draw_moodle_badges(&mut dl, vw, &snap.player.moodles);
    draw_bottom_hotbar(&mut dl, vw, vh, snap);
    draw_left_rail(&mut dl, state);

    let mut panel_y = 14.0;
    if state.show_inventory {
        let inv_h = draw_inventory_panel(&mut dl, 62.0, panel_y, snap);
        panel_y += inv_h + 10.0;
    }
    if state.show_health {
        draw_health_panel(&mut dl, 62.0, panel_y, snap);
    }

    if snap.player.dead {
        draw_dead_banner(&mut dl, vw, vh);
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

fn draw_watch_widget(dl: &mut HudDrawList, vw: f32, snap: &GameSnapshot) {
    let w = 168.0;
    let h = 68.0;
    let x = vw - w - 14.0;
    let y = 14.0;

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

    // Big digital clock
    dl.push_text(x + 12.0, y + 11.0, &time_str, 3.0, WATCH_LED);
    // Date & temp stacked on right inside LCD
    dl.push_text_right(x + w - 12.0, y + 10.0, &date_str, 1.5, WATCH_LED);
    dl.push_text_right(x + w - 12.0, y + 25.0, &temp_str, 1.5, WATCH_AMBER);

    // Bottom speed control strip
    let strip_y = y + 45.0;
    dl.push_rect(x + 6.0, strip_y, w - 12.0, 17.0, PANEL_HEADER_BG, 3.0);
    let spd_color = if snap.paused {
        [0.95, 0.38, 0.34, 1.0]
    } else if snap.speed >= 2 {
        WATCH_AMBER
    } else {
        WATCH_LED
    };
    dl.push_text(x + 12.0, strip_y + 3.0, "SPD", 1.5, TEXT_MUTED);
    dl.push_text_right(x + w - 12.0, strip_y + 3.0, spd_str, 1.5, spd_color);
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

fn draw_moodle_badges(dl: &mut HudDrawList, vw: f32, moodles: &[MoodleSnapshot]) {
    let badge_size = 44.0;
    let x = vw - badge_size - 16.0;
    let mut y = 94.0;

    for m in moodles {
        let lvl = m.level.clamp(1, 4);
        let border_col = moodle_level_color(lvl);
        let (code, fill_col) = moodle_code_and_fill(&m.id);

        // Circular badge fill + level-coded thick ring
        let radius = badge_size * 0.5;
        dl.push_rect(x, y, badge_size, badge_size, fill_col, radius);
        dl.push_border(x, y, badge_size, badge_size, border_col, radius, 3.0);

        // Short icon code centered in badge
        dl.push_text_centered(x, y + 11.0, badge_size, code, 1.5, TEXT_PRIMARY);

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

        // Compact tag to the left of the badge: e.g. "Hungry L2"
        let tag = format!("{} L{}", m.id, lvl);
        let tag_w = measure_text(&tag, 1.25) + 10.0;
        let tag_x = x - tag_w - 6.0;
        let tag_y = y + 13.0;
        dl.push_rect(tag_x, tag_y, tag_w, 18.0, PANEL_BG, 3.0);
        dl.push_border(tag_x, tag_y, tag_w, 18.0, border_col, 3.0, 1.0);
        dl.push_text(tag_x + 5.0, tag_y + 4.0, &tag, 1.25, TEXT_PRIMARY);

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

fn draw_bottom_hotbar(dl: &mut HudDrawList, vw: f32, vh: f32, snap: &GameSnapshot) {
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
    dl.push_text(slot_x + 6.0, slot_y + 5.0, "PRIMARY", 1.25, TEXT_MUTED);
    let primary_label = snap.player.equipped_primary.as_deref().unwrap_or("Unarmed");
    let primary_trimmed = truncate_label(primary_label, 14);
    dl.push_text(
        slot_x + 6.0,
        slot_y + 22.0,
        &primary_trimmed,
        1.5,
        TEXT_PRIMARY,
    );

    // HP & Endurance bars on right of hotbar
    let vitals_x = slot_x + slot_w + 12.0;
    let vitals_w = bar_w - (vitals_x - x) - 10.0;

    let hp_frac = (snap.player.health / 100.0).clamp(0.0, 1.0);
    let end_frac = snap.player.endurance.clamp(0.0, 1.0);

    // HP bar
    let hp_y = y + 10.0;
    let hp_text = format!("HP {:3.0}", snap.player.health.clamp(0.0, 100.0));
    dl.push_text(vitals_x, hp_y, &hp_text, 1.25, TEXT_PRIMARY);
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
    dl.push_text(vitals_x, end_y, &end_text, 1.25, TEXT_PRIMARY);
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

fn draw_left_rail(dl: &mut HudDrawList, state: &UiState) {
    let x = 14.0;
    let btn_size = 38.0;

    // Health (Heart) icon button
    let hy = 14.0;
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
    dl.push_rect(x, hy, btn_size, btn_size, h_bg, 5.0);
    dl.push_border(x, hy, btn_size, btn_size, h_border, 5.0, 1.5);
    // Stylized red cross/heart emblem + label
    dl.push_rect(x + 15.0, hy + 7.0, 8.0, 16.0, [0.88, 0.24, 0.24, 1.0], 1.0);
    dl.push_rect(x + 11.0, hy + 11.0, 16.0, 8.0, [0.88, 0.24, 0.24, 1.0], 1.0);
    dl.push_text_centered(x, hy + 25.0, btn_size, "HP", 1.25, TEXT_PRIMARY);

    // Inventory (Box) icon button
    let iy = hy + btn_size + 8.0;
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
    dl.push_rect(x, iy, btn_size, btn_size, i_bg, 5.0);
    dl.push_border(x, iy, btn_size, btn_size, i_border, 5.0, 1.5);
    // Stylized crate icon + label
    dl.push_rect(x + 11.0, iy + 7.0, 16.0, 14.0, [0.68, 0.52, 0.30, 1.0], 1.0);
    dl.push_border(
        x + 11.0,
        iy + 7.0,
        16.0,
        14.0,
        [0.92, 0.78, 0.52, 1.0],
        1.0,
        1.0,
    );
    dl.push_text_centered(x, iy + 25.0, btn_size, "INV", 1.25, TEXT_PRIMARY);
}

fn draw_inventory_panel(dl: &mut HudDrawList, x: f32, y: f32, snap: &GameSnapshot) -> f32 {
    let inv = &snap.player.inventory;
    let w = 316.0;
    let header_h = 26.0;
    let row_h = 22.0;
    let visible_items = inv.items.len().clamp(1, 10);
    let h = header_h + 10.0 + visible_items as f32 * row_h;

    dl.push_rect(x, y, w, h, PANEL_BG, 5.0);
    dl.push_border(x, y, w, h, PANEL_BORDER, 5.0, 1.5);
    dl.push_rect(x + 1.0, y + 1.0, w - 2.0, header_h, PANEL_HEADER_BG, 4.0);

    dl.push_text(x + 10.0, y + 7.0, "INVENTORY", 1.5, TEXT_PRIMARY);
    let weight_str = format!("{:.1}/{:.1}", inv.weight, inv.capacity);
    let weight_col = if inv.weight > inv.capacity {
        [0.92, 0.30, 0.26, 1.0]
    } else {
        TEXT_MUTED
    };
    dl.push_text_right(x + w - 10.0, y + 7.0, &weight_str, 1.5, weight_col);

    let mut ry = y + header_h + 6.0;
    if inv.items.is_empty() {
        dl.push_text(x + 10.0, ry + 3.0, "(Empty)", 1.5, TEXT_MUTED);
        return h;
    }

    for (idx, item) in inv.items.iter().take(10).enumerate() {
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
        dl.push_text(x + 10.0, ry + 4.0, &label, 1.25, name_col);

        // Weight column
        let wt = format!("{:.1}", item.weight);
        dl.push_text_right(x + w - 64.0, ry + 4.0, &wt, 1.25, TEXT_MUTED);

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

fn draw_health_panel(dl: &mut HudDrawList, x: f32, y: f32, snap: &GameSnapshot) -> f32 {
    let p = &snap.player;
    let w = 264.0;
    let h = 148.0;
    let header_h = 26.0;

    dl.push_rect(x, y, w, h, PANEL_BG, 5.0);
    dl.push_border(x, y, w, h, PANEL_BORDER, 5.0, 1.5);
    dl.push_rect(x + 1.0, y + 1.0, w - 2.0, header_h, PANEL_HEADER_BG, 4.0);

    dl.push_text(x + 10.0, y + 7.0, "HEALTH", 1.5, TEXT_PRIMARY);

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
    dl.push_text_right(
        x + w - 10.0,
        y + 7.0,
        status,
        1.5,
        health_bar_color(hp_frac),
    );

    // Overall HP bar
    let row1_y = y + header_h + 10.0;
    let hp_str = format!("HP: {:.0}/100", p.health.clamp(0.0, 100.0));
    dl.push_text(x + 10.0, row1_y, &hp_str, 1.5, TEXT_PRIMARY);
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
    dl.push_text(x + 10.0, row2_y, &temp_str, 1.5, TEXT_PRIMARY);

    // Compact vitals summary
    let row3_y = row2_y + 22.0;
    let needs1 = format!(
        "Hunger {:2.0}%  Thirst {:2.0}%",
        p.hunger.clamp(0.0, 1.0) * 100.0,
        p.thirst.clamp(0.0, 1.0) * 100.0
    );
    dl.push_text(x + 10.0, row3_y, &needs1, 1.25, TEXT_MUTED);

    let row4_y = row3_y + 18.0;
    let needs2 = format!(
        "Panic  {:2.0}%  Fatigue {:2.0}%",
        p.panic.clamp(0.0, 1.0) * 100.0,
        p.fatigue.clamp(0.0, 1.0) * 100.0
    );
    dl.push_text(x + 10.0, row4_y, &needs2, 1.25, TEXT_MUTED);

    h
}

fn draw_dead_banner(dl: &mut HudDrawList, vw: f32, vh: f32) {
    let w = 260.0;
    let h = 52.0;
    let x = (vw - w) * 0.5;
    let y = vh * 0.35;
    dl.push_rect(x, y, w, h, [0.16, 0.03, 0.03, 0.90], 6.0);
    dl.push_border(x, y, w, h, [0.90, 0.16, 0.16, 1.0], 6.0, 2.0);
    dl.push_text_centered(x, y + 15.0, w, "YOU DIED", 3.0, [0.96, 0.26, 0.24, 1.0]);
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

//! Real Project Zomboid UI PNG texture loader and packed RGBA8 GPU atlas builder.
use crate::bmfont::{decode_png_rgba, BmFont, BmGlyph};
use anyhow::{bail, Result};
use std::collections::HashMap;
use std::path::Path;

/// Normalized UV rectangle and original pixel dimensions for a sprite in [`UiAssets`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpriteUv {
    pub uv: [f32; 4],
    pub width: u32,
    pub height: u32,
}

/// CPU-side packed RGBA8 UI texture atlas + optional AngelCode BMFont.
#[derive(Clone, Debug)]
pub struct UiAssets {
    pub atlas_rgba: Vec<u8>,
    pub atlas_w: u32,
    pub atlas_h: u32,
    pub sprites: HashMap<String, SpriteUv>,
    pub bmfont: Option<BmFont>,
    bmfont_origin: Option<(u32, u32)>,
}

struct PendingImage {
    key: String,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl UiAssets {
    /// Load real Project Zomboid UI textures from `<game_root>/media/ui/` and BMFont from
    /// `<game_root>/media/fonts/EN/1x/`, packing them into a single RGBA8 atlas.
    pub fn load_from_game_root(game_root: &Path) -> Result<Self> {
        let ui_dir = game_root.join("media").join("ui");
        if !ui_dir.is_dir() {
            bail!("PZ UI directory not found: {}", ui_dir.display());
        }

        let mut pending: Vec<PendingImage> = Vec::new();

        // 1. Digital watch digits & clock elements
        let clock_dir = ui_dir.join("ClockAssets");
        for d in 0..=9u8 {
            let file = format!("ClockDigitsLarge{d}.png");
            try_push_png(
                &mut pending,
                &format!("clock_digit_{d}"),
                &clock_dir.join(file),
            );
        }
        try_push_png(
            &mut pending,
            "clock_colon",
            &clock_dir.join("ClockDivideLarge.png"),
        );
        try_push_png(
            &mut pending,
            "clock_am",
            &clock_dir.join("ClockAmLarge.png"),
        );
        try_push_png(
            &mut pending,
            "clock_pm",
            &clock_dir.join("ClockPmLarge.png"),
        );
        try_push_png(
            &mut pending,
            "clock_bg",
            &clock_dir.join("ClockLargeBackground.png"),
        );

        // 2. Speed control icons
        let speed_dir = ui_dir.join("speedControls");
        try_push_png(&mut pending, "speed_pause", &speed_dir.join("Pause_On.png"));
        try_push_png(&mut pending, "speed_play", &speed_dir.join("Play_On.png"));
        try_push_png(&mut pending, "speed_ff1", &speed_dir.join("FFwd1_On.png"));
        try_push_png(&mut pending, "speed_ff2", &speed_dir.join("FFwd2_On.png"));

        // 3. Moodle backgrounds & icons from media/ui/Moodles/64/
        let moodles_dir = ui_dir.join("Moodles").join("64");
        try_push_png(
            &mut pending,
            "moodle_bg_solid",
            &moodles_dir.join("_Moodles_BGsolid.png"),
        );
        try_push_png(
            &mut pending,
            "moodle_bg_outline",
            &moodles_dir.join("_Moodles_BGoutline.png"),
        );
        for lvl in 1..=4 {
            try_push_png(
                &mut pending,
                &format!("moodle_bg_bad_{lvl}"),
                &moodles_dir.join(format!("Mood_Bkg_Bad_{lvl}.png")),
            );
        }

        // Map canonical moodle IDs to actual B42/B41 filenames in Moodles/64/
        const MOODLE_FILES: &[(&str, &[&str])] = &[
            ("Panic", &["Mood_Panicked.png", "Mood_Icon_Panic.png"]),
            ("Hungry", &["Status_Hunger.png", "Mood_Icon_Hungry.png"]),
            ("Thirst", &["Status_Thirst.png", "Mood_Icon_Thirsty.png"]),
            (
                "Endurance",
                &["Mood_Exhausted.png", "Mood_Icon_Endurance.png"],
            ),
            ("Tired", &["Mood_Sleepy.png"]),
            ("Fatigue", &["Mood_Sleepy.png"]),
            ("Stress", &["Mood_Stressed.png"]),
            ("Pain", &["Mood_Pained.png"]),
            ("Bleeding", &["Status_Bleeding.png"]),
            ("Sick", &["Mood_Ill.png"]),
            ("Sad", &["Mood_Sad.png"]),
            ("Bored", &["Mood_Bored.png"]),
            ("Angry", &["Mood_Angry.png"]),
            ("Dead", &["Mood_Dead.png"]),
            ("Drunk", &["Mood_Drunk.png"]),
            ("HeavyLoad", &["Status_HeavyLoad.png"]),
            ("Injured", &["Status_InjuredMajor.png"]),
            ("Wet", &["Status_Wet.png"]),
            ("Hot", &["Status_TemperatureHot.png"]),
            ("Cold", &["Status_TemperatureLow.png"]),
            ("Windchill", &["Status_Windchill.png"]),
        ];

        for (id, candidates) in MOODLE_FILES {
            let key = format!("moodle_{}", id.to_ascii_lowercase());
            for fname in *candidates {
                if try_push_png(&mut pending, &key, &moodles_dir.join(fname)) {
                    break;
                }
            }
        }

        // 4. Left-rail sidebar icons (Health heart, Inventory box)
        let sidebar_dir = ui_dir.join("Sidebar").join("48");
        try_push_png(
            &mut pending,
            "rail_heart_off",
            &sidebar_dir.join("Heart_Off_48.png"),
        );
        try_push_png(
            &mut pending,
            "rail_heart_on",
            &sidebar_dir.join("Heart_On_48.png"),
        );
        try_push_png(
            &mut pending,
            "rail_inv_off",
            &sidebar_dir.join("Inventory_Off_48.png"),
        );
        try_push_png(
            &mut pending,
            "rail_inv_on",
            &sidebar_dir.join("Inventory_On_48.png"),
        );

        // 5. BMFont (optional, graceful fallback to embedded 5x7 if absent)
        let mut bmfont = BmFont::load_from_game_root(game_root).ok();
        let bmfont_page = bmfont.as_ref().map(|f| (f.atlas_w, f.atlas_h));

        if pending.is_empty() && bmfont.is_none() {
            bail!(
                "no PZ UI PNGs or BMFonts found under {}",
                game_root.display()
            );
        }

        // Shelf-pack all sprites + optional BMFont page into a single power-of-two RGBA8 atlas.
        let mut atlas_w = 1024u32;
        if let Some((bw, _)) = bmfont_page {
            atlas_w = atlas_w.max((bw + 2).next_power_of_two());
        }
        for img in &pending {
            atlas_w = atlas_w.max((img.width + 2).next_power_of_two());
        }

        // Sort sprites tallest-first for compact shelf packing.
        pending.sort_by(|a, b| b.height.cmp(&a.height).then_with(|| b.width.cmp(&a.width)));

        let pad = 1u32;
        let mut cursor_x = pad;
        let mut cursor_y = pad;
        let mut shelf_h = 0u32;
        let mut placements: Vec<(usize, u32, u32)> = Vec::with_capacity(pending.len());

        // Place BMFont page first (largest block, usually 512x512).
        let bmfont_origin = if let Some((bw, bh)) = bmfont_page {
            let origin = (cursor_x, cursor_y);
            cursor_x += bw + pad;
            shelf_h = shelf_h.max(bh);
            Some(origin)
        } else {
            None
        };

        for (idx, img) in pending.iter().enumerate() {
            if cursor_x + img.width + pad > atlas_w {
                cursor_x = pad;
                cursor_y += shelf_h + pad;
                shelf_h = 0;
            }
            placements.push((idx, cursor_x, cursor_y));
            cursor_x += img.width + pad;
            shelf_h = shelf_h.max(img.height);
        }

        let total_h = (cursor_y + shelf_h + pad).max(64);
        let atlas_h = total_h.next_power_of_two();
        let mut atlas_rgba = vec![0u8; (atlas_w * atlas_h * 4) as usize];

        if let (Some(font), Some((ox, oy))) = (bmfont.as_mut(), bmfont_origin) {
            blit_rgba(
                &mut atlas_rgba,
                atlas_w,
                ox,
                oy,
                &font.atlas_rgba,
                font.atlas_w,
                font.atlas_h,
            );
            // Free duplicate CPU pixel buffer now that it's packed into the atlas.
            font.atlas_rgba.clear();
            font.atlas_rgba.shrink_to_fit();
        }

        let mut sprites = HashMap::with_capacity(pending.len());
        let inv_w = 1.0 / atlas_w as f32;
        let inv_h = 1.0 / atlas_h as f32;

        for (idx, ox, oy) in placements {
            let img = &pending[idx];
            blit_rgba(
                &mut atlas_rgba,
                atlas_w,
                ox,
                oy,
                &img.rgba,
                img.width,
                img.height,
            );
            sprites.insert(
                img.key.clone(),
                SpriteUv {
                    uv: [
                        ox as f32 * inv_w,
                        oy as f32 * inv_h,
                        (ox + img.width) as f32 * inv_w,
                        (oy + img.height) as f32 * inv_h,
                    ],
                    width: img.width,
                    height: img.height,
                },
            );
        }

        Ok(Self {
            atlas_rgba,
            atlas_w,
            atlas_h,
            sprites,
            bmfont,
            bmfont_origin,
        })
    }

    /// Number of UI PNG sprites packed into the atlas (excluding the BMFont page).
    pub fn loaded_sprite_count(&self) -> usize {
        self.sprites.len()
    }

    /// Look up a sprite by its key.
    pub fn sprite(&self, key: &str) -> Option<SpriteUv> {
        self.sprites.get(key).copied()
    }

    /// Look up a large digital clock digit (`0..=9`).
    pub fn clock_digit(&self, digit: u8) -> Option<SpriteUv> {
        if digit > 9 {
            return None;
        }
        self.sprite(&format!("clock_digit_{digit}"))
    }

    /// Look up the large clock colon divider sprite.
    pub fn clock_colon(&self) -> Option<SpriteUv> {
        self.sprite("clock_colon")
    }

    /// Look up a moodle icon sprite by logical moodle ID (case-insensitive).
    pub fn moodle_icon(&self, moodle_id: &str) -> Option<SpriteUv> {
        let key = format!("moodle_{}", moodle_id.to_ascii_lowercase());
        self.sprite(&key)
    }

    /// Look up the solid circular moodle background sprite.
    pub fn moodle_bg_solid(&self) -> Option<SpriteUv> {
        self.sprite("moodle_bg_solid")
    }

    /// Look up the circular moodle outline sprite.
    pub fn moodle_bg_outline(&self) -> Option<SpriteUv> {
        self.sprite("moodle_bg_outline")
    }

    /// Look up an optional per-level bad moodle background (`1..=4`).
    pub fn moodle_bg_bad(&self, level: i32) -> Option<SpriteUv> {
        self.sprite(&format!("moodle_bg_bad_{}", level.clamp(1, 4)))
    }

    /// Compute normalized UV coordinates in the packed atlas for a [`BmGlyph`].
    pub fn bmfont_glyph_uv(&self, glyph: &BmGlyph) -> Option<[f32; 4]> {
        let (ox, oy) = self.bmfont_origin?;
        let inv_w = 1.0 / self.atlas_w as f32;
        let inv_h = 1.0 / self.atlas_h as f32;
        let x0 = (ox + glyph.x) as f32 * inv_w;
        let y0 = (oy + glyph.y) as f32 * inv_h;
        let x1 = (ox + glyph.x + glyph.width) as f32 * inv_w;
        let y1 = (oy + glyph.y + glyph.height) as f32 * inv_h;
        Some([x0, y0, x1, y1])
    }
}

fn try_push_png(pending: &mut Vec<PendingImage>, key: &str, path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    match decode_png_rgba(path) {
        Ok((width, height, rgba)) if width > 0 && height > 0 => {
            pending.push(PendingImage {
                key: key.to_string(),
                width,
                height,
                rgba,
            });
            true
        }
        _ => false,
    }
}

fn blit_rgba(dst: &mut [u8], dst_w: u32, ox: u32, oy: u32, src: &[u8], src_w: u32, src_h: u32) {
    let row_bytes = (src_w * 4) as usize;
    for y in 0..src_h {
        let src_off = (y * src_w * 4) as usize;
        let dst_off = (((oy + y) * dst_w + ox) * 4) as usize;
        dst[dst_off..dst_off + row_bytes].copy_from_slice(&src[src_off..src_off + row_bytes]);
    }
}

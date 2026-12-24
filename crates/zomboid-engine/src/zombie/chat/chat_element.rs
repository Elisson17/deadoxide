//! zombie.chat.ChatElement of player 0, who is its owner too: the last spoken lines over the head. NOT PORTED: the lines
//! of radios, televisions and other characters (their distance, scrambling and history), as the port has only this owner.
use super::nine_grid_texture::NineGridTexture;
use crate::zombie::core::sprite_renderer::SpriteRenderer;
use crate::zombie::ui::text_draw_object::{SharedTexture, TextDrawObject};
use crate::zombie::ui::text_manager::TextManager;
use crate::zombie::ui::ui_font::UIFont;

/// What a chat allows in its lines (`ChatBase.isAllowBBcode`, ...)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineSettings {
    pub bbcode: bool,
    pub images: bool,
    pub icons: bool,
    pub colors: bool,
    pub fonts: bool,
    pub equalize_heights: bool,
}

pub struct ChatElement {
    /// `playerLines[0].chatLines`, the newest first
    pub chat_lines: Vec<TextDrawObject>,
    /// `playerLines[0].lineDisplayTime`
    line_display_time: i32,
    render_at: (i32, i32),
    ignore_radio_lines: bool,
    /// `historyVal`: the older lines' alpha, 1 for the owner
    pub history_val: f32,
    pub has_chat_to_display: bool,
    max_chars_per_line: i32,
    pub say_line: Option<String>,
    pub say_line_tag: Option<String>,
    pub speaking: bool,
    pub speaking_npc: bool,
}

impl ChatElement {
    /// zombie.chat.ChatElement.<init>, setMaxChatLines and setMaxCharsPerLine(75)
    pub fn new(num: i32, tm: &TextManager, texture: SharedTexture<'_>) -> ChatElement {
        let line = |texture: SharedTexture<'_>| {
            let mut t = TextDrawObject::new(0, 0, 0, true, true, true, true, true, true);
            t.set_default_font(UIFont::Medium, tm, &mut *texture);
            t.set_max_chars_per_line(75, tm, texture);
            t
        };
        ChatElement {
            chat_lines: (0..num.clamp(1, 10)).map(|_| line(&mut *texture)).collect(),
            line_display_time: 314,
            render_at: (0, 0),
            ignore_radio_lines: false,
            history_val: 1.0,
            has_chat_to_display: false,
            max_chars_per_line: 75,
            say_line: None,
            say_line_tag: None,
            speaking: false,
            speaking_npc: false,
        }
    }

    /// zombie.chat.ChatElement.addChatLine for the owner (`getScrambleValue` 0)
    #[allow(clippy::too_many_arguments)]
    pub fn add_chat_line(
        &mut self,
        msg: &str,
        [r, g, b]: [f32; 3],
        font: UIFont,
        custom_tag: &str,
        set: LineSettings,
        tm: &TextManager,
        texture: SharedTexture<'_>,
    ) {
        // PlayerLines.getNewLineObject: the last line, cleared, becomes the first
        self.chat_lines.rotate_right(1);
        let line = &mut self.chat_lines[0];
        line.clear();
        line.set_settings(
            set.bbcode,
            set.images,
            set.icons,
            set.colors,
            set.fonts,
            set.equalize_heights,
        );
        line.set_internal_tick_clock(self.line_display_time as f32);
        line.set_custom_tag(custom_tag);
        line.set_default_colors(r, g, b, 1.0);
        line.read_string_font(font, Some(msg), self.max_chars_per_line, tm, texture);
        self.say_line = Some(msg.to_string());
        self.say_line_tag = Some(custom_tag.to_string());
        self.has_chat_to_display = true;
    }

    /// zombie.chat.ChatElement.update: updateChatLines, then updateHistory for the owner; `multiplier` is
    /// GameTime.getMultiplier
    pub fn update(&mut self, multiplier: f32) {
        self.speaking = false;
        self.speaking_npc = false;
        let mut found_chat = false;
        if self.has_chat_to_display {
            self.has_chat_to_display = false;
            let mut delta = 1.25 * multiplier;
            for line in &mut self.chat_lines {
                let disptime = line.update_internal_tick_clock(delta);
                if disptime > 0.0 {
                    self.has_chat_to_display = true;
                    if !found_chat && line.get_custom_tag() != "radio" {
                        let alpha = disptime / (self.line_display_time as f32 / 2.0);
                        if alpha >= 1.0 {
                            self.speaking = true;
                        }
                        if alpha >= 0.0 {
                            self.speaking_npc = true;
                        }
                        found_chat = true;
                    }
                    delta *= 1.2;
                }
            }
        }
        if !self.speaking {
            self.say_line = None;
            self.say_line_tag = None;
        }
        self.history_val = if self.has_chat_to_display { 1.0 } else { 0.0 };
    }

    /// zombie.chat.ChatElement.renderBatched: whether it joins the render batch
    pub fn render_batched(&mut self, x: i32, y: i32, ignore_radio_lines: bool) -> bool {
        if self.has_chat_to_display {
            self.render_at = (x, y);
            self.ignore_radio_lines = ignore_radio_lines;
        }
        self.has_chat_to_display
    }

    /// zombie.chat.ChatElement.PlayerLines.render. The blend of the backdrop is the one of the UI's layer, as in
    /// [`TextDrawObject::draw_raw`].
    pub fn render(
        &mut self,
        sr: &mut SpriteRenderer,
        screen: (i32, i32),
        backdrop: Option<&NineGridTexture>,
    ) {
        if !self.has_chat_to_display {
            return;
        }
        let mut index = 0;
        for line in &self.chat_lines {
            if !line.get_enabled() {
                continue;
            }
            let (w, h) = (line.get_width(), line.get_height());
            if w > 0 && h > 0 {
                let disptime = line.get_internal_clock();
                if disptime > 0.0 && (line.get_custom_tag() != "radio" || !self.ignore_radio_lines)
                {
                    let mut alpha = disptime / (self.line_display_time as f32 / 4.0);
                    if alpha > 1.0 {
                        alpha = 1.0;
                    }
                    self.render_at.1 -= h + 1;
                    let (x, y) = self.render_at;
                    let outlines = line.get_default_font_enum() != UIFont::Dialogue;
                    if let Some(bd) = backdrop {
                        sr.indie_gl_blend_func_separate(770, 771, 1, 771);
                        bd.render_inner_based(sr, [x - w / 2, y, w, h], [0.0, 0.0, 0.0, 0.4]);
                    }
                    let (dx, dy) = (f64::from(x), f64::from(y));
                    if index == 0 {
                        line.draw(sr, screen, backdrop, dx, dy, outlines, alpha);
                    } else if self.history_val > 0.0 {
                        let a = alpha * self.history_val;
                        line.draw(sr, screen, backdrop, dx, dy, outlines, a);
                    }
                    index += 1;
                }
            } else {
                index += 1;
            }
        }
    }
}

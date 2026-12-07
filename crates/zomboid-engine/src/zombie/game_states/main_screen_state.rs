//! zombie.gameStates.MainScreenState: the main menu's game state. Ported: `render`'s background (the black quad, the
//! lightning state machine, `Rand.Next(150)`, `renderOriginalBackground`, `renderVideo` over the port's VideoTexture)
//! and its screen fader.
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use crate::java::JavaRandom;
use crate::zombie::core::random::rand_abstract::RandAbstract;
use crate::zombie::core::sprite_renderer::SpriteRenderer;
use crate::zombie::core::textures::texture::{PngSize, TextureRef};
use crate::zombie::core::textures::video_texture::VideoTexture;
use crate::zombie::ui::screen_fader::ScreenFader;

/// The textures `renderOriginalBackground` draws, in its order (Title, Title2, Title3, Title4, then the lightning).
pub const BACKGROUND: [&str; 8] = [
    "media/ui/Title.png",
    "media/ui/Title2.png",
    "media/ui/Title3.png",
    "media/ui/Title4.png",
    "media/ui/Title_lightning.png",
    "media/ui/Title_lightning2.png",
    "media/ui/Title_lightning3.png",
    "media/ui/Title_lightning4.png",
];

/// zombie.gameStates.MainScreenState.ScreenElement: a texture drawn `xCount` times side by side, moved by its velocity
/// and faded towards `targetAlpha` once per update. The texture is kept as its size (`tex.getWidth()/getHeight()`, the
/// only things update and setY read); `MainScreenState.totalScale`, a static in the original, is passed in.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenElement {
    pub alpha: f32,
    pub alpha_step: f32,
    pub jump_back: bool,
    pub sx: f32,
    pub sy: f32,
    pub target_alpha: f32,
    /// `tex.getWidth()`
    pub tex_width: i32,
    /// `tex.getHeight()`
    pub tex_height: i32,
    pub ticks_till_target_alpha: i32,
    pub x: f32,
    pub x_count: i32,
    pub x_vel: f32,
    pub x_vel_o: f32,
    pub y: f32,
    pub y_vel: f32,
    pub y_vel_o: f32,
}

impl ScreenElement {
    /// zombie.gameStates.MainScreenState.ScreenElement.ScreenElement(Texture, int, int, float, float, int): `x = sx =
    /// x`, `y = sy = y - tex.getHeight() * totalScale` (float arithmetic), the field initialisers (alphaStep 0.2,
    /// jumpBack true, the rest 0).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        tex_width: i32,
        tex_height: i32,
        x: i32,
        y: i32,
        x_vel: f32,
        y_vel: f32,
        x_count: i32,
        total_scale: f32,
    ) -> ScreenElement {
        let fy = y as f32 - tex_height as f32 * total_scale;
        ScreenElement {
            alpha: 0.0,
            alpha_step: 0.2,
            jump_back: true,
            sx: x as f32,
            sy: fy,
            target_alpha: 0.0,
            tex_width,
            tex_height,
            ticks_till_target_alpha: 0,
            x: x as f32,
            x_count,
            x_vel,
            x_vel_o: 0.0,
            y: fy,
            y_vel,
            y_vel_o: 0.0,
        }
    }

    /// zombie.gameStates.MainScreenState.ScreenElement.setY: `y = sy = y - tex.getHeight() * totalScale`
    pub fn set_y(&mut self, y: f32, total_scale: f32) {
        self.y = y - self.tex_height as f32 * total_scale;
        self.sy = self.y;
    }

    /// zombie.gameStates.MainScreenState.ScreenElement.update: move by the velocity times totalScale, count down to
    /// targetAlpha 1, jump back one texture width once it drifted that far left of its start, then step alpha towards
    /// targetAlpha by alphaStep without overshooting.
    pub fn update(&mut self, total_scale: f32) {
        self.x += self.x_vel * total_scale;
        self.y += self.y_vel * total_scale;
        self.ticks_till_target_alpha -= 1;
        if self.ticks_till_target_alpha <= 0 {
            self.target_alpha = 1.0;
        }
        if self.jump_back && self.sx - self.x > self.tex_width as f32 * total_scale {
            self.x += self.tex_width as f32 * total_scale;
        }
        if self.alpha < self.target_alpha {
            self.alpha += self.alpha_step;
            if self.alpha > self.target_alpha {
                self.alpha = self.target_alpha;
            }
        } else if self.alpha > self.target_alpha {
            self.alpha -= self.alpha_step;
            if self.alpha < self.target_alpha {
                self.alpha = self.target_alpha;
            }
        }
    }
}

/// The MainScreenState fields its enter, update and render read and write.
#[derive(Clone, Debug)]
pub struct MainScreenState {
    /// `MainScreenState.totalScale` (a static in the original; enter sets it)
    pub total_scale: f32,
    pub alpha: f32,
    pub alpha_step: f32,
    /// `restartDebounceClickTimer` (private)
    pub restart_debounce_click_timer: i32,
    pub elements: Vec<ScreenElement>,
    pub target_alpha: f32,
    pub last_h: i32,
    pub last_w: i32,
    /// `logo`: an index into `elements` (enter adds it there)
    pub logo: Option<usize>,
    pub show_logo: bool,
    pub fade_alpha: f32,
    pub lightning_timeline_marker: bool,
    pub lightning_delta: f32,
    pub lightning_target_delta: f32,
    pub lightning_full_timer: f32,
    pub lightning_count: f32,
    pub light_off_count: f32,
    /// `screenFader` (null until the first render)
    pub screen_fader: Option<ScreenFader>,
    /// `videoTex` (null until the first renderVideo)
    pub video_tex: Option<Rc<RefCell<VideoTexture>>>,
    /// VideoTexture.failedToLoad for this video: getOrCreate returns null again without trying
    pub video_failed: bool,
    /// Not the original's: VideoTexture::hold for the video once opened (`zomboid-client --video-frame`)
    pub video_hold: Option<usize>,
}

impl Default for MainScreenState {
    /// zombie.gameStates.MainScreenState's field initialisers: alpha 1, alphaStep 0.03, restartDebounceClickTimer 10,
    /// targetAlpha 1, an empty elements list, totalScale 1 (the static's), the rest 0, false or null.
    fn default() -> MainScreenState {
        MainScreenState {
            total_scale: 1.0,
            alpha: 1.0,
            alpha_step: 0.03,
            restart_debounce_click_timer: 10,
            elements: Vec::with_capacity(16),
            target_alpha: 1.0,
            last_h: 0,
            last_w: 0,
            logo: None,
            show_logo: false,
            fade_alpha: 0.0,
            lightning_timeline_marker: false,
            lightning_delta: 0.0,
            lightning_target_delta: 0.0,
            lightning_full_timer: 0.0,
            lightning_count: 0.0,
            light_off_count: 0.0,
            screen_fader: None,
            video_tex: None,
            video_failed: false,
            video_hold: None,
        }
    }
}

/// The minimum total physical memory for the menu's video effects (`MIN_MEM_VIDEO_EFFECTS`, 8 GiB).
pub const MIN_MEM_VIDEO_EFFECTS: i64 = 8_589_934_592;

/// What the background needs from the rest of the client for one frame.
pub struct BackgroundFrame<'a> {
    pub screen_w: i32,
    pub screen_h: i32,
    /// GameTime.getInstance().getMultiplier()
    pub multiplier: f32,
    /// Core.getOptionDoVideoEffects()
    pub do_video_effects: bool,
    /// Texture.getSharedTexture of each BACKGROUND name (None: no such texture)
    pub textures: [Option<TextureRef>; 8],
    /// the game folder and Texture's PNGSize, for getWidth/getHeight of a texture not loaded yet
    pub root: &'a Path,
    pub png: &'a mut PngSize,
    /// the host clock, for the video's frame pacing
    pub now_ms: i64,
}

/// zombie.gameStates.MainScreenState.DrawTexture(Texture, int, int, int, int, float): `renderi(tex, x, y, w, h, 1, 1,
/// 1, alpha)`
fn draw_texture(
    sr: &mut SpriteRenderer,
    tex: Option<&TextureRef>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    a: f32,
) {
    sr.renderi(tex, x, y, w, h, 1.0, 1.0, 1.0, a);
}

impl MainScreenState {
    /// zombie.gameStates.MainScreenState.enter, without its side effects on other classes: the caller turns
    /// Core's doVideoEffects off when this returns true (`getTotalMemorySize() < MIN_MEM_VIDEO_EFFECTS`; `total_memory`
    /// None: the MXBean threw, nothing changes), sets GameClient.client false, TextureID.useFiltering around the
    /// logo's getSharedTexture, the music state "MainMenu", then fires OnMainMenuEnter and sets `instance`. Here: the
    /// fields, totalScale = offscreen height / 1080, and the PZ_Logo element (`logo_w`/`logo_h`: getSharedTexture
    /// ("media/ui/PZ_Logo.png")'s getWidth/getHeight) centred, 350 * totalScale above 70% of the height, fading in at
    /// 0.9 of the default step.
    pub fn enter(
        &mut self,
        off_w: i32,
        off_h: i32,
        logo_w: i32,
        logo_h: i32,
        total_memory: Option<i64>,
    ) -> bool {
        let no_video_effects = total_memory.is_some_and(|m| m < MIN_MEM_VIDEO_EFFECTS);
        self.elements.clear();
        self.target_alpha = 1.0;
        self.restart_debounce_click_timer = 100;
        self.total_scale = off_h as f32 / 1080.0;
        self.last_w = off_w;
        self.last_h = off_h;
        self.alpha = 1.0;
        self.show_logo = false;
        let y = (off_h as f32 * 0.7) as i32;
        let ts = self.total_scale;
        let mut el = ScreenElement::new(
            logo_w,
            logo_h,
            off_w / 2 - (logo_w as f32 * ts) as i32 / 2,
            y - (350.0 * ts) as i32,
            0.0,
            0.0,
            1,
            ts,
        );
        el.target_alpha = 1.0;
        el.alpha_step *= 0.9;
        self.logo = Some(self.elements.len());
        self.elements.push(el);
        no_video_effects
    }

    /// zombie.gameStates.MainScreenState.update after its `triggerEvent("OnFETick", 0.0)` (the caller fires it; no
    /// connectToServerState in the menu): the click debounce counts down, every element updates, lastW/lastH take the
    /// offscreen size. DebugFileWatcher.update, ZomboidFileSystem.update and Core.CheckDelayResetLua do nothing in the
    /// menu without file watching, mod changes or a pending Lua reset (not ported). Returns StateAction.Remain.
    pub fn update_after_fe_tick(&mut self, off_w: i32, off_h: i32) {
        if self.restart_debounce_click_timer > 0 {
            self.restart_debounce_click_timer -= 1;
        }
        let ts = self.total_scale;
        for el in &mut self.elements {
            el.update(ts);
        }
        self.last_w = off_w;
        self.last_h = off_h;
    }

    /// The part of zombie.gameStates.MainScreenState.render before UIManager.render: glBlendFunc(770, 771), the black
    /// screen quad, glBlendFunc(770, 770), renderBackground. (lightningTime, which nothing here reads, is not kept.)
    pub fn render_before_ui<R: JavaRandom>(
        &mut self,
        sr: &mut SpriteRenderer,
        rand: &mut RandAbstract<R>,
        f: BackgroundFrame<'_>,
    ) {
        sr.indie_gl_blend_func(770, 771);
        sr.renderi(None, 0, 0, f.screen_w, f.screen_h, 0.0, 0.0, 0.0, 1.0);
        sr.indie_gl_blend_func(770, 770);
        self.render_background(sr, rand, f);
    }

    /// The part of zombie.gameStates.MainScreenState.render after UIManager.render: the fade overlay (fadeAlpha is
    /// only set by exit, so 0 in the menu), then the screen fader, made on the first render and started from black.
    /// (GameWindow.drawReloadingLua, ActiveMods.renderUI and JoypadManager.renderUI draw nothing in this menu: not
    /// ported.)
    pub fn render_after_ui(
        &mut self,
        sr: &mut SpriteRenderer,
        screen_w: i32,
        screen_h: i32,
        now_ms: i64,
    ) {
        let fader = self.screen_fader.get_or_insert_with(|| {
            let mut f = ScreenFader::default();
            f.start_fade_from_black();
            f
        });
        if fader.is_fading() {
            fader.update(now_ms);
            fader.render(sr, screen_w, screen_h);
        }
    }

    /// zombie.gameStates.MainScreenState.renderBackground
    pub fn render_background<R: JavaRandom>(
        &mut self,
        sr: &mut SpriteRenderer,
        rand: &mut RandAbstract<R>,
        f: BackgroundFrame<'_>,
    ) {
        let m = f.multiplier;
        if self.lightning_target_delta == 0.0
            && self.lightning_delta != 0.0
            && self.lightning_delta < 0.6
            && self.lightning_count == 0.0
        {
            self.lightning_target_delta = 1.0;
            self.lightning_count = 1.0;
        }
        if self.lightning_timeline_marker {
            self.lightning_timeline_marker = false;
            self.lightning_target_delta = 1.0;
        }
        if self.lightning_target_delta == 1.0
            && self.lightning_delta == 1.0
            && (self.lightning_full_timer > 1.0 && self.lightning_count == 0.0
                || self.lightning_full_timer > 10.0)
        {
            self.lightning_target_delta = 0.0;
            self.lightning_full_timer = 0.0;
        }
        if self.lightning_target_delta == 1.0 && self.lightning_delta == 1.0 {
            self.lightning_full_timer += m;
        }
        if self.lightning_delta != self.lightning_target_delta {
            if self.lightning_delta < self.lightning_target_delta {
                self.lightning_delta += 0.17 * m;
                if self.lightning_delta > self.lightning_target_delta {
                    self.lightning_delta = self.lightning_target_delta;
                    if self.lightning_delta == 1.0 {
                        self.show_logo = true;
                    }
                }
            }
            if self.lightning_delta > self.lightning_target_delta {
                self.lightning_delta -= 0.025 * m;
                if self.lightning_count == 0.0 {
                    self.lightning_delta -= 0.1;
                }
                if self.lightning_delta < self.lightning_target_delta {
                    self.lightning_delta = self.lightning_target_delta;
                    self.lightning_count = 0.0;
                }
            }
        }
        if rand.next(150) == 0 {
            self.light_off_count = 10.0;
        }
        let a = 1.0 - self.lightning_delta * 0.6;
        if !f.do_video_effects || !self.render_video(sr, &f) {
            self.render_original_background(sr, a, f);
        }
    }

    /// zombie.gameStates.MainScreenState.renderVideo: `title_screen_background.bik` at 1920x1080, a new frame
    /// (RenderFrame), drawn 16:9 centred on the screen.
    fn render_video(&mut self, sr: &mut SpriteRenderer, f: &BackgroundFrame<'_>) -> bool {
        if self.video_tex.is_none() && !self.video_failed {
            self.video_tex =
                VideoTexture::get_or_create(f.root, "title_screen_background.bik", 1920, 1080).map(
                    |mut v| {
                        v.hold = self.video_hold;
                        Rc::new(RefCell::new(v))
                    },
                );
            self.video_failed = self.video_tex.is_none();
        }
        let Some(v) = self.video_tex.clone() else {
            return false;
        };
        if !v.borrow().is_valid() {
            return false;
        }
        v.borrow_mut().render_frame(f.now_ms);
        let scale = (f.screen_w as f32 / 16.0).min(f.screen_h as f32 / 9.0);
        let (w, h) = ((scale * 16.0) as i32, (scale * 9.0) as i32);
        let tex = v.borrow().texture.clone();
        draw_texture(
            sr,
            Some(&tex),
            (f.screen_w - w) / 2,
            (f.screen_h - h) / 2,
            w,
            h,
            1.0,
        );
        true
    }

    /// zombie.gameStates.MainScreenState.renderOriginalBackground
    fn render_original_background(&self, sr: &mut SpriteRenderer, a: f32, f: BackgroundFrame<'_>) {
        let [l, l2, l3, l4, b, b2, b3, b4] = &f.textures;
        // a null texture's getWidth/getHeight is the original's NullPointerException; the files are in every install
        let (Some(l), Some(l2), Some(l3)) = (l, l2, l3) else {
            return;
        };
        let he = f.screen_h as f32 / 1080.0;
        let wi = l.borrow_mut().get_width(f.root, f.png) as f32 * he;
        let wi2 = l2.borrow_mut().get_width(f.root, f.png) as f32 * he;
        let mut bigger = f.screen_w as f32 - (wi + wi2);
        if bigger >= 0.0 {
            bigger = 0.0;
        }
        let he1 = 1024.0 * he;
        let l3h = l3.borrow_mut().get_height(f.root, f.png) as f32 * he;
        let (bx, wi_i, he1_i) = (bigger as i32, wi as i32, he1 as i32);
        draw_texture(sr, Some(l), bx, 0, wi_i, he1_i, a);
        draw_texture(sr, Some(l2), bx + wi_i, 0, wi_i, he1_i, a);
        draw_texture(sr, Some(l3), bx, he1_i, wi_i, l3h as i32, a);
        draw_texture(sr, l4.as_ref(), bx + wi_i, he1_i, wi_i, l3h as i32, a);
        sr.indie_gl_blend_func(770, 1);
        let d = self.lightning_delta;
        draw_texture(sr, b.as_ref(), bx, 0, wi_i, he1_i, d);
        draw_texture(sr, b2.as_ref(), bx + wi_i, 0, wi_i, he1_i, d);
        draw_texture(sr, b3.as_ref(), bx, he1_i, wi_i, he1_i, d);
        draw_texture(sr, b4.as_ref(), bx + wi_i, he1_i, wi_i, he1_i, d);
        sr.indie_gl_blend_func(770, 771);
    }
}

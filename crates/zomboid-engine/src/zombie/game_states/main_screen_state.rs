//! zombie.gameStates.MainScreenState: the main menu's game state. Ported: `render`'s background (the black quad, the
//! lightning state machine, `Rand.Next(150)`, `renderOriginalBackground`, `renderVideo` over the port's VideoTexture)
//! and its screen fader; the state machine (`enter`, `update` with the connectToServerState hook, `exit`'s fade step,
//! `ShouldShowLogo`, `setConnectToServerState`), ScreenElement and the two DrawTexture overloads.
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use crate::java::JavaRandom;
use crate::zombie::core::color::Color;
use crate::zombie::core::random::rand_abstract::RandAbstract;
use crate::zombie::core::sprite_renderer::SpriteRenderer;
use crate::zombie::core::textures::texture::{PngSize, TextureRef};
use crate::zombie::core::textures::video_texture::VideoTexture;
use crate::zombie::game_states::tis_logo_state::StateAction;
use crate::zombie::ui::screen_fader::ScreenFader;
use crate::zombie::ui::text_manager::FontRef;

/// `MainScreenState.VERSION`, the text after "Version: " that ScreenElement.render draws.
pub const VERSION: &str = "RC 3";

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

    /// zombie.gameStates.MainScreenState.ScreenElement.render: `xCount` copies of the texture at (int) x, (int) y,
    /// each (int)(width * totalScale) by (int)(height * totalScale) at the element's alpha, the next one at
    /// `(int)(x + width * totalScale)` (float sum of the int x), then "Version: RC 3" right-aligned at (offscreen
    /// width - 5, offscreen height - 15) in TextManager's default font (`font`; the original's NullPointerException
    /// when it is null is not reproduced: nothing is drawn). Not oracle-checked (no headless SpriteRenderer probe).
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        sr: &mut SpriteRenderer,
        tex: Option<&TextureRef>,
        total_scale: f32,
        off_w: i32,
        off_h: i32,
        font: Option<&FontRef>,
    ) {
        let mut x = self.x as i32;
        let y = self.y as i32;
        for _ in 0..self.x_count {
            draw_texture(
                sr,
                tex,
                x,
                y,
                (self.tex_width as f32 * total_scale) as i32,
                (self.tex_height as f32 * total_scale) as i32,
                self.alpha,
            );
            x = (x as f32 + self.tex_width as f32 * total_scale) as i32;
        }
        // TextManager.DrawStringRight(double x, double y, String, double r, g, b, a): x -= font.getWidth(str), then
        // font.drawString with every argument cast to float
        if let Some(font) = font {
            let s: Vec<u16> = format!("Version: {VERSION}").encode_utf16().collect();
            let font = font.borrow();
            let mut dx = f64::from(off_w - 5);
            dx -= f64::from(font.get_width(&s));
            font.draw_string(
                sr,
                dx as f32,
                f64::from(off_h - 15) as f32,
                &s,
                1.0,
                1.0,
                1.0,
                1.0,
            );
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
    /// `connectToServerState` (private; null unless setConnectToServerState gave one)
    pub connect_to_server_state: Option<Rc<RefCell<dyn ConnectToServer>>>,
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
            connect_to_server_state: None,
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
pub fn draw_texture(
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

/// zombie.gameStates.MainScreenState.DrawTexture(Texture, int, int, int, int, Color): `renderi(tex, x, y, w, h,
/// col.r, col.g, col.b, col.a)`
pub fn draw_texture_color(
    sr: &mut SpriteRenderer,
    tex: Option<&TextureRef>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    col: &Color,
) {
    sr.renderi(tex, x, y, w, h, col.r, col.g, col.b, col.a);
}

/// zombie.gameStates.MainScreenState.connectToServerState's type, zombie.gameStates.ConnectToServerState (not
/// ported): the two calls MainScreenState.update makes on it.
pub trait ConnectToServer: std::fmt::Debug {
    /// zombie.gameStates.ConnectToServerState.update
    fn update(&mut self) -> StateAction;
    /// zombie.gameStates.ConnectToServerState.exit
    fn exit(&mut self);
}

/// zombie.gameStates.MainScreenState.getInstance: the static `instance`, which enter sets to the state entered (null
/// before). The port keeps no static: the owner of the entered state holds it (client_boot's ClientBoot, whose Lua
/// `MainScreenState.getInstance` answers with its MainScreenStateObject) and passes it here.
pub fn get_instance(instance: Option<&MainScreenState>) -> Option<&MainScreenState> {
    instance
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

    /// zombie.gameStates.MainScreenState.update: with a connectToServerState, its update first; when that answers
    /// Continue, its exit, the field cleared, and Remain without the rest. Then `on_fe_tick` (the caller's
    /// `LuaEventManager.triggerEvent("OnFETick", 0.0)`) and update_after_fe_tick. Always Remain.
    pub fn update(&mut self, off_w: i32, off_h: i32, on_fe_tick: impl FnOnce()) -> StateAction {
        if let Some(c) = self.connect_to_server_state.clone() {
            let action = c.borrow_mut().update();
            if action == StateAction::Continue {
                c.borrow_mut().exit();
                self.connect_to_server_state = None;
                return StateAction::Remain;
            }
        }
        on_fe_tick();
        self.update_after_fe_tick(off_w, off_h);
        StateAction::Remain
    }

    /// zombie.gameStates.MainScreenState.setConnectToServerState
    pub fn set_connect_to_server_state(&mut self, state: Option<Rc<RefCell<dyn ConnectToServer>>>) {
        self.connect_to_server_state = state;
    }

    /// zombie.gameStates.MainScreenState.ShouldShowLogo
    pub fn should_show_logo(&self) -> bool {
        self.show_logo
    }

    /// zombie.gameStates.MainScreenState.exit, one pass of its fade loop, with the wall clock taken out: `elapsed_ms`
    /// is `Calendar.getTimeInMillis() - startTime` of this pass. fadeAlpha = min(1, (float) elapsed / 250); the caller
    /// then renders (render draws the black overlay at fadeAlpha). Returns true when fadeAlpha reached 1: the video
    /// texture is dropped (closeAndDestroy: the port's VideoTexture holds no GL objects) and the caller stops the
    /// music and restores the volume (exit_music_volume, read before the loop). Otherwise the caller sleeps 33 ms,
    /// runs SoundManager.Update and calls this again. Before the loop (caller): the "LOADED UP A TOTAL OF n TEXTURES"
    /// log line and ServerBrowser.Release in Steam mode (not ported). Not oracle-checked (exit renders, which needs
    /// the render thread).
    pub fn exit_fade_step(&mut self, elapsed_ms: i64) -> bool {
        self.fade_alpha = 1.0f32.min(elapsed_ms as f32 / 250.0);
        if self.fade_alpha >= 1.0 {
            self.video_tex = None;
            return true;
        }
        false
    }

    /// zombie.gameStates.MainScreenState.exit's `musicVolume`: `Core.getOptionMusicVolume() / 10.0F`
    pub fn exit_music_volume(option_music_volume: i32) -> f32 {
        option_music_volume as f32 / 10.0
    }

    /// zombie.gameStates.MainScreenState.update after its `triggerEvent("OnFETick", 0.0)`: the click debounce counts
    /// down, every element updates, lastW/lastH take the offscreen size. DebugFileWatcher.update,
    /// ZomboidFileSystem.update and Core.CheckDelayResetLua do nothing in the menu without file watching, mod changes
    /// or a pending Lua reset (not ported).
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

// ==== msmain ====
//
// zombie.gameStates.MainScreenState.main(String[]): the self-contained parts, ported as explicit values instead of
// the statics main writes. NOT PORTED (out of scope here: window, natives, threads, files, logging streams):
// System.setProperty("slf4j.provider"), Display.init, LocaleManager.initialise, ZipLogs.addZipFile, the console.txt
// redirection (LimitSizeFileOutputStream + ProxyPrintStream), RandStandard/RandLua.init, DebugLog.init,
// LoggerManager.init, JAssImpImporter.Init, the date line, the cachedir/LogFileDir traces, printSpecs (msstartup),
// the property listing's walk over System.getProperties() (its per-entry filter is `main_listing_property_line`),
// Bullet.init, writeOutCurrentVersion (msstartup), Display.setIcon(loadIcons()) (msstartup), the effect of
// ZomboidFileSystem.setCacheDir (it creates the folder: `MainArgs::cache_dir` keeps the string; apply it with
// `ZomboidFileSystem::set_cache_dir`), the ZLogger.recreateLogFile calls of the LoggerManager setters, DebugLog.log's
// console format (the "unknown option" text is kept), DebugLog.loadDebugConfig and Attribute.init (only whether main
// calls them), DebugLog.printLogLevels, StatisticManager.init, UnitTests.runIfEnabled, RenderThread.init, the twelve
// asset managers' create, GameWindow.InitGameThread, RenderThread.renderLoop, onExceptionThrown_TryDeleteOptionsFile
// (msstartup).

/// zombie.debug.DebugType: the enum's constants in declaration order (what `DebugType.valueOf` resolves; `Default` is a
/// static field, not a constant).
pub const DEBUG_TYPE_NAMES: [&str; 76] = [
    "General",
    "Packet",
    "NetworkFileDebug",
    "Network",
    "ZNet",
    "DetailedInfo",
    "Lua",
    "LuaObject",
    "GameOption",
    "Mod",
    "Sound",
    "Zombie",
    "Combat",
    "Objects",
    "Fireplace",
    "Radio",
    "MapLoading",
    "Clothing",
    "Animation",
    "AnimationDetailed",
    "AnimationLayers",
    "Asset",
    "Script",
    "Shader",
    "Sprite",
    "Input",
    "Recipe",
    "ActionSystem",
    "ActionSystemEvents",
    "IsoRegion",
    "FileIO",
    "Multiplayer",
    "Damage",
    "Death",
    "Discord",
    "Statistic",
    "Vehicle",
    "VehicleHit",
    "Voice",
    "Checksum",
    "Animal",
    "ItemPicker",
    "CraftLogic",
    "Action",
    "Entity",
    "Lightning",
    "Grapple",
    "ExitDebug",
    "BodyDamage",
    "Xml",
    "Physics",
    "Ballistics",
    "Ragdoll",
    "PZBullet",
    "ModelManager",
    "LoadAnimation",
    "Zone",
    "WorldGen",
    "Foraging",
    "Saving",
    "Fluid",
    "Energy",
    "Translation",
    "Moveable",
    "Basement",
    "FallDamage",
    "ImGui",
    "CharacterTrait",
    "ISUI",
    "ISUIStackTrace",
    "FaceLocationFix",
    "Context",
    "ClientCommand",
    "VehicleClientCommand",
    "UnitTest",
    "AnimationRecorder",
];

/// What zombie.gameStates.MainScreenState.main's two argument passes leave behind: the statics it writes, as fields.
/// `Default` is the state before main (the statics' initialisers: Core.consoleDotTxtSizeKb 5120,
/// LoggerManager.useTimeStampedLogFileNames true and debugLogFilePrefix "", the booleans false).
#[derive(Clone, Debug, PartialEq)]
pub struct MainArgs {
    /// main's local `consoleDotTxtSizeString`: the property zomboid.ConsoleDotTxtSizeKB, then each
    /// `-console_dot_txt_size_kb=` value.
    pub console_dot_txt_size_string: Option<String>,
    /// Core.consoleDotTxtSizeKb
    pub console_dot_txt_size_kb: i32,
    /// the string main passes to ZomboidFileSystem.setCacheDir (the last `-cachedir=`); not applied here.
    pub cache_dir: Option<String>,
    /// LoggerManager.useTimeStampedLogFileNames
    pub use_time_stamped_log_file_names: bool,
    /// LoggerManager.debugLogFilePrefix (`None` is Java null)
    pub debug_log_file_prefix: Option<String>,
    /// Core.safeMode
    pub safe_mode: bool,
    /// Core.safeModeForced
    pub safe_mode_forced: bool,
    /// Core.soundDisabled
    pub sound_disabled: bool,
    /// IsoPlayer.isTestAIMode
    pub is_test_ai_mode: bool,
    /// VoiceManager.voipDisabled
    pub voip_disabled: bool,
    /// Core.antiCheats
    pub anti_cheats: bool,
    /// Core.debug
    pub debug: bool,
    /// Core.useViewports
    pub use_viewports: bool,
    /// Core.imGui
    pub im_gui: bool,
    /// Translator.debug
    pub translator_debug: bool,
    /// the System.setProperty calls of the second pass, in order (args.server.connect, args.server.password,
    /// zomboid.steam).
    pub system_properties: Vec<(String, String)>,
    /// ZomboidFileSystem.modFoldersOrder (`-modfolders`); `None` until set.
    pub mod_folders_order: Option<Vec<String>>,
    /// the DebugType.setLogSeverity calls of DebugLog.setLogEnabledFromCommandLine, in order: (index into
    /// `DEBUG_TYPE_NAMES`, enabled: LogSeverity.General, else Off).
    pub debug_log: Vec<(usize, bool)>,
    /// main's local `debugcfg` (`-debugcfg=`)
    pub debugcfg: Option<String>,
    /// whether main goes on to DebugLog.loadDebugConfig(debugcfg) and Attribute.init (`Core.debug ||
    /// System.getProperty("debug") != null`).
    pub load_debug_config: bool,
    /// the DebugLog.log messages ("unknown option \"...\"")
    pub logged: Vec<String>,
    /// the exception that ends main (a null after +connect, +password or -modfolders: System.setProperty or
    /// String.split throw NullPointerException); the passes stop there and nothing after them runs.
    pub exception: Option<&'static str>,
}

impl Default for MainArgs {
    fn default() -> Self {
        MainArgs {
            console_dot_txt_size_string: None,
            console_dot_txt_size_kb: 5120,
            cache_dir: None,
            use_time_stamped_log_file_names: true,
            debug_log_file_prefix: Some(String::new()),
            safe_mode: false,
            safe_mode_forced: false,
            sound_disabled: false,
            is_test_ai_mode: false,
            voip_disabled: false,
            anti_cheats: false,
            debug: false,
            use_viewports: false,
            im_gui: false,
            translator_debug: false,
            system_properties: Vec::new(),
            mod_folders_order: None,
            debug_log: Vec::new(),
            debugcfg: None,
            load_debug_config: false,
            logged: Vec::new(),
            exception: None,
        }
    }
}

impl MainArgs {
    /// zombie.core.Core.setConsoleDotTxtSizeKB(String): `PZMath.tryParseInt(s, -1)`; a positive value is clamped to
    /// 512..102400 (setConsoleDotTxtSizeKB(int)), anything else ignored.
    pub fn set_console_dot_txt_size_kb_str(&mut self, kilobytes_string: Option<&str>) {
        let kilobytes = crate::zombie::core::math::pz_math::try_parse_int(kilobytes_string, -1);
        if kilobytes > 0 {
            self.console_dot_txt_size_kb =
                crate::zombie::core::math::pz_math::clamp_i32(kilobytes, 512, 102400);
        }
    }

    /// zombie.core.logger.LoggerManager.setUseTimeStampedLogFileNames (the loggers' recreateLogFile is not ported).
    pub fn set_use_time_stamped_log_file_names(&mut self, use_: bool) {
        if self.use_time_stamped_log_file_names != use_ {
            self.use_time_stamped_log_file_names = use_;
        }
    }

    /// zombie.core.logger.LoggerManager.setLogFilePrefixRaw: null for blank text, else
    /// ZomboidFileSystem.processStringToValidFileName (the loggers' recreateLogFile is not ported).
    pub fn set_log_file_prefix_raw(&mut self, log_file_name_raw: Option<&str>) {
        let prefix = if !crate::zombie::util::string_utils::is_null_or_whitespace(log_file_name_raw)
        {
            crate::zombie::zomboid_file_system::process_string_to_valid_file_name(log_file_name_raw)
        } else {
            None
        };
        // StringUtils.equals
        if self.debug_log_file_prefix != prefix {
            self.debug_log_file_prefix = prefix;
        }
    }

    /// zombie.debug.DebugLog.setLogEnabledFromCommandLine: "[+|-]Name"; '-' turns the type Off (never General), else
    /// LogSeverity.General; an empty token or a name `DebugType.valueOf` rejects is ignored.
    pub fn set_log_enabled_from_command_line(&mut self, token: &str) {
        let Some(first) = token.chars().next() else {
            return;
        };
        let is_enabled = first != '-';
        let type_name = if first != '+' && first != '-' {
            token
        } else {
            &token[1..]
        };
        let Some(t) = DEBUG_TYPE_NAMES.iter().position(|&n| n == type_name) else {
            return; // IllegalArgumentException
        };
        if t == 0 && !is_enabled {
            return;
        }
        self.debug_log.push((t, is_enabled));
    }

    /// The last value main set for a system property in its second pass, `None` if it set none.
    pub fn system_property(&self, key: &str) -> Option<&str> {
        self.system_properties
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// zombie.gameStates.MainScreenState.main: the `mainHasRan` guard. A second call is the original's
/// RuntimeException("main likes to be ran once.").
pub fn main_guard(main_has_ran: &mut bool) -> Result<(), &'static str> {
    if *main_has_ran {
        return Err("main likes to be ran once.");
    }
    *main_has_ran = true;
    Ok(())
}

/// zombie.gameStates.MainScreenState.main: one entry of the "-- listing properties --" loop. A value longer than 40
/// UTF-16 units becomes its first 37 and "..."; a key containing "user", "path" or "dir" goes to
/// DebugType.DetailedInfo.trace (returns true), any other to DebugType.General.println. Returns the line `key=val`.
/// (A cut through a surrogate pair is the original's lone surrogate; here it becomes U+FFFD.)
pub fn main_listing_property_line(key: &str, val: &str) -> (bool, String) {
    let units: Vec<u16> = val.encode_utf16().collect();
    let val = if units.len() > 40 {
        format!("{}...", String::from_utf16_lossy(&units[..37]))
    } else {
        val.to_string()
    };
    let trace = key.contains("user") || key.contains("path") || key.contains("dir");
    (trace, format!("{key}={val}"))
}

/// zombie.gameStates.MainScreenState.main: the two argument passes. `args` are main's (`None` is a null entry);
/// `console_property` is System.getProperty("zomboid.ConsoleDotTxtSizeKB") and `debug_property`
/// System.getProperty("debug") as main reads them. Starts from `MainArgs::default()`.
pub fn main_args(
    args: &[Option<&str>],
    console_property: Option<&str>,
    debug_property: Option<&str>,
) -> MainArgs {
    let mut m = MainArgs {
        console_dot_txt_size_string: console_property.map(str::to_string),
        ..MainArgs::default()
    };
    m.set_console_dot_txt_size_kb_str(console_property);
    // first pass
    for a in args.iter().flatten() {
        if a.starts_with("-cachedir=") {
            m.cache_dir = Some(crate::java::trim(&a.replace("-cachedir=", "")).to_string());
        } else if a.starts_with("-console_dot_txt_size_kb=") {
            let s = crate::java::trim(&a.replace("-console_dot_txt_size_kb=", "")).to_string();
            m.set_console_dot_txt_size_kb_str(Some(&s));
            m.console_dot_txt_size_string = Some(s);
        } else if a.starts_with("-useTimeStampedLogFileNames=") {
            let v = a.replace("-useTimeStampedLogFileNames=", "");
            let b =
                crate::zombie::util::string_utils::try_parse_boolean(Some(crate::java::trim(&v)));
            m.set_use_time_stamped_log_file_names(b);
        } else if a.starts_with("-debugLogFile=") {
            let v = a.replace("-debugLogFile=", "");
            m.set_log_file_prefix_raw(Some(crate::java::trim(&v)));
        }
    }
    // second pass
    let mut nx = 0usize;
    while nx < args.len() {
        if let Some(a) = args[nx] {
            if !a.starts_with("-cachedir=")
                && !a.starts_with("-useTimeStampedLogFileNames=")
                && !a.starts_with("-debugLogFile=")
            {
                let next = if nx + 1 < args.len() {
                    Some(args[nx + 1])
                } else {
                    None
                };
                if a.contains("safemode") {
                    m.safe_mode = true;
                    m.safe_mode_forced = true;
                } else if a == "-nosound" {
                    m.sound_disabled = true;
                } else if a == "-aitest" {
                    m.is_test_ai_mode = true;
                } else if a == "-novoip" {
                    m.voip_disabled = true;
                } else if a == "-anti-cheats" {
                    m.anti_cheats = true;
                } else if a == "-debug" {
                    m.debug = true;
                } else if a == "-imguidebugviewports" {
                    m.use_viewports = true;
                    m.debug = true;
                    m.im_gui = true;
                } else if a == "-imgui" {
                    m.im_gui = true;
                    m.debug = true;
                } else if a.starts_with("-debuglog=") {
                    let v = a.replace("-debuglog=", "");
                    for t in crate::java::split_char(&v, ',') {
                        m.set_log_enabled_from_command_line(t);
                    }
                } else if a == "+connect" || a == "+password" {
                    if let Some(next) = next {
                        let Some(value) = next else {
                            m.exception = Some("NullPointerException");
                            return m;
                        };
                        let key = if a == "+connect" {
                            "args.server.connect"
                        } else {
                            "args.server.password"
                        };
                        m.system_properties
                            .push((key.to_string(), value.to_string()));
                    }
                    nx += 1;
                } else if a.contains("-debugtranslation") {
                    m.translator_debug = true;
                } else if a == "-modfolders" {
                    if let Some(next) = next {
                        let Some(value) = next else {
                            m.exception = Some("NullPointerException");
                            return m;
                        };
                        // ZomboidFileSystem.setModFoldersOrder: s.split(",")
                        m.mod_folders_order = Some(
                            crate::java::split_char(value, ',')
                                .into_iter()
                                .map(str::to_string)
                                .collect(),
                        );
                    }
                    nx += 1;
                } else if a == "-nosteam" {
                    m.system_properties
                        .push(("zomboid.steam".to_string(), "0".to_string()));
                } else if a.starts_with("-debugcfg=") {
                    m.debugcfg = Some(a.replace("-debugcfg=", ""));
                } else {
                    m.logged.push(format!("unknown option \"{a}\""));
                }
            }
        }
        nx += 1;
    }
    m.load_debug_config = m.debug || debug_property.is_some();
    m
}

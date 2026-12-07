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

// ==== msstartup ====
// The static startup helpers main() calls: writeOutCurrentVersion, onExceptionThrown_TryDeleteOptionsFile, loadIcons /
// loadResizedWindowIcon, printSpecs, wmic. MEASURED by tools/oracle.sh msstartup (MsStartupProbe runs the original
// methods by reflection in a scratch cache dir). Paths are Java's (`File.getPath()`: the platform separator), so the
// cache dir and the game dir are passed in that form (`java_path`).

use crate::java_formatter::FormatArg;
use crate::zombie::core::utils::native_image::{NativeImage, ReadError};

/// java.io.File.separator on the platforms the port supports (Windows and Linux).
pub const FILE_SEPARATOR: &str = if cfg!(windows) { "\\" } else { "/" };

/// A path as java.io.File spells it on this platform: '/' becomes the separator on Windows (WinNTFileSystem
/// normalisation of the slashes; repeated separators are not collapsed here).
pub fn java_path(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.to_string()
    }
}

/// zombie.debug.LogSeverity, the three this section prints with (`logPrefix`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupLogSeverity {
    General,
    Warning,
    Error,
}

impl StartupLogSeverity {
    /// zombie.debug.LogSeverity.logPrefix
    pub fn log_prefix(self) -> &'static str {
        match self {
            StartupLogSeverity::General => "LOG  : ",
            StartupLogSeverity::Warning => "WARN : ",
            StartupLogSeverity::Error => "ERROR: ",
        }
    }
}

/// zombie.util.StringUtils.leftJustify: `text` padded with spaces to `length` chars (UTF-16 units), unchanged when
/// already that long.
pub fn left_justify(text: &str, length: usize) -> String {
    let n = text.encode_utf16().count();
    if n >= length {
        text.to_string()
    } else {
        format!("{text}{}", " ".repeat(length - n))
    }
}

/// zombie.debug.DebugLog.formatLogStringForConsole: `logPrefix + leftJustify(type, 12) + " f:" + frameNo`, then
/// `" at " + callerAffix` when there is one, then `"> " + output`. The `" t:"` (logTimeMsEnabled, off by default) and
/// `" st:"` (server/client or logServerTimeMs) parts are not printed: at startup neither is on (the probe's condition).
pub fn format_log_string_for_console(
    severity: StartupLogSeverity,
    debug_type: &str,
    frame_no: i32,
    caller_affix: &str,
    output: &str,
) -> String {
    let at = if caller_affix.is_empty() {
        String::new()
    } else {
        format!(" at {caller_affix}")
    };
    format!(
        "{}{} f:{frame_no}{at}> {output}",
        severity.log_prefix(),
        left_justify(debug_type, 12)
    )
}

/// A java.lang.Throwable as DebugLogStream.printException prints it: `toString()` and
/// `DebugLogStream.getTopStackTraceString` (the first frame, `Class.method(File.java:line)` or
/// `Class.method (Native Method)`). The rest of the stack is the JVM's and is not modelled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaThrowable {
    pub to_string: String,
    pub top_frame: String,
}

/// DebugType.General's log stream as main() leaves it (`DebugLog.init`: General at LogSeverity.General, so General,
/// Warning and Error lines print): the text written, in order. `frame_no` is `IsoWorld.instance.getFrameNo()` (0 at
/// startup).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartupConsole {
    pub text: String,
    pub frame_no: i32,
}

impl StartupConsole {
    /// zombie.debug.DebugLogStream.println(String) (`writeln` at LogSeverity.General, no caller affix).
    pub fn println(&mut self, s: &str) {
        let line = format_log_string_for_console(
            StartupLogSeverity::General,
            "General",
            self.frame_no,
            "",
            s,
        );
        self.text.push_str(&line);
        self.text.push_str(crate::java::line_separator());
    }

    /// zombie.debug.DebugLogStream.printf / print(String) (`write` at LogSeverity.General: no line end added).
    pub fn print(&mut self, s: &str) {
        let line = format_log_string_for_console(
            StartupLogSeverity::General,
            "General",
            self.frame_no,
            "",
            s,
        );
        self.text.push_str(&line);
    }

    /// zombie.debug.DebugLogStream.error (`errorWithTraceOffset` -> `writeWithCallerPrefixln` at LogSeverity.Error):
    /// the caller affix is `Class.method` of the caller left-justified to 36 (the trace file location is off).
    pub fn error(&mut self, caller: &str, s: &str) {
        let affix = left_justify(caller, 36);
        let line = format_log_string_for_console(
            StartupLogSeverity::Error,
            "General",
            self.frame_no,
            &affix,
            s,
        );
        self.text.push_str(&line);
        self.text.push_str(crate::java::line_separator());
    }

    /// zombie.debug.DebugLogStream.printException(Throwable, String, String, LogSeverity): Error (and the other
    /// severities with a stack: Debug) writes `"%s> Exception thrown%s\t%s at %s.[ Message: %s]"` + line end +
    /// `"\tStack trace:"` + line end and then the frames (`\t\t` + each frame); Warning/General/Trace/Noise write one
    /// line `"%s> Exception thrown %s at %s.[ Message: %s]"`. NOT PORTED: the frame lines (the JVM's call stack) and
    /// "Caused by:"/"Suppressed:" blocks; the probe drops the frame lines on its side.
    pub fn print_exception(
        &mut self,
        ex: &JavaThrowable,
        message: Option<&str>,
        caller_prefix: &str,
        severity: StartupLogSeverity,
    ) {
        let sep = crate::java::line_separator();
        let tail = match message {
            Some(m) => format!(" at {}. Message: {m}", ex.top_frame),
            None => format!(" at {}.", ex.top_frame),
        };
        match severity {
            StartupLogSeverity::Error => {
                let sb = format!(
                    "{caller_prefix}> Exception thrown{sep}\t{}{tail}{sep}\tStack trace:{sep}",
                    ex.to_string
                );
                let line =
                    format_log_string_for_console(severity, "General", self.frame_no, "", &sb);
                self.text.push_str(&line);
            }
            _ => {
                let message = format!("{caller_prefix}> Exception thrown {}{tail}", ex.to_string);
                let line =
                    format_log_string_for_console(severity, "General", self.frame_no, "", &message);
                self.text.push_str(&line);
                self.text.push_str(sep);
            }
        }
    }
}

/// The reason java.io prints in parentheses after a path (FileNotFoundException) for an OS error: the system's
/// message for the error code (FormatMessage on Windows, strerror on Linux, so in the system's language) without the
/// final '.', CR, LF (JDK getLastErrorString). Here from `std::io::Error`'s text, which reads the same message, minus
/// its " (os error N)".
pub fn java_io_reason(e: &std::io::Error) -> String {
    let s = e.to_string();
    let s = match e.raw_os_error() {
        Some(code) => s
            .strip_suffix(&format!(" (os error {code})"))
            .unwrap_or(&s)
            .to_string(),
        None => s,
    };
    let t = s.trim_end();
    t.strip_suffix('.').unwrap_or(t).to_string()
}

/// zombie.gameStates.MainScreenState.writeOutCurrentVersion: logs `"version=" + Core.getVersion() + " demo=false"` and
/// `"revision=4a0e9546ec pzbullet=" + Bullet.getPZBulletVersion()` (the revision is never empty), then writes
/// `<cacheDir>/version.txt` (FileWriter, UTF-8, truncated): the version, '\n', the revision line. `cache_dir` is
/// `ZomboidFileSystem.getCacheDir()` in Java form; `bullet_version` is the native's answer (MEASURED "1.0.0.28",
/// `core::BULLET_VERSION`). A file that does not open is the FileNotFoundException
/// `"<path> (<reason>)"` at `FileOutputStream.open0 (Native Method)` (MEASURED on JDK 27, Windows), printed at Warning
/// with the literal message `"Exception thrown trying to write %s"` (never formatted). A failure while writing is
/// printed the same way as a java.io.IOException with the OS reason (UNKNOWN: not measured).
pub fn write_out_current_version(
    console: &mut StartupConsole,
    cache_dir: &str,
    bullet_version: &str,
) {
    use crate::zombie::core::core::{get_version, GIT_REVISION};
    use std::io::Write;

    const CALLER: &str = "MainScreenState.writeOutCurrentVersion";
    const MESSAGE: &str = "Exception thrown trying to write %s";
    let version_str = format!("revision={GIT_REVISION} pzbullet={bullet_version}");
    console.println(&format!("version={} demo=false", get_version()));
    console.println(&version_str);
    let path = format!("{cache_dir}{FILE_SEPARATOR}version.txt");
    let mut file = match std::fs::File::create(&path) {
        Ok(f) => f,
        Err(e) => {
            let ex = JavaThrowable {
                to_string: format!(
                    "java.io.FileNotFoundException: {path} ({})",
                    java_io_reason(&e)
                ),
                top_frame: "FileOutputStream.open0 (Native Method)".into(),
            };
            console.print_exception(&ex, Some(MESSAGE), CALLER, StartupLogSeverity::Warning);
            return;
        }
    };
    let text = format!("{}\n{version_str}", get_version());
    if let Err(e) = file.write_all(text.as_bytes()).and_then(|()| file.flush()) {
        let ex = JavaThrowable {
            to_string: format!("java.io.IOException: {}", java_io_reason(&e)),
            top_frame: "FileOutputStream.writeBytes (Native Method)".into(),
        };
        console.print_exception(&ex, Some(MESSAGE), CALLER, StartupLogSeverity::Warning);
    }
}

/// java.io.File.delete: a directory is removed only when empty, anything else as a file; `false` on any failure
/// (missing included).
pub fn java_file_delete(path: &str) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => std::fs::remove_dir(path).is_ok(),
        Ok(_) => std::fs::remove_file(path).is_ok(),
        Err(_) => false,
    }
}

/// zombie.gameStates.MainScreenState.onExceptionThrown_TryDeleteOptionsFile: the error line, the thrown exception
/// (Error, with its stack), then `new File(cacheDir + File.separator + "options2.bin").delete()`; when that fails the
/// IOException `"Failed to delete options file: <path>"` (its top frame is the original's own line 383, MEASURED) is
/// printed at Error with the message "Failed to delete options file.".
pub fn on_exception_thrown_try_delete_options_file(
    console: &mut StartupConsole,
    cache_dir: &str,
    thrown: &JavaThrowable,
) {
    const CALLER: &str = "MainScreenState.onExceptionThrown_TryDeleteOptionsFile";
    console.error(
        CALLER,
        "An error was encountered during startup. Attempting to delete options file. Please try running the game again.",
    );
    console.print_exception(thrown, None, CALLER, StartupLogSeverity::Error);
    let options_file_path = format!("{cache_dir}{FILE_SEPARATOR}options2.bin");
    if !java_file_delete(&options_file_path) {
        let ex = JavaThrowable {
            to_string: format!(
                "java.io.IOException: Failed to delete options file: {options_file_path}"
            ),
            top_frame: format!("{CALLER}(MainScreenState.java:383)"),
        };
        console.print_exception(
            &ex,
            Some("Failed to delete options file."),
            CALLER,
            StartupLogSeverity::Error,
        );
    }
}

/// The `windowIconImage1` / `windowIconImage2` statics: they keep the last images loadIcons decoded (a later call on
/// another branch leaves the other one as it was).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowIconImages {
    pub image1: Option<NativeImage>,
    pub image2: Option<NativeImage>,
}

/// An org.lwjgl.glfw.GLFWImage of the buffer loadIcons returns: `set(w, h, pixels)` (the original points at the
/// NativeImage's pixels; here a copy). `None` in the buffer: an entry never set (zeroed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlfwImage {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

/// zombie.gameStates.MainScreenState.loadResizedWindowIcon: `NativeImage.read(new File("media/ui",
/// fileName).getAbsolutePath(), false)` (`game_dir` is the working directory, `user.dir`, in Java form), then
/// `resize(size, size)`. A file stb cannot open logs NativeImage.read's error line (`"failed to read image %s: %s"`,
/// caller affix "NativeImage.read") and gives the IllegalStateException "Failed to load window icon <name>" (its top
/// frame the original's line 931, MEASURED) as `Ok(Err(..))`. `Err`: what the port does not do (a resize to another
/// size, an undecodable file).
pub fn load_resized_window_icon(
    console: &mut StartupConsole,
    game_dir: &str,
    file_name: &str,
    size: i32,
) -> Result<Result<NativeImage, JavaThrowable>, String> {
    let path =
        format!("{game_dir}{FILE_SEPARATOR}media{FILE_SEPARATOR}ui{FILE_SEPARATOR}{file_name}");
    match NativeImage::read(&path, false) {
        Ok(decoded) => decoded.resize(size, size).map(Ok),
        Err(ReadError::Failed(reason)) => {
            console.error(
                "NativeImage.read",
                &format!("failed to read image {path}: {reason}"),
            );
            Ok(Err(JavaThrowable {
                to_string: format!(
                    "java.lang.IllegalStateException: Failed to load window icon {file_name}"
                ),
                top_frame: "MainScreenState.loadResizedWindowIcon(MainScreenState.java:931)".into(),
            }))
        }
        Err(ReadError::NotPorted(e)) => Err(e),
    }
}

/// zombie.gameStates.MainScreenState.loadIcons: by `os.name.toUpperCase(Locale.ENGLISH)`: containing "WIN" (so also
/// "Darwin") two images, zomboidIcon16.png at 16 and zomboidIcon32.png at 32 into windowIconImage1/2; else containing
/// "MAC" one image, zomboidIcon128.png at 128 (the game's macOS branch, kept literal); else one image,
/// zomboidIcon32.png at 32 into windowIconImage1. An exception inside a branch is printed at Error (caller
/// "MainScreenState.loadIcons", not measured: the icons are in every install) and the buffer is returned as far as it
/// was filled. `Err`: a step the port does not do (see `load_resized_window_icon`). Display.setIcon (GLFW) is not
/// called here.
pub fn load_icons(
    console: &mut StartupConsole,
    game_dir: &str,
    os_name: &str,
    statics: &mut WindowIconImages,
) -> Result<Vec<Option<GlfwImage>>, String> {
    let os = crate::java::to_upper_case(os_name);
    let plan: &[(&str, i32)] = if os.contains("WIN") {
        &[("zomboidIcon16.png", 16), ("zomboidIcon32.png", 32)]
    } else if os.contains("MAC") {
        &[("zomboidIcon128.png", 128)]
    } else {
        &[("zomboidIcon32.png", 32)]
    };
    let mut buffer: Vec<Option<GlfwImage>> = vec![None; plan.len()];
    for (k, &(name, size)) in plan.iter().enumerate() {
        match load_resized_window_icon(console, game_dir, name, size)? {
            Ok(image) => {
                buffer[k] = Some(GlfwImage {
                    width: size,
                    height: size,
                    pixels: image.pixels.clone(),
                });
                if k == 0 {
                    statics.image1 = Some(image);
                } else {
                    statics.image2 = Some(image);
                }
            }
            Err(ex) => {
                console.print_exception(
                    &ex,
                    None,
                    "MainScreenState.loadIcons",
                    StartupLogSeverity::Error,
                );
                break;
            }
        }
    }
    Ok(buffer)
}

/// One graphics card of OSHI's `hardware.getGraphicsCards()` as printSpecs reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecsGpu {
    pub name: String,
    pub vendor: String,
    /// `getVRam()`, bytes
    pub vram: i64,
    pub version_info: String,
}

/// The machine values printSpecs reads (OSHI's SystemInfoFFM, java.io.File's disk space, java.lang.Runtime,
/// System properties): passed in, the port does not query the hardware. `disk` is `None` when the cache dir does not
/// exist (total, free, usable bytes otherwise).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemSpecs {
    pub cpu_name: String,
    pub cpu_vendor: String,
    pub physical_cores: i32,
    pub logical_cores: i32,
    pub memory_total: i64,
    pub baseboard_model: String,
    pub baseboard_manufacturer: String,
    pub gpus: Vec<SpecsGpu>,
    pub disk: Option<(i64, i64, i64)>,
    pub os_name: String,
    pub os_version: String,
    pub os_arch: String,
    pub os_build: String,
    pub jvm_free: i64,
    pub jvm_max: i64,
    pub jvm_total: i64,
}

/// java.util.Formatter over the arguments, which here never fails (the format strings are the original's).
fn jfmt(format: &str, args: &[FormatArg]) -> String {
    crate::java_formatter::format(format, args).unwrap_or_else(|e| format!("{e:?}"))
}

/// `(float) bytes / 1048576.0F` widened to the Double the Formatter prints (a Float argument is printed as
/// `(double) value`).
fn mb(bytes: i64) -> FormatArg {
    FormatArg::Double(f64::from(bytes as f32 / 1_048_576.0_f32))
}

/// `(float) bytes / 1.0737418E9F`, as `mb`.
fn gb(bytes: i64) -> FormatArg {
    FormatArg::Double(f64::from(bytes as f32 / 1.073_741_8E9_f32))
}

/// zombie.gameStates.MainScreenState.printSpecs: `"CPU: %s, vendor: %s, cores: %d, threads: %d%n"` (`%d` of an int
/// without flags is its decimal string).
pub fn specs_cpu_line(name: &str, vendor: &str, cores: i32, threads: i32) -> String {
    format!(
        "CPU: {name}, vendor: {vendor}, cores: {cores}, threads: {threads}{}",
        crate::java::line_separator()
    )
}

/// zombie.gameStates.MainScreenState.printSpecs: `"RAM: %.0f Mb%n"` of `(float) total / 1048576.0F`.
pub fn specs_ram_line(memory_total: i64) -> String {
    jfmt("RAM: %.0f Mb%n", &[mb(memory_total)])
}

/// zombie.gameStates.MainScreenState.printSpecs: `"Base board: %s, vendor: %s%n"`.
pub fn specs_board_line(model: &str, manufacturer: &str) -> String {
    format!(
        "Base board: {model}, vendor: {manufacturer}{}",
        crate::java::line_separator()
    )
}

/// zombie.gameStates.MainScreenState.printSpecs: `"GPU: %s, vendor: %s, video memory: %.0f Mb, driver: %s%n"`.
pub fn specs_gpu_line(gpu: &SpecsGpu) -> String {
    jfmt(
        "GPU: %s, vendor: %s, video memory: %.0f Mb, driver: %s%n",
        &[
            FormatArg::Str(gpu.name.clone()),
            FormatArg::Str(gpu.vendor.clone()),
            mb(gpu.vram),
            FormatArg::Str(gpu.version_info.clone()),
        ],
    )
}

/// zombie.gameStates.MainScreenState.printSpecs: `"Disk info: %.2f Gb, free space: %.2f Gb, usable space: %.2f Gb%n"`.
pub fn specs_disk_line(total: i64, free: i64, usable: i64) -> String {
    jfmt(
        "Disk info: %.2f Gb, free space: %.2f Gb, usable space: %.2f Gb%n",
        &[gb(total), gb(free), gb(usable)],
    )
}

/// zombie.gameStates.MainScreenState.printSpecs: `"OS: %s, version: %s, arch: %s, build: %s%n"`.
pub fn specs_os_line(name: &str, version: &str, arch: &str, build: &str) -> String {
    format!(
        "OS: {name}, version: {version}, arch: {arch}, build: {build}{}",
        crate::java::line_separator()
    )
}

/// zombie.gameStates.MainScreenState.printSpecs: `"JVM (free: %.0f Mb, max: %s Mb, total available: %.0f Mb)%n"`,
/// max being "no limit" for Long.MAX_VALUE, else `"%.0f".formatted((float) max / 1048576.0F)`.
pub fn specs_jvm_line(free: i64, max: i64, total: i64) -> String {
    let max_str = if max == i64::MAX {
        "no limit".to_string()
    } else {
        jfmt("%.0f", &[mb(max)])
    };
    jfmt(
        "JVM (free: %.0f Mb, max: %s Mb, total available: %.0f Mb)%n",
        &[mb(free), FormatArg::Str(max_str), mb(total)],
    )
}

/// zombie.gameStates.MainScreenState.printSpecs: the System.out lines (System.out is DebugType.General's stream then:
/// `println` lines, `printf` text written as is) over the given machine values, in the original's order. The
/// `jna.nosys` property and the UnsatisfiedLinkError/Exception path (OSHI failing) are not modelled.
pub fn print_specs(console: &mut StartupConsole, specs: &SystemSpecs) {
    console.println("===== System specs =====");
    console.print(&specs_cpu_line(
        &specs.cpu_name,
        &specs.cpu_vendor,
        specs.physical_cores,
        specs.logical_cores,
    ));
    console.print(&specs_ram_line(specs.memory_total));
    console.print(&specs_board_line(
        &specs.baseboard_model,
        &specs.baseboard_manufacturer,
    ));
    if specs.gpus.is_empty() {
        console.println("GPU not found!");
    } else {
        for gpu in &specs.gpus {
            console.print(&specs_gpu_line(gpu));
        }
    }
    if let Some((total, free, usable)) = specs.disk {
        console.print(&specs_disk_line(total, free, usable));
    }
    console.print(&specs_os_line(
        &specs.os_name,
        &specs.os_version,
        &specs.os_arch,
        &specs.os_build,
    ));
    console.print(&specs_jvm_line(
        specs.jvm_free,
        specs.jvm_max,
        specs.jvm_total,
    ));
    console.println("========================");
}

/// zombie.gameStates.MainScreenState.wmic: the command it runs as `CMD /C <command>`: `"WMIC " + component + " GET"`
/// then `" " + field` for each, comma-separated. Never called in 42.21 (no caller in the decompiled jar).
pub fn wmic_command(component: &str, get: &[&str]) -> String {
    let mut s = format!("WMIC {component} GET");
    for (i, g) in get.iter().enumerate() {
        s.push(' ');
        s.push_str(g);
        if i < get.len() - 1 {
            s.push(',');
        }
    }
    s
}

/// java.lang.String.split(String) for a one-char literal: no match gives the whole string; otherwise the pieces
/// with the trailing empty ones removed.
fn java_split_char(s: &str, c: char) -> Vec<&str> {
    if !s.contains(c) {
        return vec![s];
    }
    let mut parts: Vec<&str> = s.split(c).collect();
    while parts.last() == Some(&"") {
        parts.pop();
    }
    parts
}

/// `replaceAll(" ( )+", "=")`: every run of two or more spaces becomes one '='.
fn replace_space_runs(s: &str) -> String {
    let b: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == ' ' && b.get(i + 1) == Some(&' ') {
            while b.get(i) == Some(&' ') {
                i += 1;
            }
            out.push('=');
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

/// zombie.gameStates.MainScreenState.wmic, after the process: the command's stdout (`stdout`, decoded as UTF-8 by
/// the InputStreamReader) read line by line and concatenated without separators; each field name removed
/// (`replaceAll(g, "")`: the names are taken literally, regex metacharacters in a name are not ported), trimmed, runs
/// of 2+ spaces to '=', printed (`System.out.println`, the first value returned), split at '='. More parts than
/// fields: `"{ [f1=p0,f2=p1], [f1=p2,f2=p3] }"` over `parts / fields` whole rows; else `"[f1=p0,...]"` over the
/// parts. The original returns "Couldnt get info..." when CMD cannot run (any exception): `WMIC_FAILED`, also the answer for no fields (the division by zero).
pub fn wmic_parse(get: &[&str], stdout: &[u8]) -> (String, String) {
    let decoded = String::from_utf16_lossy(&crate::java::utf8_decode_jdk(stdout));
    let mut data: String = crate::java::buffered_reader_lines(&decoded).concat();
    for g in get {
        if !g.is_empty() {
            data = data.replace(g, "");
        }
    }
    let data = replace_space_runs(crate::java::trim(&data));
    let parts = java_split_char(&data, '=');
    if get.is_empty() && !parts.is_empty() {
        return (data, WMIC_FAILED.to_string());
    }
    let mut s;
    if parts.len() > get.len() {
        s = String::from("{ ");
        let items = parts.len() / get.len();
        for k in 0..items {
            s.push('[');
            for (ix, g) in get.iter().enumerate() {
                let ii = k * get.len() + ix;
                s.push_str(g);
                s.push('=');
                s.push_str(parts[ii]);
                if ix < get.len() - 1 {
                    s.push(',');
                }
            }
            s.push(']');
            if k < items - 1 {
                s.push_str(", ");
            }
        }
        s.push_str(" }");
    } else {
        s = String::from("[");
        for (ixx, p) in parts.iter().enumerate() {
            s.push_str(get[ixx]);
            s.push('=');
            s.push_str(p);
            if ixx < parts.len() - 1 {
                s.push(',');
            }
        }
        s.push(']');
    }
    (data, s)
}

/// zombie.gameStates.MainScreenState.wmic's `catch (Exception)`: the answer when the command does not run.
pub const WMIC_FAILED: &str = "Couldnt get info...";

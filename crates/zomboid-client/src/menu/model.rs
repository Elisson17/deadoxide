#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn letterbox_ignores_margins_and_maps_center() {
        let layout = Layout::new(1280, 1024);
        assert_eq!(layout.point(640.0, 10.0), None);
        assert_eq!(layout.point(640.0, 512.0), Some((960.0, 540.0)));
        assert_eq!(Layout::new(0, 0).point(0.0, 0.0), None);
    }
    #[test]
    fn unavailable_action_does_not_start_game() {
        let mut model = Model::default();
        model.selected = Some(0);
        assert_eq!(model.activate(), None);
        assert_eq!(model.page, Page::Main);
    }
    #[test]
    fn keyboard_skips_disabled_and_wraps() {
        let mut model = Model::default();
        model.navigate(1);
        assert_eq!(model.selected, Some(4));
        model.navigate(-1);
        assert_eq!(model.selected, Some(9));
        assert_eq!(model.activate(), None);
        assert_eq!(model.page, Page::Quit);
        model.back();
        assert_eq!(model.page, Page::Main);
    }
    #[test]
    fn quit_requires_confirmation() {
        let mut model = Model::default();
        model.back();
        assert_eq!(model.page, Page::Quit);
        assert_eq!(model.selected, Some(0));
        assert_eq!(model.activate(), None);
        assert_eq!(model.page, Page::Main);
        model.back();
        model.selected = Some(1);
        assert_eq!(model.activate(), Some(Action::Exit));
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Main,
    Options,
    Credits,
    Quit,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Exit,
    Explore,
    Fullscreen,
    Language,
}
pub struct Row {
    pub key: &'static str,
    pub enabled: bool,
}
pub struct Model {
    pub page: Page,
    pub selected: Option<usize>,
}
impl Default for Model {
    fn default() -> Self {
        Self {
            page: Page::Main,
            selected: None,
        }
    }
}
impl Model {
    /// MainScreen.lua: initial menu order, without unsupported save discovery.
    pub fn rows(&self) -> Vec<Row> {
        let rows: &[(&str, bool)] = match self.page {
            Page::Main => &[
                ("UI_mainscreen_tutorial", false),
                ("UI_mainscreen_solo", false),
                ("UI_mainscreen_multiplayer", false),
                ("UI_mainscreen_coop", false),
                ("UI_mainscreen_option", true),
                ("UI_mainscreen_mods", false),
                ("UI_mainscreen_workshop", false),
                ("port_credits", true),
                ("port_explore", true),
                ("UI_mainscreen_exit", true),
            ],
            Page::Options => &[
                ("port_language", true),
                ("port_fullscreen", true),
                ("port_back", true),
            ],
            Page::Credits => &[("port_back", true)],
            Page::Quit => &[("port_cancel", true), ("port_quit", true)],
        };
        rows.iter()
            .map(|&(key, enabled)| Row { key, enabled })
            .collect()
    }
    pub fn navigate(&mut self, direction: i32) {
        let rows = self.rows();
        let n = rows.len() as i32;
        let mut i = self
            .selected
            .map(|i| i as i32)
            .unwrap_or(if direction > 0 { -1 } else { 0 });
        for _ in 0..n {
            i = (i + direction).rem_euclid(n);
            if rows[i as usize].enabled {
                self.selected = Some(i as usize);
                break;
            }
        }
    }
    pub fn activate(&mut self) -> Option<Action> {
        let i = self.selected?;
        if !self.rows().get(i)?.enabled {
            return None;
        }
        match (self.page, i) {
            (Page::Main, 4) => self.open(Page::Options),
            (Page::Main, 7) => self.open(Page::Credits),
            (Page::Main, 8) => return Some(Action::Explore),
            (Page::Main, 9) => self.open(Page::Quit),
            (Page::Options, 0) => return Some(Action::Language),
            (Page::Options, 1) => return Some(Action::Fullscreen),
            (Page::Quit, 1) => return Some(Action::Exit),
            _ => self.open(Page::Main),
        }
        None
    }
    fn open(&mut self, page: Page) {
        self.page = page;
        self.selected = if page == Page::Main { None } else { Some(0) };
    }
    pub fn back(&mut self) {
        self.open(if self.page == Page::Main {
            Page::Quit
        } else {
            Page::Main
        });
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let start = self.row_y();
        if !(100.0..760.0).contains(&x) || y < start {
            return None;
        }
        let i = ((y - start) / 48.0) as usize;
        (i < self.rows().len() && (y - start) % 48.0 < 38.0).then_some(i)
    }
    pub fn row_y(&self) -> f32 {
        match self.page {
            Page::Credits => 700.0,
            // Leave room for the page subtitle drawn at y=420.
            Page::Quit | Page::Options => 480.0,
            Page::Main => 420.0,
        }
    }
}
/// A fixed 1920x1080 UI canvas, letterboxed inside the physical window.
#[derive(Clone, Copy)]
pub struct Layout {
    pub scale: f32,
    pub x: f32,
    pub y: f32,
}
impl Layout {
    pub fn new(w: u32, h: u32) -> Self {
        let scale = (w as f32 / 1920.0).min(h as f32 / 1080.0);
        Self {
            scale,
            x: (w as f32 - 1920.0 * scale) / 2.0,
            y: (h as f32 - 1080.0 * scale) / 2.0,
        }
    }
    pub fn point(&self, x: f64, y: f64) -> Option<(f32, f32)> {
        if self.scale <= 0.0 {
            return None;
        }
        let x = (x as f32 - self.x) / self.scale;
        let y = (y as f32 - self.y) / self.scale;
        ((0.0..1920.0).contains(&x) && (0.0..1080.0).contains(&y)).then_some((x, y))
    }
}

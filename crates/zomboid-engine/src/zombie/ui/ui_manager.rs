//! zombie.ui.UIManager: the static lists of top-level UI elements the Lua UI adds and removes. `update` (which moves
//! `toAdd`/`toRemove` into `UI`) and rendering run once per frame; no frame runs headless.
use std::rc::Rc;

use super::ui_element::list_remove;
use crate::se::krka::kahlua::vm::object::Userdata;

/// UIManager's element lists (UIElementInterface objects, by identity).
pub struct UIManager {
    /// `UI`
    pub ui: Vec<Rc<dyn Userdata>>,
    /// `toAdd`
    pub to_add: Vec<Rc<dyn Userdata>>,
    /// `toRemove`
    pub to_remove: Vec<Rc<dyn Userdata>>,
    /// `black` (getBlack/setBlack): "black.png", set by the first render
    pub black: Option<crate::zombie::core::textures::texture::TextureRef>,
    /// `showPausedMessage` (true: read by render's paused message, which no menu frame reaches)
    pub show_paused_message: bool,
    /// `suspend` (TISLogoState sets it while the logos show: update and render then do nothing)
    pub suspend: bool,
    /// `lastMouseX`, `lastMouseY`
    pub last_mouse_x: i32,
    pub last_mouse_y: i32,
    /// `uiRenderTimeMS`, `uiRenderIntervalMS` (set by render from System.currentTimeMillis)
    pub ui_render_time_ms: i64,
    pub ui_render_interval_ms: i64,
    /// UITransition's clock statics (UpdateAll runs inside render)
    pub transition_clock: super::ui_transition::TransitionClock,
    /// `toTop`, as the desktop Lua UI runtime (`lua::ui_runtime`, from upstream) keeps it. The menu path
    /// (exposed_ui's bringToTop, `lua::ui_input`) reads the ArrayList the exposer published as `UIManager.toTop`
    /// instead; the two are not unified yet.
    pub to_top: Vec<Rc<dyn Userdata>>,
    /// zombie.ui.UIElement.stencilLevel (a static of UIElement, kept with the UI statics; 0 at class load)
    pub stencil_level: i32,
    /// `playerInventoryUI`, `playerLootUI` (setPlayerInventory; read by isMouseOverInventory, NOT PORTED on this
    /// path). The desktop's live Lua UI keeps its own pair in `lua::ui_runtime`.
    pub player_inventory_ui: Option<Rc<dyn Userdata>>,
    pub player_loot_ui: Option<Rc<dyn Userdata>>,
    /// `playerInventoryTooltip`, `playerLootTooltip` (setPlayerInventoryTooltip)
    pub player_inventory_tooltip: Option<Rc<dyn Userdata>>,
    pub player_loot_tooltip: Option<Rc<dyn Userdata>>,
}

impl Default for UIManager {
    fn default() -> Self {
        UIManager {
            ui: Vec::new(),
            to_add: Vec::new(),
            to_remove: Vec::new(),
            black: None,
            show_paused_message: true,
            suspend: false,
            last_mouse_x: 0,
            last_mouse_y: 0,
            ui_render_time_ms: 0,
            ui_render_interval_ms: 0,
            transition_clock: Default::default(),
            to_top: Vec::new(),
            stencil_level: 0,
            player_inventory_ui: None,
            player_loot_ui: None,
            player_inventory_tooltip: None,
            player_loot_tooltip: None,
        }
    }
}

impl UIManager {
    /// zombie.ui.UIManager.getBlack
    pub fn get_black(&self) -> Option<crate::zombie::core::textures::texture::TextureRef> {
        self.black.clone()
    }

    /// zombie.ui.UIManager.setBlack
    pub fn set_black(&mut self, black: Option<crate::zombie::core::textures::texture::TextureRef>) {
        self.black = black;
    }

    /// zombie.ui.UIManager.AddUI: moved to the end of `toRemove` and of `toAdd` (update removes it from UI, then adds
    /// it last).
    pub fn add_ui(&mut self, el: &Rc<dyn Userdata>) {
        list_remove(&mut self.to_remove, el);
        self.to_remove.push(el.clone());
        list_remove(&mut self.to_add, el);
        self.to_add.push(el.clone());
    }

    /// zombie.ui.UIManager.RemoveElement
    pub fn remove_element(&mut self, el: &Rc<dyn Userdata>) {
        list_remove(&mut self.to_add, el);
        list_remove(&mut self.to_remove, el);
        self.to_remove.push(el.clone());
    }

    /// zombie.ui.UIManager.clearArrays
    pub fn clear_arrays(&mut self) {
        self.to_add.clear();
        self.to_remove.clear();
        self.ui.clear();
    }
}

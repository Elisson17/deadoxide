//! zombie.input.Mouse: the statics the UI reads, the cursor position in UI pixels (`x`, `y`: getXA/getYA) and the
//! button states of this update and the last one (`buttonDownStates`, `buttonPrevStates`). The host feeds them
//! (`set`) in place of Mouse.update's GLFW poll. `now_ms` is the host's clock for the double-click test
//! (UIManager.isDoubleClick reads System.currentTimeMillis): outside the simulation core.
#[derive(Clone, Debug, Default)]
pub struct Mouse {
    pub x: i32,
    pub y: i32,
    pub down: [bool; 8],
    pub prev: [bool; 8],
    pub now_ms: i64,
}

impl Mouse {
    /// Mouse.update: the last states become the previous ones, then the new position and states.
    pub fn set(&mut self, x: i32, y: i32, down: [bool; 8], now_ms: i64) {
        self.prev = self.down;
        self.down = down;
        self.x = x;
        self.y = y;
        self.now_ms = now_ms;
    }

    /// Mouse.getButtonCount (GLFW's 8 buttons)
    pub fn get_button_count(&self) -> usize {
        self.down.len()
    }

    /// Mouse.isButtonDown
    pub fn is_button_down(&self, n: usize) -> bool {
        self.down[n]
    }

    /// Mouse.isButtonPressed
    pub fn is_button_pressed(&self, n: usize) -> bool {
        !self.prev[n] && self.down[n]
    }

    /// Mouse.isButtonReleased
    pub fn is_button_released(&self, n: usize) -> bool {
        self.prev[n] && !self.down[n]
    }
}

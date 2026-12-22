//! zombie.iso.PlayerCamera of player 0: where the picture's corner is, and how far aiming or the pan key moves it.
//! NOT PORTED: the pan while driving, the controller's, and `fixJigglyModels*` (a correction below one pixel).
use crate::zombie::iso::vector2::Vector2;

/// IsoCamera.playerOffsetY
const PLAYER_OFFSET_Y: i32 = -56;

/// Which branch of `update` moves the camera.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pan {
    /// `returnToCenter`
    #[default]
    None,
    /// The key "PanCamera"
    Key,
    /// `getOptionPanCameraWhileAiming`: the player aims and the pointer is not over the inventory
    Aim,
}

#[derive(Clone, Debug)]
pub struct PlayerCamera {
    pub off_x: f32,
    pub off_y: f32,
    pub right_click_x: f32,
    pub right_click_y: f32,
    right_click_target_x: f32,
    right_click_target_y: f32,
    right_click_xf: f32,
    right_click_yf: f32,
    pub zoom: f32,
    pan_time: i64,
}

impl Default for PlayerCamera {
    fn default() -> Self {
        PlayerCamera {
            off_x: 0.0,
            off_y: 0.0,
            right_click_x: 0.0,
            right_click_y: 0.0,
            right_click_target_x: 0.0,
            right_click_target_y: 0.0,
            right_click_xf: 0.0,
            right_click_yf: 0.0,
            zoom: 0.0,
            pan_time: -1,
        }
    }
}

/// zombie.core.math.PZMath.step
fn step(from: f32, to: f32, delta: f32) -> f32 {
    let v = from + delta;
    if from > to {
        if v > to {
            v
        } else {
            to
        }
    } else if from < to {
        if v > to {
            to
        } else {
            v
        }
    } else {
        from
    }
}

/// IsoUtils.XToScreen
fn x_to_screen(x: f32, y: f32) -> f32 {
    let mut sx = 0.0f32;
    sx += x * 64.0;
    sx - y * 64.0
}

/// IsoUtils.YToScreen, screenZ 0
fn y_to_screen(x: f32, y: f32, z: f32) -> f32 {
    let mut sy = 0.0f32;
    sy += y * 32.0;
    sy += x * 32.0;
    sy + (0.0 - z) * 192.0
}

impl PlayerCamera {
    /// zombie.iso.PlayerCamera.center: the character in the middle of the offscreen buffer. `getOffsetY()` and
    /// `deferedX/Y` are 0 for the player.
    pub fn center(&mut self, (x, y, z): (f32, f32, f32), screen: (i32, i32), zoom: f32) {
        let offscreen = |v: i32| ((v as f32 * zoom * 1.0) as i32) as f32;
        let mut off_x = x_to_screen(x, y);
        let mut off_y = y_to_screen(x, y, z);
        off_x -= offscreen(screen.0) / 2.0;
        off_y -= offscreen(screen.1) / 2.0;
        off_y -= 0.0 * 1.5;
        off_y += PLAYER_OFFSET_Y as f32;
        (self.off_x, self.off_y) = (off_x, off_y);
    }

    /// zombie.iso.PlayerCamera.update. `now`: System.currentTimeMillis.
    pub fn update(
        &mut self,
        character: (f32, f32, f32),
        screen: (i32, i32),
        zoom: f32,
        mouse: (i32, i32),
        pan: Pan,
        now: i64,
    ) {
        self.center(character, screen, zoom);
        let pan_speed = 110.0f32;
        let mut mult = if (self.pan_time as f32) < 0.0 {
            1.0
        } else {
            (now - self.pan_time) as f32 / 1000.0 * pan_speed
        };
        mult = 1.0 / mult;
        self.pan_time = now;
        if pan == Pan::None {
            self.return_to_center(1.0 / (16.0 * mult));
        } else {
            let (w, h) = screen;
            let mut dif_x = mouse.0 as f32 - (0.0 + w as f32 / 2.0);
            let mut dif_y = mouse.1 as f32 - (0.0 + h as f32 / 2.0);
            let mut screen_ratio;
            if w > h {
                screen_ratio = h as f32 / w as f32;
                dif_x *= screen_ratio;
            } else {
                screen_ratio = w as f32 / h as f32;
                dif_y *= screen_ratio;
            }
            screen_ratio *= w as f32 / 1366.0;
            let least = w.min(h) as f32;
            let mut v = Vector2 { x: dif_x, y: dif_y };
            let speed = if pan == Pan::Key {
                v.set_length(v.get_length().min(least / 2.0));
                dif_x = v.x / screen_ratio;
                dif_y = v.y / screen_ratio;
                2.0
            } else {
                let screen_dim = least / 6.0;
                let min_pan = least / 2.0 - screen_dim;
                if v.get_length() < min_pan {
                    dif_y = 0.0;
                    dif_x = 0.0;
                } else {
                    v.set_length(v.get_length().min(least / 2.0) - min_pan);
                    dif_x = v.x / screen_ratio;
                    dif_y = v.y / screen_ratio;
                }
                7.0
            };
            self.right_click_target_x = dif_x * speed;
            self.right_click_target_y = dif_y * speed;
            mult /= 0.5 * zoom;
            let (tx, ty) = (self.right_click_target_x, self.right_click_target_y);
            let (fx, fy) = (self.right_click_xf, self.right_click_yf);
            self.right_click_xf = step(fx, tx, (tx - fx) / (80.0 * mult));
            self.right_click_yf = step(fy, ty, (ty - fy) / (80.0 * mult));
            self.right_click_x = (self.right_click_xf as i32) as f32;
            self.right_click_y = (self.right_click_yf as i32) as f32;
        }
        self.zoom = zoom;
    }

    /// zombie.iso.PlayerCamera.returnToCenter
    fn return_to_center(&mut self, mult: f32) {
        self.right_click_target_x = 0.0;
        self.right_click_target_y = 0.0;
        let (tx, ty) = (self.right_click_target_x, self.right_click_target_y);
        if tx != self.right_click_x || ty != self.right_click_y {
            let (fx, fy) = (self.right_click_xf, self.right_click_yf);
            self.right_click_xf = step(fx, tx, (tx - fx) * mult);
            self.right_click_yf = step(fy, ty, (ty - fy) * mult);
            self.right_click_x = (self.right_click_xf as i32) as f32;
            self.right_click_y = (self.right_click_yf as i32) as f32;
            if (tx - self.right_click_xf).abs() < 0.001 {
                self.right_click_x = (tx as i32) as f32;
                self.right_click_xf = self.right_click_x;
            }
            if (ty - self.right_click_yf).abs() < 0.001 {
                self.right_click_y = (ty as i32) as f32;
                self.right_click_yf = self.right_click_y;
            }
        }
    }

    /// zombie.iso.PlayerCamera.getOffX
    pub fn get_off_x(&self) -> f32 {
        ((self.off_x + self.right_click_x) as i32) as f32
    }

    /// zombie.iso.PlayerCamera.getOffY
    pub fn get_off_y(&self) -> f32 {
        ((self.off_y + self.right_click_y) as i32) as f32
    }

    /// zombie.iso.PlayerCamera.XToIso
    pub fn x_to_iso(&self, screen_x: f32, screen_y: f32, floor: f32) -> f32 {
        let px = (screen_x as i32) as f32 + self.get_off_x();
        let py = (screen_y as i32) as f32 + self.get_off_y();
        let tx = (px + 2.0 * py) / 128.0;
        tx + 3.0 * floor
    }

    /// zombie.iso.PlayerCamera.YToIso
    pub fn y_to_iso(&self, screen_x: f32, screen_y: f32, floor: f32) -> f32 {
        let px = (screen_x as i32) as f32 + self.get_off_x();
        let py = (screen_y as i32) as f32 + self.get_off_y();
        let ty = (px - 2.0 * py) / -128.0;
        ty + 3.0 * floor
    }

    /// zombie.Lua.LuaManager.GlobalObject.isoToScreenX, `fixJigglyModelsSquareX/Y` 0
    pub fn iso_to_screen_x(&self, x: f32, y: f32) -> f32 {
        let mut ret = x_to_screen(x + 0.0, y + 0.0) - self.get_off_x();
        ret /= self.zoom;
        0.0 + ret
    }

    /// zombie.Lua.LuaManager.GlobalObject.isoToScreenY
    pub fn iso_to_screen_y(&self, x: f32, y: f32, z: f32) -> f32 {
        let mut ret = y_to_screen(x + 0.0, y + 0.0, z) - self.get_off_y();
        ret /= self.zoom;
        0.0 + ret
    }
}

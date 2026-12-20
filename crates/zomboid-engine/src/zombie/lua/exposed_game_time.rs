//! zombie.GameTime as a Lua value: `GameTime.instance` (the field initialiser `new GameTime()`; nothing replaces it
//! before a game starts), what `getGameTime()` and `GameTime.getInstance()` return, and MainScreenState.getInstance
//! (`instance`: null until MainScreenState.enter). Same conventions as `exposed_methods`.
use std::cell::RefCell;
use std::rc::Rc;

use super::exposed_methods::{hash, ret, ret_float, ud, want_args, with_this};
use super::exposer::{class_named, Imp, JavaStatics};
use crate::se::krka::kahlua::vm::object::{JavaClass, Object, Userdata};
use crate::zombie::game_time::GameTime;

const GAME_TIME: &str = "zombie.GameTime";

/// zombie.GameTime as a Lua value.
#[derive(Default)]
pub struct GameTimeObject(pub RefCell<GameTime>);

impl Userdata for GameTimeObject {
    fn class(&self) -> &'static JavaClass {
        class_named(GAME_TIME)
    }
    fn java_to_string(&self) -> String {
        format!("{GAME_TIME}@{:x}", hash(self))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// The singletons this module makes (`GameTime.instance`).
pub fn make_singleton(class: &str) -> Option<Object> {
    (class == GAME_TIME).then(|| ud(Rc::new(GameTimeObject::default())))
}

/// Runs `f` on `GameTime.instance`'s state.
fn with_game_time(s: &Rc<JavaStatics>, f: impl FnOnce(&mut GameTime)) {
    if let Object::Userdata(u) = instance(s) {
        if let Some(g) = u.as_any().downcast_ref::<GameTimeObject>() {
            f(&mut g.0.borrow_mut());
        }
    }
}

fn instance(s: &Rc<JavaStatics>) -> Object {
    super::exposed_methods::singleton(s, class_named(GAME_TIME))
}

/// The global functions this module owns.
pub fn global(name: &str) -> Option<Imp> {
    Some(match name {
        // LuaManager.GlobalObject.getGameTime: `GameTime.instance`
        "getGameTime" => |s, _, cf, n| {
            want_args(n, false, 0)?;
            ret(cf, instance(s))
        },
        // LuaManager.GlobalObject.isGamePaused: GameTime.isGamePaused, the speed controls' state
        "isGamePaused" => |s, _, cf, n| {
            want_args(n, false, 0)?;
            let p = super::exposed_ui::ui_manager(s).borrow().speed.is_game_paused();
            ret(cf, Object::Boolean(p))
        },
        // LuaManager.GlobalObject.setGameSpeed: `UIManager.getSpeedControls().SetCurrentGameSpeed(newSpeed)`, nothing
        // without speed controls
        "setGameSpeed" => |s, _, cf, n| {
            want_args(n, false, 1)?;
            let speed = super::exposed_methods::int_arg(cf, 0)?;
            let m = {
                let mut ui = super::exposed_ui::ui_manager(s).borrow_mut();
                if !ui.speed.exists {
                    return Ok(0);
                }
                ui.speed.set_current_game_speed(speed);
                ui.speed.multiplier
            };
            // GameTime.instance.setMultiplier
            with_game_time(s, |g| g.multiplier = m);
            Ok(0)
        },
        _ => return None,
    })
}

/// The static methods this module owns.
pub fn static_method(class: &str, name: &str) -> Option<Imp> {
    Some(match (class, name) {
        // zombie.GameTime.getInstance: `instance`
        (GAME_TIME, "getInstance") => |s, _, cf, n| {
            want_args(n, false, 0)?;
            ret(cf, instance(s))
        },
        // zombie.GameTime.isGamePaused: `speedControls != null && getCurrentGameSpeed() == 0`
        (GAME_TIME, "isGamePaused") => |s, _, cf, n| {
            want_args(n, false, 0)?;
            let p = super::exposed_ui::ui_manager(s).borrow().speed.is_game_paused();
            ret(cf, Object::Boolean(p))
        },
        // zombie.gameStates.MainScreenState.getInstance: `instance`, set at the end of MainScreenState.enter
        ("zombie.gameStates.MainScreenState", "getInstance") => |s, _, cf, n| {
            want_args(n, false, 0)?;
            let o = s.main_screen_state.borrow().clone();
            ret(cf, o)
        },
        _ => return None,
    })
}

/// The instance methods this module owns.
pub fn instance_method(class: &str, name: &str) -> Option<Imp> {
    Some(match (class, name) {
        // zombie.GameTime.getMultiplier: not a server or a client, and no IsoPlayer before a game starts, so not the
        // sleeping branch: multiplier, fps multiplier, bias, per-object multiplier and getSlomoMultiplier
        // (DebugOptions' slow motion: 1 with no debug option set) times 0.8 (zombie::game_time)
        (GAME_TIME, "getMultiplier") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let m = with_this!(cf, GameTimeObject, g, g.0.borrow().get_multiplier());
            ret_float(cf, m)
        },
        _ => return None,
    })
}

/// zombie.gameStates.MainScreenState as a Lua value (the state object `MainScreenState.instance` holds; none of its
/// methods is ported).
#[derive(Default)]
pub struct MainScreenStateObject;

impl Userdata for MainScreenStateObject {
    fn class(&self) -> &'static JavaClass {
        class_named("zombie.gameStates.MainScreenState")
    }
    fn java_to_string(&self) -> String {
        format!("zombie.gameStates.MainScreenState@{:x}", hash(self))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

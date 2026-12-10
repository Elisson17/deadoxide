//! zombie.worldMap.UIWorldMap and its UIWorldMapV3 API object as Lua values (zombie::world_map::ui_world_map): the
//! constructor, UIWorldMap's own methods the menu calls and the API's renderer options. UIElement's methods on a
//! UIWorldMap are `exposed_ui`'s. Same conventions as `exposed_methods`.
use std::rc::Rc;

use super::exposed_methods::{
    bool_arg, ret, ret_bool, ret_int, string_arg, ud, want_args, with_this,
};
use super::exposer::{Fail, Imp};
use crate::se::krka::kahlua::vm::coroutine::FrameRef;
use crate::se::krka::kahlua::vm::object::{Object, Throwable};
use crate::zombie::world_map::ui_world_map::{UIWorldMapObject, UIWorldMapV3Object};

const UI_WORLD_MAP: &str = "zombie.worldMap.UIWorldMap";
const UI_WORLD_MAP_V3: &str = "zombie.worldMap.UIWorldMapV3";

/// The static methods this module owns.
pub fn static_method(class: &str, name: &str) -> Option<Imp> {
    Some(match (class, name) {
        // zombie.worldMap.UIWorldMap(KahluaTable), its only constructor
        (UI_WORLD_MAP, "new") => |_, _, cf, n| {
            let table = match (n, cf.get(0)) {
                (1, Object::Nil) => None,
                (1, Object::Table(t)) => Some(t),
                _ => {
                    return Err(Fail::Lua(Throwable::runtime(
                        "not ported: UIWorldMap.new with these arguments",
                    )))
                }
            };
            ret(cf, ud(UIWorldMapObject::new(table)))
        },
        _ => return None,
    })
}

/// The UIWorldMap the API object is over (it lives as long as the map: the map holds it).
fn api_ui(cf: &FrameRef) -> Result<Rc<UIWorldMapObject>, Fail> {
    with_this!(
        cf,
        UIWorldMapV3Object,
        a,
        a.ui.upgrade().ok_or_else(super::exposed_methods::npe)
    )
}

/// The instance methods this module owns.
pub fn instance_method(class: &str, name: &str) -> Option<Imp> {
    Some(match (class, name) {
        // zombie.worldMap.UIWorldMap.getAPI / getAPIv3: the `apiV3` field
        (UI_WORLD_MAP, "getAPI" | "getAPIv3") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let api = with_this!(cf, UIWorldMapObject, m, m.api_v3.clone());
            ret(cf, ud(api))
        },
        // zombie.worldMap.UIWorldMap.isMapEditor / setMapEditor
        (UI_WORLD_MAP, "isMapEditor") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let b = with_this!(cf, UIWorldMapObject, m, m.map.borrow().map_editor);
            ret_bool(cf, b)
        },
        (UI_WORLD_MAP, "setMapEditor") => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let b = bool_arg(cf, 1)?;
            with_this!(cf, UIWorldMapObject, m, m.map.borrow_mut().map_editor = b);
            Ok(0)
        },
        // zombie.worldMap.UIWorldMap.setDoStencil
        (UI_WORLD_MAP, "setDoStencil") => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let b = bool_arg(cf, 1)?;
            with_this!(cf, UIWorldMapObject, m, m.map.borrow_mut().do_stencil = b);
            Ok(0)
        },
        // zombie.worldMap.UIWorldMapV1.setBoolean: `renderer.setBoolean(name, value)`
        (UI_WORLD_MAP_V3, "setBoolean") => |_, _, cf, n| {
            want_args(n, true, 2)?;
            let name = string_arg(cf, 1)?;
            let value = bool_arg(cf, 2)?;
            let ui = api_ui(cf)?;
            if let Some(name) = name {
                ui.map.borrow_mut().renderer.set_boolean(&name, value);
            }
            Ok(0)
        },
        // zombie.worldMap.UIWorldMapV1.getBoolean: `renderer.getBoolean(name)`
        (UI_WORLD_MAP_V3, "getBoolean") => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let name = string_arg(cf, 1)?;
            let ui = api_ui(cf)?;
            let b = match name {
                Some(name) => ui.map.borrow_mut().renderer.get_boolean(&name),
                None => false,
            };
            ret_bool(cf, b)
        },
        // The stock spawn selection menu only needs map counts to decide whether to reset its preview.
        // Map layers and image pyramids are not rendered by this runtime yet.
        (UI_WORLD_MAP_V3, "clearData" | "clearImages" | "endDirectoryData" | "resetView") => {
            |_, _, _, n| {
                want_args(n, true, 0)?;
                Ok(0)
            }
        }
        (UI_WORLD_MAP_V3, "addData" | "addImages" | "addImagePyramid") => |_, _, _, n| {
            want_args(n, true, 1)?;
            Ok(0)
        },
        (UI_WORLD_MAP_V3, "setBoundsInSquares") => |_, _, _, n| {
            want_args(n, true, 4)?;
            Ok(0)
        },
        (UI_WORLD_MAP_V3, "getDataCount" | "getImagesCount") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            ret_int(cf, 0)
        },
        (UI_WORLD_MAP_V3, "getImagePyramidWidthInSquares" | "getImagePyramidHeightInSquares") => {
            |_, _, cf, n| {
                want_args(n, true, 1)?;
                ret_int(cf, 0)
            }
        }
        (UI_WORLD_MAP_V3, "isDataLoaded") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            ret_bool(cf, false)
        },
        _ => return None,
    })
}

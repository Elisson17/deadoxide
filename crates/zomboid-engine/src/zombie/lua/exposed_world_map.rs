//! zombie.worldMap.UIWorldMap and its UIWorldMapV3 API object as Lua values (zombie::world_map::ui_world_map): the
//! constructor, UIWorldMap's own methods the menu calls and the API's renderer options. UIElement's methods on a
//! UIWorldMap are `exposed_ui`'s. Same conventions as `exposed_methods`.
use std::rc::Rc;

use super::exposed_methods::{
    bool_arg, float_arg, int_arg, ret, ret_bool, ret_float, ret_int, string_arg, ud, want_args,
    with_this,
};
use super::exposer::{Fail, Imp, JavaStatics};
use crate::se::krka::kahlua::vm::coroutine::FrameRef;
use crate::se::krka::kahlua::vm::object::{Object, Throwable};
use crate::zombie::util::string_utils;
use crate::zombie::world_map::ui_world_map::{UIWorldMapObject, UIWorldMapV3Object, UiRect};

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

/// The map's place for the API's setMap: `getAbsoluteX/Y()` and `getWidth/Height()`.
fn ui_rect(ui: &UIWorldMapObject) -> UiRect {
    let e = ui.element.0.borrow();
    let (width, height) = (f64::from(e.width), f64::from(e.height));
    drop(e);
    UiRect {
        abs_x: crate::zombie::ui::ui_element::get_absolute_x(&ui.element),
        abs_y: crate::zombie::ui::ui_element::get_absolute_y(&ui.element),
        width,
        height,
    }
}

/// `ZomboidFileSystem.instance.getString(name)` (the absolute path, else `name` itself) and whether
/// `Files.exists(Paths.get(that))` holds, as WorldMapData.getOrCreateData and WorldMapImages.getOrCreateWithFileName
/// test it. Without a client startup nothing exists.
fn world_map_file(s: &Rc<JavaStatics>, name: &str) -> (String, bool) {
    let Some(client) = s.state.client.borrow().clone() else {
        return (name.to_owned(), false);
    };
    let abs = client.fs.get_string_or(name).to_owned();
    let exists = crate::vfs::exists(&client.fs.open_path(&abs));
    (abs, exists)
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
        // zombie.worldMap.UIWorldMapV1.clearData / endDirectoryData / clearImages: WorldMap's lists.
        // PLACEHOLDER: the data files and the image pyramids are only listed (no parse, no render); the view
        // (`resetView`) is not ported.
        (UI_WORLD_MAP_V3, "clearData") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            api_ui(cf)?.map.borrow_mut().clear_data();
            Ok(0)
        },
        (UI_WORLD_MAP_V3, "endDirectoryData") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            api_ui(cf)?.map.borrow_mut().end_directory_data();
            Ok(0)
        },
        (UI_WORLD_MAP_V3, "clearImages") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            api_ui(cf)?.map.borrow_mut().clear_images();
            Ok(0)
        },
        // zombie.worldMap.UIWorldMapV1.resetView
        (UI_WORLD_MAP_V3, "resetView") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            api_ui(cf)?.map.borrow_mut().api_reset_view();
            Ok(0)
        },
        // zombie.worldMap.UIWorldMapV1.centerOn / moveView / zoomAt / setZoom / setMaxZoom (V3)
        (UI_WORLD_MAP_V3, "centerOn") => |_, _, cf, n| {
            want_args(n, true, 2)?;
            let (x, y) = (float_arg(cf, 1)?, float_arg(cf, 2)?);
            api_ui(cf)?.map.borrow_mut().api_center_on(x, y);
            Ok(0)
        },
        (UI_WORLD_MAP_V3, "moveView") => |_, _, cf, n| {
            want_args(n, true, 2)?;
            let (x, y) = (float_arg(cf, 1)?, float_arg(cf, 2)?);
            api_ui(cf)?.map.borrow_mut().api_move_view(x, y);
            Ok(0)
        },
        (UI_WORLD_MAP_V3, "zoomAt") => |_, _, cf, n| {
            want_args(n, true, 3)?;
            let (x, y, d) = (float_arg(cf, 1)?, float_arg(cf, 2)?, float_arg(cf, 3)?);
            api_ui(cf)?.map.borrow_mut().api_zoom_at(x, y, d);
            Ok(0)
        },
        (UI_WORLD_MAP_V3, "setZoom") => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let z = float_arg(cf, 1)?;
            api_ui(cf)?.map.borrow_mut().api_set_zoom(z);
            Ok(0)
        },
        (UI_WORLD_MAP_V3, "setMaxZoom") => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let z = float_arg(cf, 1)?;
            api_ui(cf)?.map.borrow_mut().renderer.set_max_zoom(z);
            Ok(0)
        },
        // zombie.worldMap.UIWorldMapV3.transitionTo (its start is System.currentTimeMillis)
        (UI_WORLD_MAP_V3, "transitionTo") => |s, _, cf, n| {
            want_args(n, true, 3)?;
            let (x, y, z) = (float_arg(cf, 1)?, float_arg(cf, 2)?, float_arg(cf, 3)?);
            let now = s.platform.current_time_millis.get();
            api_ui(cf)?.map.borrow_mut().api_transition_to(x, y, z, now);
            Ok(0)
        },
        // zombie.worldMap.UIWorldMapV1's view getters
        (UI_WORLD_MAP_V3, "getZoomF") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = api_ui(cf)?.map.borrow().api_get_zoom_f();
            ret_float(cf, v)
        },
        (UI_WORLD_MAP_V3, "getWorldScale") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = api_ui(cf)?.map.borrow().api_get_world_scale();
            ret_float(cf, v)
        },
        (UI_WORLD_MAP_V3, "getBaseZoom") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = api_ui(cf)?.map.borrow().api_get_base_zoom();
            ret_float(cf, v)
        },
        (UI_WORLD_MAP_V3, "getCenterWorldX") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = api_ui(cf)?.map.borrow().renderer.view.center_world_x;
            ret_float(cf, v)
        },
        (UI_WORLD_MAP_V3, "getCenterWorldY") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = api_ui(cf)?.map.borrow().renderer.view.center_world_y;
            ret_float(cf, v)
        },
        // zombie.worldMap.UIWorldMapV1.uiToWorldX/Y(uiX, uiY) and (uiX, uiY, zoomF, centerWorldX, centerWorldY)
        (UI_WORLD_MAP_V3, "uiToWorldX") => |_, _, cf, n| {
            let ui = api_ui(cf)?;
            let map = ui.map.borrow();
            let v = if n == 3 {
                let (x, y) = (float_arg(cf, 1)?, float_arg(cf, 2)?);
                map.api_ui_to_world_x(x, y)
            } else {
                want_args(n, true, 5)?;
                let (x, y, z) = (float_arg(cf, 1)?, float_arg(cf, 2)?, float_arg(cf, 3)?);
                let c = float_arg(cf, 4)?;
                map.api_ui_to_world_x5(x, y, z, c)
            };
            ret_float(cf, v)
        },
        (UI_WORLD_MAP_V3, "uiToWorldY") => |_, _, cf, n| {
            let ui = api_ui(cf)?;
            let map = ui.map.borrow();
            let v = if n == 3 {
                let (x, y) = (float_arg(cf, 1)?, float_arg(cf, 2)?);
                map.api_ui_to_world_y(x, y)
            } else {
                want_args(n, true, 5)?;
                let (x, y, z) = (float_arg(cf, 1)?, float_arg(cf, 2)?, float_arg(cf, 3)?);
                let c = float_arg(cf, 5)?;
                map.api_ui_to_world_y5(x, y, z, c)
            };
            ret_float(cf, v)
        },
        // zombie.worldMap.UIWorldMapV1.worldToUIX/Y(worldX, worldY)
        (UI_WORLD_MAP_V3, "worldToUIX") => |_, _, cf, n| {
            want_args(n, true, 2)?;
            let (x, y) = (float_arg(cf, 1)?, float_arg(cf, 2)?);
            let v = api_ui(cf)?.map.borrow().api_world_to_ui_x(x, y);
            ret_float(cf, v)
        },
        (UI_WORLD_MAP_V3, "worldToUIY") => |_, _, cf, n| {
            want_args(n, true, 2)?;
            let (x, y) = (float_arg(cf, 1)?, float_arg(cf, 2)?);
            let v = api_ui(cf)?.map.borrow().api_world_to_ui_y(x, y);
            ret_float(cf, v)
        },
        // zombie.worldMap.UIWorldMapV1.addData(fileName): WorldMap.addData with
        // `ZomboidFileSystem.getString(fileName)` as the absolute name.
        (UI_WORLD_MAP_V3, "addData") => |s, _, cf, n| {
            want_args(n, true, 1)?;
            if let Some(name) = string_arg(cf, 1)? {
                let (abs, exists) = world_map_file(s, &name);
                api_ui(cf)?.map.borrow_mut().add_data(&abs, exists);
            }
            Ok(0)
        },
        // zombie.worldMap.UIWorldMapV1.addImages(directory): WorldMap.addImages, the directory's pyramid.zip then
        // its forest.pyramid.zip.
        (UI_WORLD_MAP_V3, "addImages") => |s, _, cf, n| {
            want_args(n, true, 1)?;
            if let Some(dir) = string_arg(cf, 1)? {
                if !string_utils::is_null_or_whitespace(Some(&dir)) {
                    let ui = api_ui(cf)?;
                    for zip in ["/pyramid.zip", "/forest.pyramid.zip"] {
                        let (abs, exists) = world_map_file(s, &format!("{dir}{zip}"));
                        let made = s
                            .state
                            .world_map_images
                            .borrow_mut()
                            .get_or_create_with_file_name(&abs, exists)
                            .is_some();
                        ui.map.borrow_mut().add_images_file(&abs, made);
                    }
                }
            }
            Ok(0)
        },
        // zombie.worldMap.UIWorldMapV3.addImagePyramid(fileName): a `media/` name through
        // ZomboidFileSystem.getString, WorldMap.addImagePyramid, and the first images of a map with bounds set the
        // renderer's map and reset the view
        (UI_WORLD_MAP_V3, "addImagePyramid") => |s, _, cf, n| {
            want_args(n, true, 1)?;
            let Some(path) = string_arg(cf, 1)? else {
                return Err(super::exposed_methods::npe());
            };
            let (abs, exists) = if path.starts_with("media/") {
                world_map_file(s, &path)
            } else {
                let exists = std::path::Path::new(&path).exists();
                (path, exists)
            };
            let ui = api_ui(cf)?;
            let rect = ui_rect(&ui);
            let mut cache = s.state.world_map_images.borrow_mut();
            ui.map
                .borrow_mut()
                .api_add_image_pyramid(&abs, &mut cache, exists, rect);
            Ok(0)
        },
        (UI_WORLD_MAP_V3, "getDataCount") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let count = api_ui(cf)?.map.borrow().data.len();
            ret_int(cf, i32::try_from(count).unwrap_or(i32::MAX))
        },
        (UI_WORLD_MAP_V3, "getImagesCount") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let count = api_ui(cf)?.map.borrow().images.len();
            ret_int(cf, i32::try_from(count).unwrap_or(i32::MAX))
        },
        // zombie.worldMap.UIWorldMapV1.setBoundsInSquares
        (UI_WORLD_MAP_V3, "setBoundsInSquares") => |_, _, cf, n| {
            want_args(n, true, 4)?;
            let v = [
                int_arg(cf, 1)?,
                int_arg(cf, 2)?,
                int_arg(cf, 3)?,
                int_arg(cf, 4)?,
            ];
            let ui = api_ui(cf)?;
            let rect = ui_rect(&ui);
            ui.map
                .borrow_mut()
                .api_set_bounds_in_squares(v[0], v[1], v[2], v[3], rect);
            Ok(0)
        },
        // zombie.worldMap.UIWorldMapV3.getImagePyramidWidthInSquares / HeightInSquares: -1 for a name not added
        (UI_WORLD_MAP_V3, "getImagePyramidWidthInSquares") => |s, _, cf, n| {
            want_args(n, true, 1)?;
            let name = string_arg(cf, 1)?;
            let ui = api_ui(cf)?;
            let map = ui.map.borrow();
            let cache = s.state.world_map_images.borrow();
            let v = name
                .as_deref()
                .and_then(|n| map.get_world_map_images_by_file_name(n))
                .and_then(|p| cache.get(p))
                .map_or(-1, |i| i.get_width_in_squares());
            ret_int(cf, v)
        },
        (UI_WORLD_MAP_V3, "getImagePyramidHeightInSquares") => |s, _, cf, n| {
            want_args(n, true, 1)?;
            let name = string_arg(cf, 1)?;
            let ui = api_ui(cf)?;
            let map = ui.map.borrow();
            let cache = s.state.world_map_images.borrow();
            let v = name
                .as_deref()
                .and_then(|n| map.get_world_map_images_by_file_name(n))
                .and_then(|p| cache.get(p))
                .map_or(-1, |i| i.get_height_in_squares());
            ret_int(cf, v)
        },
        (UI_WORLD_MAP_V3, "isDataLoaded") => |_, _, cf, n| {
            want_args(n, true, 0)?;
            ret_bool(cf, false)
        },
        _ => return None,
    })
}

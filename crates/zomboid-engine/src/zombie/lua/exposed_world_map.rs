//! zombie.worldMap.UIWorldMap and its UIWorldMapV3 API object as Lua values (zombie::world_map::ui_world_map): the
//! constructor, UIWorldMap's own methods the menu calls and the API's renderer options. UIElement's methods on a
//! UIWorldMap are `exposed_ui`'s. Same conventions as `exposed_methods`.
use std::rc::Rc;

use super::exposed_methods::{
    bool_arg, ret, ret_bool, ret_int, string_arg, ud, want_args, with_this,
};
use super::exposer::{Fail, Imp, JavaStatics};
use crate::se::krka::kahlua::vm::coroutine::FrameRef;
use crate::se::krka::kahlua::vm::object::{Object, Throwable};
use crate::zombie::util::string_utils;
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
        (UI_WORLD_MAP_V3, "resetView") => |_, _, _, n| {
            want_args(n, true, 0)?;
            Ok(0)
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
                        ui.map.borrow_mut().add_images_file(&abs, exists);
                    }
                }
            }
            Ok(0)
        },
        // zombie.worldMap.UIWorldMapV1.addImagePyramid(absolutePath)
        (UI_WORLD_MAP_V3, "addImagePyramid") => |s, _, cf, n| {
            want_args(n, true, 1)?;
            if let Some(path) = string_arg(cf, 1)? {
                let (abs, exists) = world_map_file(s, &path);
                api_ui(cf)?.map.borrow_mut().add_images_file(&abs, exists);
            }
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
        (UI_WORLD_MAP_V3, "setBoundsInSquares") => |_, _, _, n| {
            want_args(n, true, 4)?;
            Ok(0)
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

//! zombie.scripting.ui.XuiManager, XuiSkin and XuiLuaStyle as Lua values: the styles `ISXuiSkin.build` puts on the
//! elements of a window. NOT PORTED: the entities' styles (getEntityUiStyle), the layouts.
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::se::krka::kahlua::vm::object::Object;
use crate::zombie::core::color::Color;
use crate::zombie::lua::exposed_boot::ColorObject;
use crate::zombie::lua::exposed_methods::{
    npe, ret, ret_bool, ret_float, ret_str, string_arg, ud, want_args,
};
use crate::zombie::lua::exposer::{Fail, Imp};
use crate::zombie::lua::instance_item::texture_value;
use crate::zombie::lua::new_game_player::client;
use crate::zombie::scripting::script_manager::ScriptManager;
use crate::zombie::scripting::ui::xui_lua_style::{XuiLuaStyle, XuiValue, XuiVar, XuiVarClass};
use crate::zombie::scripting::ui::xui_skin::XuiSkin;

use super::{as_list, enum_field, java_class, own, scripts, Js};

const MANAGER: &str = "zombie.scripting.ui.XuiManager";
const SKIN: &str = "zombie.scripting.ui.XuiSkin";
const STYLE: &str = "zombie.scripting.ui.XuiLuaStyle";
const COLOR: &str = "zombie.scripting.ui.XuiLuaStyle$XuiColor";
const TEXTURE: &str = "zombie.scripting.ui.XuiLuaStyle$XuiTexture";
const VAR: &str = "zombie.scripting.ui.XuiLuaStyle$XuiVar";

/// The skin of this name
struct SkinObject(Arc<ScriptManager>, String);
java_class!(SkinObject, SKIN);
struct StyleObject(Rc<XuiLuaStyle>);
java_class!(StyleObject, STYLE);
struct VarObject(Rc<XuiLuaStyle>, usize);
java_class!(VarObject, VAR);
struct ColorVarObject(VarObject);
java_class!(ColorVarObject, COLOR);
struct TextureVarObject(VarObject);
java_class!(TextureVarObject, TEXTURE);

impl SkinObject {
    fn get(&self) -> Result<&XuiSkin, Fail> {
        self.0.xui_manager.get_skin(Some(&self.1)).ok_or_else(npe)
    }
}

impl VarObject {
    fn get(&self) -> &XuiVar {
        &self.0.vars[self.1]
    }
    fn color(&self) -> Color {
        match self.get().value() {
            Some(XuiValue::Color(c)) => *c,
            _ => Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        }
    }
}

fn var_object(style: &Rc<XuiLuaStyle>, i: usize) -> Object {
    let v = VarObject(style.clone(), i);
    match style.vars[i].class {
        XuiVarClass::Color => ud(Rc::new(ColorVarObject(v))),
        XuiVarClass::Texture => ud(Rc::new(TextureVarObject(v))),
        _ => ud(Rc::new(v)),
    }
}

/// The variable of a receiver of any of the three classes
fn with_var<R>(o: &Object, f: impl FnOnce(&VarObject) -> R) -> Result<R, Fail> {
    if let Ok(v) = own::<ColorVarObject>(o) {
        return Ok(f(&v.0));
    }
    if let Ok(v) = own::<TextureVarObject>(o) {
        return Ok(f(&v.0));
    }
    Ok(f(&*own::<VarObject>(o)?))
}

pub(in crate::zombie::lua) fn color_object(c: Color) -> Object {
    ud(Rc::new(ColorObject(RefCell::new(c))))
}

/// XuiVar.value()
fn value(s: &Js, v: &XuiVar) -> Result<Object, Fail> {
    Ok(match v.value() {
        None => Object::Nil,
        Some(XuiValue::Boolean(b)) => Object::Boolean(*b),
        Some(XuiValue::Double(d)) => Object::Number(*d),
        Some(XuiValue::Font(f)) => enum_field(s, "zombie.ui.UIFont", f.name()),
        Some(XuiValue::Str(t)) if v.class == XuiVarClass::TranslateString => {
            Object::str(&super::text(s, t, &[])?)
        }
        Some(XuiValue::Str(t)) => Object::str(t),
        Some(XuiValue::StrList(l)) => as_list(l.iter().map(|t| Object::str(t)).collect()),
        Some(XuiValue::Color(c)) => color_object(*c),
    })
}

/// XuiSkin.get and getDefault
fn style(skin: &XuiSkin, class: Option<String>, alias: Option<String>) -> Object {
    let info = class.and_then(|c| skin.styles.get(&c));
    let style = info.and_then(|i| match alias {
        Some(a) => i.get_style(&a),
        None => i.default_style.as_ref(),
    });
    style.map_or(Object::Nil, |v| {
        ud(Rc::new(StyleObject(Rc::new(v.clone()))))
    })
}

pub(super) fn static_method(class: &str, name: &str) -> Option<Imp> {
    Some(match (class, name) {
        (MANAGER, "GetDefaultSkin") => |s, _, cf, n| {
            want_args(n, false, 0)?;
            let scripts = scripts(s)?;
            let skin = scripts.xui_manager.get_default_skin();
            let name = skin.map(|k| k.name.clone());
            ret(
                cf,
                name.map_or(Object::Nil, |k| ud(Rc::new(SkinObject(scripts, k)))),
            )
        },
        _ => return None,
    })
}

pub(super) fn method(class: &str, name: &str) -> Option<Imp> {
    match class {
        SKIN => skin_method(name),
        STYLE => style_method(name),
        VAR => var_method(name),
        COLOR => color_method(name).or_else(|| var_method(name)),
        TEXTURE => texture_method(name).or_else(|| var_method(name)),
        _ => None,
    }
}

fn skin_method(name: &str) -> Option<Imp> {
    Some(match name {
        "getName" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            ret_str(cf, Some(&own::<SkinObject>(&cf.get(0))?.get()?.name))
        },
        "get" => |_, _, cf, n| {
            want_args(n, true, 2)?;
            let skin = own::<SkinObject>(&cf.get(0))?;
            let v = style(skin.get()?, string_arg(cf, 1)?, string_arg(cf, 2)?);
            ret(cf, v)
        },
        "getDefault" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let skin = own::<SkinObject>(&cf.get(0))?;
            let v = style(skin.get()?, string_arg(cf, 1)?, None);
            ret(cf, v)
        },
        "color" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let skin = own::<SkinObject>(&cf.get(0))?;
            let name = string_arg(cf, 1)?;
            let c = skin.get()?.color(&skin.0.colors, name.as_deref());
            ret(cf, c.map_or(Object::Nil, color_object))
        },
        _ => return None,
    })
}

fn style_method(name: &str) -> Option<Imp> {
    Some(match name {
        "getVars" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = own::<StyleObject>(&cf.get(0))?;
            let all = (0..v.0.vars.len()).map(|i| var_object(&v.0, i));
            ret(cf, as_list(all.collect()))
        },
        "getVar" => |_, _, cf, n| {
            want_args(n, true, 1)?;
            let v = own::<StyleObject>(&cf.get(0))?;
            let key = string_arg(cf, 1)?;
            let at = key.and_then(|k| v.0.vars.iter().position(|x| x.lua_table_key == k));
            ret(cf, at.map_or(Object::Nil, |i| var_object(&v.0, i)))
        },
        "getXuiLuaClass" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            ret_str(cf, Some(&own::<StyleObject>(&cf.get(0))?.0.xui_lua_class))
        },
        "getXuiStyleName" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            ret_str(cf, Some(&own::<StyleObject>(&cf.get(0))?.0.xui_style_name))
        },
        _ => return None,
    })
}

fn var_method(name: &str) -> Option<Imp> {
    Some(match name {
        "getLuaTableKey" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_var(&cf.get(0), |v| v.get().lua_table_key.clone())?;
            ret_str(cf, Some(&v))
        },
        "isValueSet" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_var(&cf.get(0), |v| v.get().value_set)?;
            ret_bool(cf, v)
        },
        "getValueString" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_var(&cf.get(0), |v| v.get().get_value_string())?;
            ret_str(cf, Some(&v))
        },
        "getAutoApplyMode" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_var(&cf.get(0), |v| v.get().auto_apply.name())?;
            ret(cf, enum_field(s, "zombie.scripting.ui.XuiAutoApply", v))
        },
        "getType" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_var(&cf.get(0), |v| format!("{:?}", v.get().r#type))?;
            ret(cf, enum_field(s, "zombie.scripting.ui.XuiVarType", &v))
        },
        "value" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let v = with_var(&cf.get(0), |v| value(s, v.get()))??;
            ret(cf, v)
        },
        _ => return None,
    })
}

fn color_method(name: &str) -> Option<Imp> {
    macro_rules! part {
        ($part:ident) => {
            |_, _, cf, n| {
                want_args(n, true, 0)?;
                let c = with_var(&cf.get(0), VarObject::color)?;
                ret_float(cf, c.$part)
            }
        };
    }
    Some(match name {
        "getR" => part!(r),
        "getG" => part!(g),
        "getB" => part!(b),
        "getA" => part!(a),
        _ => return None,
    })
}

fn texture_method(name: &str) -> Option<Imp> {
    Some(match name {
        // Texture.getSharedTexture(value()), null for none
        "getTexture" => |s, _, cf, n| {
            want_args(n, true, 0)?;
            let path = with_var(&cf.get(0), |v| match v.get().value() {
                Some(XuiValue::Str(t)) => Some(t.clone()),
                _ => None,
            })?;
            let Some(path) = path else {
                return ret(cf, Object::Nil);
            };
            let client = client(s)?;
            let mut textures = client.textures.borrow_mut();
            let t = textures.get_shared_texture(&client.fs, Some(&path));
            drop(textures);
            ret(cf, texture_value(s, t.as_ref()))
        },
        _ => return None,
    })
}

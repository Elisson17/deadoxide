//! zombie.seating.SeatingManager as Lua reads it: `media/seating.txt` of the active mods and of the game, read at the
//! first question (the original reads them at the startup and at each reload of the game's Lua).
use std::rc::Rc;

use super::exposed_doors::{map_object, on};
use super::exposed_methods::{
    int_arg, npe, ret, ret_int, ret_str, singleton, string_arg, want_args,
};
use super::exposed_mods::with_lookup;
use super::exposed_player::MapObjectObject;
use super::exposed_sprites::{sprite_ref, with_sprites, SpriteObject};
use super::exposer::{class_named, Fail, Imp, JavaStatics};
use super::item_place::not_ported;
use super::world_init_host::ChunkTables;
use crate::se::krka::kahlua::vm::coroutine::FrameRef;
use crate::se::krka::kahlua::vm::object::Object;
use crate::zombie::iso::sprite::iso_sprite_manager::SpriteRef;
use crate::zombie::seating::SeatingManager;

type Js = Rc<JavaStatics>;

const CLASS: &str = "zombie.seating.SeatingManager";

/// zombie.seating.SeatingManager.init
fn manager(s: &Js) -> Result<Rc<SeatingManager>, Fail> {
    if let Some(m) = s.state.seating.borrow().clone() {
        return Ok(m);
    }
    let mut files = with_lookup(s, |l, tr| {
        let mut files = Vec::new();
        for id in l.fs.get_mod_ids().to_vec() {
            if let Some(m) = l.cgi.get_available_mod_details(&mut l.fs, tr, &id) {
                let media = l.fs.mod_info(m).media_file.common.absolute_file.clone();
                files.extend(media.map(|d| std::path::Path::new(&d).join("seating.txt")));
            }
        }
        files
    })?;
    let client = s.state.client.borrow().clone().ok_or_else(npe)?;
    files.push(client.fs.get_media_file("seating.txt"));
    // a file that is not there is no error
    let read = |f: &std::path::PathBuf| crate::vfs::read(f).ok();
    let texts: Vec<String> = files
        .iter()
        .filter_map(read)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .collect();
    let (m, errors) = SeatingManager::init(texts.iter().map(String::as_str));
    for e in errors {
        eprintln!("SeatingFile.read: {e}");
    }
    let m = Rc::new(m);
    *s.state.seating.borrow_mut() = Some(m.clone());
    Ok(m)
}

/// `sprite.tilesetName` and the column and row of `sprite.tileSheetIndex`
fn tile_of(t: &ChunkTables, sprite: SpriteRef) -> Option<(String, i32, i32)> {
    let v = t.sprites.sprite(sprite);
    let name = v.tileset_name.clone()?;
    Some((name, v.tile_sheet_index % 8, v.tile_sheet_index / 8))
}

/// The tile an IsoObject or IsoSprite argument shows; None: null, or a sprite of no tileset.
fn tile_arg(s: &Js, cf: &FrameRef) -> Result<Option<(String, i32, i32)>, Fail> {
    match cf.get(1) {
        Object::Nil => Ok(None),
        Object::Userdata(u) if u.as_any().is::<MapObjectObject>() => {
            let of = |o: &crate::zombie::iso::iso_object::IsoObject, t: &ChunkTables| {
                o.sprite.and_then(|r| tile_of(t, r))
            };
            on(s, map_object(&u)?, |_, o, _, t| Ok(of(o, t)))
        }
        Object::Userdata(u) if u.as_any().is::<SpriteObject>() => {
            let r = sprite_ref(&Object::Userdata(u))?;
            with_sprites(s, |t| Ok(tile_of(t, r)))
        }
        _ => Err(not_ported("SeatingManager with these arguments")),
    }
}

/// `(tilesetName, col, row)`, or an object or a sprite
fn tile(s: &Js, cf: &FrameRef, n: i32) -> Result<Option<(String, i32, i32)>, Fail> {
    match n {
        2 => tile_arg(s, cf),
        4 => {
            let name = string_arg(cf, 1)?.ok_or_else(npe)?;
            Ok(Some((name, int_arg(cf, 2)?, int_arg(cf, 3)?)))
        }
        // with a mod's id first: the geometry editor
        _ => Err(not_ported("SeatingManager with a mod's id")),
    }
}

pub(super) fn static_method(class: &str, name: &str) -> Option<Imp> {
    Some(match (class, name) {
        (CLASS, "getInstance") => |s, _, cf, n| {
            want_args(n, false, 0)?;
            ret(cf, singleton(s, class_named(CLASS)))
        },
        _ => return None,
    })
}

pub(super) fn instance_method(class: &str, name: &str) -> Option<Imp> {
    Some(match (class, name) {
        (CLASS, "getTilePositionCount") => |s, _, cf, n| {
            let m = manager(s)?;
            let tile = tile(s, cf, n)?;
            let count = tile.map_or(0, |(name, col, row)| {
                m.get_tile_position_count(&name, col, row)
            });
            ret_int(cf, count)
        },
        (CLASS, "getFacingDirection") => |s, _, cf, n| {
            let m = manager(s)?;
            let Some((name, col, row)) = tile(s, cf, n)? else {
                return ret_str(cf, Some("S"));
            };
            let facing = with_sprites(s, |t| {
                let sprite = format!("{name}_{}", col + row * 8);
                let sprite = t.sprites.named_map.get(&sprite).copied();
                Ok(sprite.and_then(|r| {
                    let p = &t.sprites.sprite(r).properties;
                    p.get(&t.alias, "Facing").map(str::to_string)
                }))
            })?;
            let facing = m.get_facing_direction(&name, col, row, || facing);
            ret_str(cf, Some(&facing))
        },
        _ => return None,
    })
}

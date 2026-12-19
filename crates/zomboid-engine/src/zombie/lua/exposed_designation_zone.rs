//! zombie.iso.areas.DesignationZoneAnimal's statics as the Lua reaches them (ISDesignationZonePanel).
//!
//! The port's `map_meta.bin` load stops at an animal zone (DesignationZone.load: NOT PORTED), so a world that
//! loaded has none: `designationAnimalZoneList` is empty.
use std::cell::RefCell;
use std::rc::Rc;

use super::exposed_methods::{ret, ArrayListObject};
use super::exposer::Imp;
use crate::se::krka::kahlua::vm::object::Object;

const CLASS: &str = "zombie.iso.areas.DesignationZoneAnimal";

pub fn static_method(class: &str, name: &str) -> Option<Imp> {
    Some(match (class, name) {
        // DesignationZoneAnimal.getAllZones: `designationAnimalZoneList` (one list)
        (CLASS, "getAllZones") => |s, _, cf, n| {
            super::exposed_client::static_args(n, 0)?;
            let l = s.singleton(
                "zombie.iso.areas.DesignationZoneAnimal.designationAnimalZoneList",
                || Object::Userdata(Rc::new(ArrayListObject(RefCell::new(Vec::new())))),
            );
            ret(cf, l)
        },
        _ => return None,
    })
}

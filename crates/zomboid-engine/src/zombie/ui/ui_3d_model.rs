//! zombie.ui.UI3DModel: a UIElement that shows a character model (the main menu's avatar).
use std::cell::RefCell;

use super::ui_element::{UIElement, UIElementObject};
use crate::se::krka::kahlua::vm::object::{JavaClass, TableRef, Userdata};
use crate::zombie::lua::exposer::class_named;

/// The fields of zombie.ui.UI3DModel besides its UIElement part. Not ported: `animatedModel` (AnimatedModel, its
/// AdvancedAnimator and action context: every method that reaches it says "not ported") and the three render
/// `drawers`.
#[derive(Clone, Debug, PartialEq)]
pub struct UI3DModel {
    /// `dir` (an IsoDirections, by name)
    pub dir: &'static str,
    pub do_ext: bool,
    pub next_ext: i64,
    pub zoom: f32,
    pub y_offset: f32,
    pub x_offset: f32,
}

impl UI3DModel {
    /// zombie.ui.UI3DModel(KahluaTable): `super(table)` and the field initialisers (`dir = IsoDirections.E`,
    /// `nextExt = -1`). OutfitManager.addClothingItemListener(this) only feeds the animated model: not modelled.
    pub fn new(table: Option<TableRef>) -> (UIElement, UI3DModel) {
        (
            UIElement::new(table),
            UI3DModel {
                dir: "E",
                do_ext: false,
                next_ext: -1,
                zoom: 0.0,
                y_offset: 0.0,
                x_offset: 0.0,
            },
        )
    }
}

/// A UI3DModel as a Lua value: its UIElement part (which every UIElement method uses) and its own fields.
pub struct UI3DModelObject {
    pub element: UIElementObject,
    pub model: RefCell<UI3DModel>,
}

impl Userdata for UI3DModelObject {
    fn class(&self) -> &'static JavaClass {
        class_named("zombie.ui.UI3DModel")
    }
    /// Object.toString, as for UIElementObject.
    fn java_to_string(&self) -> String {
        format!(
            "zombie.ui.UI3DModel@{:x}",
            crate::zombie::lua::exposed_methods::hash(self)
        )
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

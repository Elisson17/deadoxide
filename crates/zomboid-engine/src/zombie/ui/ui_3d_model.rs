//! zombie.ui.UI3DModel: a UIElement that shows a character model (the main menu's avatar).
use std::cell::RefCell;

use super::ui_element::{UIElement, UIElementObject};
use crate::se::krka::kahlua::vm::object::{JavaClass, TableRef, Userdata};
use crate::zombie::lua::exposer::class_named;

/// zombie.core.skinnedmodel.advancedanimation.AnimatedModel, the fields UI3DModel's simple setters write. Not
/// ported: the AdvancedAnimator, the action context, the model data (`setSurvivorDesc`, `setOutfitName`,
/// `setCharacter`), the variables and the rendering; the constructor's `uid` (a random UUID: unused by the UI).
#[derive(Clone, Debug, PartialEq)]
pub struct AnimatedModel {
    pub state: Option<String>,
    /// `angle` (a Vector2)
    pub angle: (f32, f32),
    pub isometric: bool,
    pub animate: bool,
}

impl Default for AnimatedModel {
    fn default() -> Self {
        AnimatedModel {
            state: None,
            angle: (0.0, 0.0),
            isometric: true,
            animate: true,
        }
    }
}

/// The fields of zombie.ui.UI3DModel besides its UIElement part. Not ported: the three render `drawers`.
#[derive(Clone, Debug, PartialEq)]
pub struct UI3DModel {
    pub animated_model: AnimatedModel,
    /// `dir` (an IsoDirections, by name; null after setDirection(null))
    pub dir: Option<&'static str>,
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
                animated_model: AnimatedModel::default(),
                dir: Some("E"),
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

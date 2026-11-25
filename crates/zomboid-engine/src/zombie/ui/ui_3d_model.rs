//! zombie.ui.UI3DModel: a UIElement that shows a character model (the main menu's avatar).
use std::cell::RefCell;

use super::ui_element::{UIElement, UIElementObject};
use crate::se::krka::kahlua::vm::object::{JavaClass, TableRef, Userdata};
use crate::zombie::characters::hair_outfit_definitions::VisualFail;
use crate::zombie::characters::survivor_desc::SurvivorDesc;
use crate::zombie::core::skinnedmodel::population::outfit_rng::OutfitRng;
use crate::zombie::core::skinnedmodel::visual::human_visual::{LiveHumanVisual, VisualRefs};
use crate::zombie::lua::exposer::class_named;

/// zombie.core.skinnedmodel.advancedanimation.AnimatedModel, the fields UI3DModel's simple setters write. Not
/// ported: the AdvancedAnimator, the action context, the model data past `HumanVisual.copyFrom` (see
/// `set_survivor_desc`; `setOutfitName`, `setCharacter`), the variables and the rendering; the constructor's `uid`
/// (a random UUID: unused by the UI).
#[derive(Clone, Debug, PartialEq)]
pub struct AnimatedModel {
    pub outfit_name: Option<String>,
    pub state: Option<String>,
    /// `angle` (a Vector2)
    pub angle: (f32, f32),
    pub isometric: bool,
    pub animate: bool,
}

impl Default for AnimatedModel {
    fn default() -> Self {
        AnimatedModel {
            outfit_name: None,
            state: None,
            angle: (0.0, 0.0),
            isometric: true,
            animate: true,
        }
    }
}

impl AnimatedModel {
    /// zombie.core.skinnedmodel.advancedanimation.AnimatedModel.setSurvivorDesc: `outfitName = null`, the own
    /// visual cleared, the item visuals refilled from the descriptor's worn items (a SurvivorDesc here wears
    /// nothing), then setModelData(desc.getHumanVisual(), itemVisuals), which makes its own HumanVisual and
    /// `copyFrom`s the descriptor's: the descriptor's visual keeps every value the lazy getters drew. With
    /// PopTemplateManager's skins empty (no ModelManager.create) the copy throws IndexOutOfBounds at
    /// `getSkinTexture` and nothing past it runs; MethodCaller logs it and Lua goes on (measured on the original:
    /// `UI3DModel.setSurvivorDesc` called from Lua returns normally, called from Java it throws there). The own
    /// visual and item visuals are not kept (the Lua reads neither). Past a copy that succeeds (the model instance,
    /// `DoCharacterModelEquipped`, AdvancedAnimator): `NotPorted`.
    pub fn set_survivor_desc(
        &mut self,
        desc: &mut SurvivorDesc,
        rng: &mut OutfitRng,
        refs: &VisualRefs,
    ) -> Result<(), VisualFail> {
        self.outfit_name = None;
        let mut base_visual = LiveHumanVisual::default();
        base_visual.copy_from(&mut desc.human_visual, desc.female, rng, refs)?;
        Err(VisualFail::NotPorted(
            "not ported: AnimatedModel.setModelData past HumanVisual.copyFrom (model instance, AdvancedAnimator)"
                .into(),
        ))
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

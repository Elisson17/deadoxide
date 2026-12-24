//! zombie.worldMap.styles: the layers a UIWorldMap is drawn with, and the lists the Lua API objects keep over them.
//! NOT PORTED: what a layer renders (evalColor, evalTexture and the features a filter lets through).
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::zombie::core::math::pz_math::clamp;

/// zombie.worldMap.styles.WorldMapStyleLayer.ColorStop
#[derive(Clone, Debug, PartialEq)]
pub struct ColorStop {
    pub zoom: f32,
    pub rgba: [i32; 4],
}

/// zombie.worldMap.styles.WorldMapStyleLayer.FloatStop
#[derive(Clone, Debug, PartialEq)]
pub struct FloatStop {
    pub zoom: f32,
    pub f: f32,
}

/// zombie.worldMap.styles.WorldMapStyleLayer.TextureStop; its `texture` is what `texture_path` names
#[derive(Clone, Debug, PartialEq)]
pub struct TextureStop {
    pub zoom: f32,
    pub texture_path: Option<String>,
    /// The TextureScaling constant's name: `IsoGridSquare` or `ScreenPixel`
    pub scaling: &'static str,
}

/// A stop's zoom, clamped by the setters
pub trait Stop {
    fn zoom(&mut self) -> &mut f32;
    fn set_zoom(&mut self, zoom: f32) {
        *self.zoom() = clamp(zoom, 0.0f32, 24.0f32);
    }
}
impl Stop for ColorStop {
    fn zoom(&mut self) -> &mut f32 {
        &mut self.zoom
    }
}
impl Stop for FloatStop {
    fn zoom(&mut self) -> &mut f32 {
        &mut self.zoom
    }
}
impl Stop for TextureStop {
    fn zoom(&mut self) -> &mut f32 {
        &mut self.zoom
    }
}

/// The classes that extend zombie.worldMap.styles.WorldMapStyleLayer
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerKind {
    Line,
    Polygon,
    Pyramid,
    Text,
    Texture,
}

impl LayerKind {
    /// getTypeString
    pub fn type_string(self) -> &'static str {
        match self {
            LayerKind::Line => "Line",
            LayerKind::Polygon => "Polygon",
            LayerKind::Pyramid => "Pyramid",
            LayerKind::Text => "Text",
            LayerKind::Texture => "Texture",
        }
    }
}

/// zombie.worldMap.styles.WorldMapStyleLayer with the fields of its subclasses
#[derive(Debug)]
pub struct StyleLayer {
    pub kind: LayerKind,
    pub id: RefCell<Option<String>>,
    pub min_zoom: Cell<f32>,
    /// filterKey and filterValue
    pub filter: RefCell<(Option<String>, Option<String>)>,
    pub fill: RefCell<Vec<ColorStop>>,
    /// A line's lineWidth, a polygon's scale
    pub floats: RefCell<Vec<FloatStop>>,
    pub texture: RefCell<Vec<TextureStop>>,
    /// worldX1, worldY1, worldX2, worldY2
    pub world: Cell<[i32; 4]>,
    pub use_world_bounds: Cell<bool>,
    pub tile: Cell<bool>,
    /// A pyramid's fileName
    pub file_name: RefCell<Option<String>>,
    /// A text's font (the UIFont constant's name) and lineHeight
    pub font: RefCell<Option<&'static str>>,
    pub line_height: Cell<i32>,
}

impl StyleLayer {
    pub fn new(kind: LayerKind, id: Option<String>) -> StyleLayer {
        StyleLayer {
            kind,
            id: RefCell::new(id),
            min_zoom: Cell::new(0.0),
            filter: RefCell::new((None, None)),
            fill: RefCell::new(Vec::new()),
            floats: RefCell::new(Vec::new()),
            texture: RefCell::new(Vec::new()),
            world: Cell::new([0; 4]),
            use_world_bounds: Cell::new(false),
            tile: Cell::new(false),
            file_name: RefCell::new(None),
            font: RefCell::new(Some("Handwritten")),
            line_height: Cell::new(40),
        }
    }
}

/// zombie.worldMap.styles.WorldMapStyle: its layers. `layerByName`, which only the renderer's text and pyramids read,
/// is NOT PORTED; nor is `copyFrom`. Its listeners (the API objects' own lists of the same layers, in the same order)
/// are read off this list: a WorldMapStyleV1 and a WorldMapStyleV2 give each layer one object.
/// They part only after a `moveLayer` whose `add` threw, which leaves the layer in the listeners' lists: not followed.
#[derive(Debug, Default)]
pub struct WorldMapStyle {
    pub layers: RefCell<Vec<Rc<StyleLayer>>>,
}

impl WorldMapStyle {
    /// WorldMapStyle.addLayer
    pub fn add_layer(&self, layer: StyleLayer) -> Rc<StyleLayer> {
        let layer = Rc::new(layer);
        self.layers.borrow_mut().push(layer.clone());
        layer
    }

    /// WorldMapStyleV1.indexOfLayer(String): `layer.id.equals(id)`; the outer `None` where a layer's id is
    /// null, which throws
    pub fn index_of(&self, id: Option<&str>) -> Option<Option<usize>> {
        for (i, layer) in self.layers.borrow().iter().enumerate() {
            match layer.id.borrow().as_deref() {
                None => return None,
                own if own == id => return Some(Some(i)),
                _ => {}
            }
        }
        Some(None)
    }
}

/// `list.add(indexTo, list.remove(indexFrom))` of an ArrayList; `None` where it throws. What was removed before the
/// `add` threw stays removed.
pub fn move_in<T>(list: &mut Vec<T>, from: i32, to: i32) -> Option<()> {
    let item = remove_from(list, from)?;
    let to = usize::try_from(to).ok().filter(|to| *to <= list.len())?;
    list.insert(to, item);
    Some(())
}

/// `list.remove(int)` of an ArrayList; `None` where it throws
pub fn remove_from<T>(list: &mut Vec<T>, index: i32) -> Option<T> {
    let index = usize::try_from(index).ok().filter(|i| *i < list.len())?;
    Some(list.remove(index))
}

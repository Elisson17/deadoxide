//! zombie.worldMap.UIWorldMap: the UIElement that shows the world map (the spawn selection screen's map), with the
//! part of its WorldMapRenderer the Lua reaches: the renderer's boolean options. Not ported: the map data
//! (WorldMap), the style, markers, symbols, the view (zoom, centre, matrices) and the rendering.
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::se::krka::kahlua::vm::object::{JavaClass, TableRef, Userdata};
use crate::zombie::lua::exposer::class_named;
use crate::zombie::ui::ui_element::{UIElement, UIElementObject};

/// zombie.worldMap.WorldMapRenderer.WorldMapBooleanOption (a BooleanConfigOption): name, default and value.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldMapBooleanOption {
    pub name: &'static str,
    pub default_value: bool,
    pub value: bool,
}

/// zombie.worldMap.WorldMapRenderer's boolean options in declaration order (each constructor adds itself to
/// `options` and `optionByName`): name and default value.
const BOOLEAN_OPTIONS: [(&str, bool); 49] = [
    ("AllPrintMedia", false),
    ("AllStashMaps", false),
    ("Animals", false),
    ("AnimalTracks", false),
    ("Basements", false),
    ("BlurUnvisited", true),
    ("BuildingsWithoutFeatures", false),
    ("CellGrid", false),
    ("CellGrid300", false),
    ("ClampBaseZoomToPoint5", true),
    ("ColorblindPatterns", false),
    ("DebugInfo", false),
    ("PlaceNames", true),
    ("TileGrid", false),
    ("UnvisitedGrid", true),
    ("Features", true),
    ("OtherZones", false),
    ("ForagingZones", false),
    ("ZombieIntensity", false),
    ("ZombieVoronoi", false),
    ("ZombieCutoff", false),
    ("BiomeOverlay", false),
    ("HideUnvisited", false),
    ("HitTest", false),
    ("HighlightStreet", true),
    ("LargeStreetLabel", true),
    ("OutlineStreets", false),
    ("ShowStreetNames", true),
    ("ImagePyramid", true),
    ("TerrainImage", false),
    ("Isometric", true),
    ("LineString", true),
    ("Players", false),
    ("PlayerModel", false),
    ("RemotePlayers", false),
    ("PlayerNames", false),
    ("Symbols", true),
    ("RemoteSymbols", true),
    ("Wireframe", false),
    ("WorldBounds", true),
    ("MiniMapSymbols", false),
    ("VisibleCells", false),
    ("VisibleTiles", false),
    ("DimUnsharedSymbols", false),
    ("StoryZones", false),
    ("WGRoads", false),
    ("InfiniteZoom", false),
    ("VirtualVehicles", false),
    ("WaterFlow", false),
];

/// zombie.worldMap.WorldMapRenderer, the ported part: its options.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldMapRenderer {
    pub options: Vec<WorldMapBooleanOption>,
}

impl Default for WorldMapRenderer {
    /// zombie.worldMap.WorldMapRenderer.<init>: the option fields' initialisers (BooleanConfigOption starts at its
    /// default).
    fn default() -> Self {
        WorldMapRenderer {
            options: BOOLEAN_OPTIONS
                .iter()
                .map(|&(name, d)| WorldMapBooleanOption {
                    name,
                    default_value: d,
                    value: d,
                })
                .collect(),
        }
    }
}

impl WorldMapRenderer {
    /// zombie.worldMap.WorldMapRenderer.getOptionByName: `optionByName.getOrDefault(name, null)`
    fn get_option_by_name(&mut self, name: &str) -> Option<&mut WorldMapBooleanOption> {
        self.options.iter_mut().find(|o| o.name == name)
    }

    /// zombie.worldMap.WorldMapRenderer.setBoolean: a boolean option of that name takes the value; any other
    /// name does nothing.
    pub fn set_boolean(&mut self, name: &str, value: bool) {
        if let Some(o) = self.get_option_by_name(name) {
            o.value = value;
        }
    }

    /// zombie.worldMap.WorldMapRenderer.getBoolean: the option's value, false for any other name.
    pub fn get_boolean(&mut self, name: &str) -> bool {
        self.get_option_by_name(name).is_some_and(|o| o.value)
    }
}

/// zombie.worldMap.UIWorldMap's own fields, the ported part.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct UIWorldMap {
    pub renderer: WorldMapRenderer,
    pub map_editor: bool,
    pub do_stencil: bool,
}

impl UIWorldMap {
    /// zombie.worldMap.UIWorldMap(KahluaTable): `super(table)` and the field initialisers (`doStencil = true`).
    pub fn new(table: Option<TableRef>) -> (UIElement, UIWorldMap) {
        (
            UIElement::new(table),
            UIWorldMap {
                renderer: WorldMapRenderer::default(),
                map_editor: false,
                do_stencil: true,
            },
        )
    }
}

/// A UIWorldMap as a Lua value: its UIElement part, its own fields and the UIWorldMapV3 object its `apiV3` field
/// holds (one per map: getAPI and getAPIv3 return it).
pub struct UIWorldMapObject {
    pub element: UIElementObject,
    pub map: RefCell<UIWorldMap>,
    pub api_v3: Rc<UIWorldMapV3Object>,
}

impl UIWorldMapObject {
    /// `new UIWorldMap(table)` with its `apiV3 = new UIWorldMapV3(this)`.
    pub fn new(table: Option<TableRef>) -> Rc<UIWorldMapObject> {
        let (element, map) = UIWorldMap::new(table);
        Rc::new_cyclic(|me| UIWorldMapObject {
            element: UIElementObject(RefCell::new(element)),
            map: RefCell::new(map),
            api_v3: Rc::new(UIWorldMapV3Object { ui: me.clone() }),
        })
    }
}

impl Userdata for UIWorldMapObject {
    fn class(&self) -> &'static JavaClass {
        class_named("zombie.worldMap.UIWorldMap")
    }
    /// Object.toString, as for UIElementObject.
    fn java_to_string(&self) -> String {
        format!(
            "zombie.worldMap.UIWorldMap@{:x}",
            crate::zombie::lua::exposed_methods::hash(self)
        )
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// zombie.worldMap.UIWorldMapV3 (with UIWorldMapV2 and UIWorldMapV1 above it): the API object over a UIWorldMap
/// (`ui`; its `renderer` is the map's).
pub struct UIWorldMapV3Object {
    pub ui: Weak<UIWorldMapObject>,
}

impl Userdata for UIWorldMapV3Object {
    fn class(&self) -> &'static JavaClass {
        class_named("zombie.worldMap.UIWorldMapV3")
    }
    fn java_to_string(&self) -> String {
        format!(
            "zombie.worldMap.UIWorldMapV3@{:x}",
            crate::zombie::lua::exposed_methods::hash(self)
        )
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

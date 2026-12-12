//! zombie.worldMap.UIWorldMap: the UIElement that shows the world map (the spawn selection screen's map), with the
//! part of its WorldMapRenderer the Lua reaches: the renderer's boolean options. Not ported: the map data
//! (WorldMap), the style, markers, symbols, the view (zoom, centre, matrices) and the rendering.
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::se::krka::kahlua::vm::object::{JavaClass, TableRef, Userdata};
use crate::zombie::lua::exposer::class_named;
use crate::zombie::ui::ui_element::{UIElement, UIElementObject};
use crate::zombie::util::string_utils;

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
    /// zombie.worldMap.WorldMap.data: the absolute file name of each WorldMapData added, in order (the data itself is
    /// not parsed: PLACEHOLDER, the renderer is not ported).
    pub data: Vec<String>,
    /// zombie.worldMap.WorldMap.lastDataInDirectory
    pub last_data_in_directory: Vec<String>,
    /// zombie.worldMap.WorldMap.images: the absolute path of each WorldMapImages added, in order.
    pub images: Vec<String>,
}

impl UIWorldMap {
    /// zombie.worldMap.WorldMap.addData: a blank name does nothing; `WorldMapData.getOrCreateData(abs)` is null when
    /// the file does not exist (`exists`); a data already in the list is not added twice.
    pub fn add_data(&mut self, abs: &str, exists: bool) {
        if string_utils::is_null_or_whitespace(Some(abs))
            || !exists
            || self.data.iter().any(|d| d == abs)
        {
            return;
        }
        self.data.push(abs.to_owned());
    }

    /// zombie.worldMap.WorldMap.clearData
    pub fn clear_data(&mut self) {
        self.data.clear();
        self.last_data_in_directory.clear();
    }

    /// zombie.worldMap.WorldMap.endDirectoryData: the last data added closes its directory.
    pub fn end_directory_data(&mut self) {
        if let Some(last) = self.data.last() {
            if !self.last_data_in_directory.contains(last) {
                let last = last.clone();
                self.last_data_in_directory.push(last);
            }
        }
    }

    /// zombie.worldMap.WorldMap.addImagePyramid and the two zip lookups of addImages:
    /// `WorldMapImages.getOrCreateWithFileName(abs)` is null when the file does not exist.
    pub fn add_images_file(&mut self, abs: &str, exists: bool) {
        if string_utils::is_null_or_whitespace(Some(abs))
            || !exists
            || self.images.iter().any(|i| i == abs)
        {
            return;
        }
        self.images.push(abs.to_owned());
    }

    /// zombie.worldMap.WorldMap.clearImages
    pub fn clear_images(&mut self) {
        self.images.clear();
    }

    /// zombie.worldMap.UIWorldMap(KahluaTable): `super(table)` and the field initialisers (`doStencil = true`).
    pub fn new(table: Option<TableRef>) -> (UIElement, UIWorldMap) {
        (
            UIElement::new(table),
            UIWorldMap {
                renderer: WorldMapRenderer::default(),
                map_editor: false,
                do_stencil: true,
                data: Vec::new(),
                last_data_in_directory: Vec::new(),
                images: Vec::new(),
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

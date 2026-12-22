//! zombie.worldMap.streets.WorldMapStreets, WorldMapStreetsXML and WorldMapStreet, as far as
//! `IsoWorld.registerNavZones` needs them: the streets of a map's `streets.xml` and the "Nav" zones made from them.
//! The lookup, the obscured cells and the drawing on the world map are NOT PORTED.
use std::path::Path;

use crate::java;
use crate::se::krka::kahlua::vm::object::{Throwable, R};
use crate::zombie::core::math::pz_math;
use crate::zombie::iso::iso_meta_grid::IsoMetaGrid;
use crate::zombie::iso::zones::zone_geometry_type::ZoneGeometryType;
use crate::zombie::util::pz_xml_util::{self, XmlElement};
use crate::zombie::util::string_utils;

/// zombie.worldMap.streets.WorldMapStreet.RAILROAD_STRINGS
const RAILROAD_STRINGS: [&str; 2] = ["Railroad", "Branch Line"];

/// zombie.worldMap.streets.WorldMapStreet
#[derive(Clone, Debug, PartialEq)]
pub struct WorldMapStreet {
    pub untranslated_text: String,
    pub width: i32,
    /// zombie.worldMap.streets.StreetPoints
    pub points: Vec<(f32, f32)>,
}

/// zombie.worldMap.streets.WorldMapStreets
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldMapStreets {
    pub streets: Vec<WorldMapStreet>,
}

impl WorldMapStreets {
    /// zombie.worldMap.streets.WorldMapStreets.getOrCreateData with WorldMapStreetsXML.read: a file that does not
    /// parse is a RuntimeException. The original keeps the streets of a file for the whole process
    /// (`s_fileNameToData`); here they are read each time, which gives the same as nothing edits them.
    pub fn read(path: &Path) -> R<Self> {
        let parse =
            |e: String| Throwable::runtime(format!("zombie.util.PZXmlParserException: {e}"));
        let root = pz_xml_util::parse_xml(path).map_err(parse)?;
        let mut streets = WorldMapStreets::default();
        if root.name == "streets" {
            streets.parse_world(&root).map_err(parse)?;
        }
        Ok(streets)
    }

    /// zombie.worldMap.streets.WorldMapStreetsXML.parseWorld
    fn parse_world(&mut self, node: &XmlElement) -> Result<(), String> {
        if pz_math::try_parse_int(Some(node.attribute("version")), 0) != 1 {
            return Err("missing or invalid version".into());
        }
        for element in node.elements() {
            if element.name != "street" {
                return Err(format!("unrecognised element \"{}\"", element.name));
            }
            self.streets.push(parse_street(element)?);
        }
        Ok(())
    }

    /// zombie.worldMap.streets.WorldMapStreets.registerNavZones
    pub fn register_nav_zones(&self, grid: &mut IsoMetaGrid, log: &mut Vec<String>) -> R<()> {
        self.streets
            .iter()
            .try_for_each(|s| s.register_nav_zones(grid, log))
    }
}

/// zombie.worldMap.streets.WorldMapStreetsXML.parseStreet, with parsePoints and parsePoint.
fn parse_street(node: &XmlElement) -> Result<WorldMapStreet, String> {
    let untranslated_text = node.attribute("name");
    let width = pz_math::try_parse_int(Some(node.attribute("width")), 5);
    let mut points = Vec::new();
    for element in node.elements().filter(|e| e.name == "points") {
        for p in element.elements() {
            if java::equals_ignore_case("point", &p.name) {
                points.push((
                    pz_math::try_parse_float(Some(p.attribute("x")), 0.0),
                    pz_math::try_parse_float(Some(p.attribute("y")), 0.0),
                ));
            }
        }
    }
    if string_utils::is_null_or_whitespace(Some(untranslated_text)) || points.is_empty() {
        return Err("invalid street name or points list".into());
    }
    Ok(WorldMapStreet {
        untranslated_text: untranslated_text.to_string(),
        width,
        points,
    })
}

impl WorldMapStreet {
    /// zombie.worldMap.streets.WorldMapStreet.registerNavZones: nothing for a railroad; straight segments become
    /// rectangles, runs of diagonal ones polylines of at most 512 squares from their first point.
    pub fn register_nav_zones(&self, grid: &mut IsoMetaGrid, log: &mut Vec<String>) -> R<()> {
        let name = java::to_lower_case(&self.untranslated_text);
        if RAILROAD_STRINGS
            .iter()
            .any(|s| name.contains(&java::to_lower_case(s)))
        {
            return Ok(());
        }
        let mut line_points: Vec<i32> = Vec::new();
        for w in self.points.windows(2) {
            let (x1, y1) = (w[0].0 as i32, w[0].1 as i32);
            let (x2, y2) = (w[1].0 as i32, w[1].1 as i32);
            if x1 != x2 && y1 != y2 {
                if !line_points.is_empty()
                    && (x2.wrapping_sub(line_points[0]).wrapping_abs() > 512
                        || y2.wrapping_sub(line_points[1]).wrapping_abs() > 512)
                {
                    self.register_nav_zone_polyline(grid, &mut line_points, log)?;
                }
                line_points.extend([x1, y1, x2, y2]);
            } else {
                self.register_nav_zone_polyline(grid, &mut line_points, log)?;
                self.register_nav_zone(grid, (x1, y1), (x2, y2), log);
            }
        }
        self.register_nav_zone_polyline(grid, &mut line_points, log)
    }

    /// zombie.worldMap.streets.WorldMapStreet.registerNavZone
    fn register_nav_zone(
        &self,
        grid: &mut IsoMetaGrid,
        (x1, y1): (i32, i32),
        (x2, y2): (i32, i32),
        log: &mut Vec<String>,
    ) {
        let width = self.width;
        let x = if x1 == x2 { x1 - width / 2 } else { x1.min(x2) };
        let y = if y1 == y2 { y1 - width / 2 } else { y1.min(y2) };
        let zone_width = if y1 == y2 { (x2 - x1).abs() } else { width };
        let zone_height = if x1 == x2 { (y2 - y1).abs() } else { width };
        register_nav_zone2(grid, x, y, zone_width, zone_height, log);
    }

    /// zombie.worldMap.streets.WorldMapStreet.registerNavZonePolyline (registerGeometryZone empties the points).
    fn register_nav_zone_polyline(
        &self,
        grid: &mut IsoMetaGrid,
        line_points: &mut Vec<i32>,
        log: &mut Vec<String>,
    ) -> R<()> {
        if !line_points.is_empty() {
            grid.register_geometry_zone(
                Some(""),
                "Nav",
                0,
                ZoneGeometryType::Polyline,
                line_points,
                None,
                self.width,
                log,
            )?;
        }
        Ok(())
    }
}

/// zombie.worldMap.streets.WorldMapStreet.registerNavZone2: pieces of at most 512 squares.
fn register_nav_zone2(
    grid: &mut IsoMetaGrid,
    x: i32,
    y: i32,
    zone_width: i32,
    zone_height: i32,
    log: &mut Vec<String>,
) {
    if zone_width > 512 {
        register_nav_zone2(grid, x, y, 512, zone_height, log);
        register_nav_zone2(grid, x + 512, y, zone_width - 512, zone_height, log);
    } else if zone_height > 512 {
        register_nav_zone2(grid, x, y, zone_width, 512, log);
        register_nav_zone2(grid, x, y + 512, zone_width, zone_height - 512, log);
    } else {
        grid.register_new_zone(Some(""), Some("Nav"), x, y, 0, zone_width, zone_height, log);
    }
}

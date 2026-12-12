//! `pz-dump lightingvis <root> <save> <worldXa> <worldYa> <chunkGridWidth> <minX> <minY> <maxX> <maxY> <walk file>`:
//! what tests/original_probe/LightingVisProbe.java prints for the ORIGINAL `Lighting64.dll` driven by the original
//! `LightingJNI`, from the port (`lighting_jni` feed + `lighting_native` vision pass): the visibility flags (seen 1,
//! canSee 2, couldSee 4) of the squares around a player walking tests/cutaway_walk.txt, over the chunk window of
//! `chunkload`. The saved `vis` bytes are the squares' seen state (the probe loads the chunks like a client).
use std::fmt::Write as _;
use std::path::Path;

use zomboid_engine::zombie::core::math::pz_math::fastfloor;
use zomboid_engine::zombie::iso::lighting_jni::feed_square;
use zomboid_engine::zombie::iso::lighting_native::{LightingState, LEVEL_OFFSET};

use super::chunkload as chunkload_dump;
use crate::common::ChunkGrid;

struct Pos {
    name: String,
    x: f32,
    y: f32,
    z: f32,
    fx: f32,
    fy: f32,
}

fn read_walk(file: &Path) -> Result<Vec<Pos>, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut l = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let w: Vec<&str> = line.split_whitespace().collect();
        let f = |i: usize| w[i].parse::<f32>().map_err(|e| format!("{line}: {e}"));
        l.push(Pos {
            name: w[0].to_string(),
            x: f(1)?,
            y: f(2)?,
            z: f(3)?,
            fx: f(4)?,
            fy: f(5)?,
        });
    }
    Ok(l)
}

pub fn lightingvis(root: &Path, save: &Path, args: &[String]) -> Result<String, String> {
    let walk = read_walk(Path::new(&args[7]))?;
    let n: Vec<i32> = args[..7]
        .iter()
        .map(|s| s.parse::<i32>().map_err(|e| format!("{s}: {e}")))
        .collect::<Result<_, _>>()?;
    let (xa, ya, width) = (n[0], n[1], n[2]);
    let built = chunkload_dump::build(root, save, &args[..7])?;
    let (wx0, wy0) = (fastfloor(xa as f32 / 8.0), fastfloor(ya as f32 / 8.0));
    // the chunks of the window (IsoChunkMap.chunksSwap placement of the probe): the ones the cell can see
    let loaded: Vec<&_> = built
        .placed
        .iter()
        .filter(|c| {
            let x = c.wx - wx0 + width / 2;
            let y = c.wy - wy0 + width / 2;
            x >= 0 && y >= 0 && x < width && y < width
        })
        .collect();
    let mut all = Vec::new();
    for c in &loaded {
        for z in c.get_min_level()..=c.get_max_level() {
            for s in c.get_squares_for_level(z).iter().flatten() {
                all.push(&**s);
            }
        }
    }
    let grid = ChunkGrid(all.iter().map(|s| ((s.x, s.y, s.z), *s)).collect());
    let player = 0usize;
    let mut st = LightingState::new(wx0 - width / 2, wy0 - width / 2, width);
    // LightingJNI.updateChunk of every loaded chunk, in placement order: levels ascending, y then x
    for c in &loaded {
        for z in c.get_min_level()..=c.get_max_level() {
            for s in c.get_squares_for_level(z).iter().flatten() {
                st.set_square(feed_square(&built.sprites, &built.alias, &grid, s, player));
            }
        }
    }
    let seen_fed = all.iter().filter(|s| s.save.as_ref().is_some_and(|v| v.vis & 1 != 0)).count();
    let mut out = String::new();
    let _ = writeln!(out, "H\t{}\t{wx0}\t{wy0}\t{seen_fed}\t{}", built.placed.len(), all.len());
    let radius = 12;
    for pos in &walk {
        let len = ((pos.fx * pos.fx + pos.fy * pos.fy) as f64).sqrt() as f32;
        let (lx, ly) = if len == 0.0 { (0.0, 0.0) } else { (pos.fx / len, pos.fy / len) };
        let p = &mut st.player;
        p.x = pos.x;
        p.y = pos.y;
        p.z = pos.z + LEVEL_OFFSET as f32;
        p.look_x = lx;
        p.look_y = ly;
        p.see_all = false;
        p.reanimated = false;
        p.fatigue = 0.0;
        p.perception_distance = 3.5;
        p.cone = (144.0f32 - 180.0) / 180.0;
        st.update(true);
        let _ = writeln!(out, "P\t{}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}", pos.name, pos.x, pos.y, pos.z, pos.fx, pos.fy);
        let (px, py) = (fastfloor(pos.x), fastfloor(pos.y));
        for z in 0..=3 {
            for y in py - radius..=py + radius {
                for x in px - radius..=px + radius {
                    use zomboid_engine::zombie::iso::iso_grid_square::GetSquare;
                    if grid.get_grid_square(x, y, z).is_none() {
                        continue;
                    }
                    let Some(f) = st.vis_flags(x, y, z + LEVEL_OFFSET) else {
                        continue;
                    };
                    let _ = writeln!(out, "Q\t{x}\t{y}\t{z}\t{}\t{}{}{}", f & 7, f & 1, (f >> 1) & 1, (f >> 2) & 1);
                }
            }
        }
    }
    Ok(out)
}

pub fn route(a: &[String]) -> Option<Result<String, String>> {
    Some(match a.get(1).map(String::as_str) {
        Some("lightingvis") if a.len() == 12 => lightingvis(Path::new(&a[2]), Path::new(&a[3]), &a[4..]),
        _ => return None,
    })
}

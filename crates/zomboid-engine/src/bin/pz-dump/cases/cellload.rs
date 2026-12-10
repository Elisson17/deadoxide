//! `pz-dump cellload <root> <save> <worldXa> <worldYa> <chunkGridWidth> <minX> <minY> <maxX> <maxY>`: the port's
//! CellLoader.LoadCellBinaryChunk(IsoSpriteManager, int, int), the World Streamer's jobs and IsoWorld.init's
//! setChunkDirect pass, printed as tests/original_probe/CellLoadProbe.java prints the original's.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use zomboid_engine::zombie::core::math::pz_math::fastfloor;
use zomboid_engine::zombie::iso::cell_loader::load_cell_binary_chunk_cell;
use zomboid_engine::zombie::iso::iso_chunk::IsoChunk;
use zomboid_engine::zombie::iso::iso_chunk_map::ChunkStatics;
use zomboid_engine::zombie::iso::world_streamer::{ChunkLoadHost, WorldStreamer};

fn chunk(c: &IsoChunk) -> String {
    format!("{} {} {}", c.wx, c.wy, c.load_id)
}

/// The probe's redirected calls: logged, the data load answers true.
struct Log {
    save: PathBuf,
    out: String,
}

impl ChunkLoadHost for Log {
    fn load_chunk(&mut self, c: &mut IsoChunk, wx: i32, wy: i32) -> bool {
        let disk = self
            .save
            .join("map")
            .join(wx.to_string())
            .join(format!("{wy}.bin"))
            .exists();
        let _ = writeln!(
            self.out,
            "LoadChunk {} {}",
            chunk(c),
            if disk { "disk" } else { "new" }
        );
        true
    }
    fn vehicles_load_chunk(&mut self, c: &mut IsoChunk) {
        let _ = writeln!(self.out, "VehiclesDB2.loadChunk {}", chunk(c));
    }
    fn load_in_world_streamer_thread(&mut self, c: &mut IsoChunk) {
        let _ = writeln!(self.out, "loadInWorldStreamerThread {}", chunk(c));
    }
    fn do_load_gridsquare(&mut self, c: &mut IsoChunk) {
        let _ = writeln!(self.out, "doLoadGridsquare {}", chunk(c));
    }
    fn set_cache(&mut self, c: &mut IsoChunk) {
        let _ = writeln!(self.out, "setCache {}", chunk(c));
    }
    fn update_buildings(&mut self, c: &mut IsoChunk) {
        let _ = writeln!(self.out, "updateBuildings {}", chunk(c));
    }
    fn debug_log(&mut self, line: &str) {
        let _ = writeln!(self.out, "{line}");
    }
    fn on_post_map_load(&mut self, wx: i32, wy: i32) {
        let _ = writeln!(self.out, "event OnPostMapLoad {wx} {wy}");
    }
}

pub fn cellload(save: &Path, args: &[String]) -> Result<String, String> {
    let n: Vec<i32> = args
        .iter()
        .map(|s| s.parse::<i32>().map_err(|e| format!("{s}: {e}")))
        .collect::<Result<_, _>>()?;
    let [xa, ya, width, min_x, min_y, max_x, max_y] = n[..] else {
        return Err(
            "cellload: <worldXa> <worldYa> <chunkGridWidth> <minX> <minY> <maxX> <maxY>".into(),
        );
    };
    let (wx, wy) = (fastfloor(xa as f32 / 8.0), fastfloor(ya as f32 / 8.0));
    let mut st = ChunkStatics {
        chunk_grid_width: width,
        chunk_width_in_tiles: width * 8,
        world_xa: xa,
        world_ya: ya,
        ..ChunkStatics::default()
    };
    let mut h = Log {
        save: save.to_path_buf(),
        out: String::new(),
    };
    // zombie.iso.IsoMetaGrid.isValidChunk over the given bounds
    let valid = |x: i32, y: i32| {
        let (x, y) = (x * 8, y * 8);
        x >= min_x * 256 && x < (max_x + 1) * 256 && y >= min_y * 256 && y < (max_y + 1) * 256
    };
    let mut cell = load_cell_binary_chunk_cell(&mut st, &mut h, valid, false, false, wx, wy)?;
    let mut out = std::mem::take(&mut h.out);
    let _ = writeln!(
        out,
        "cell {} {} current=true instance=true assumedPlayer={}",
        cell.width, cell.height, st.assumed_player
    );
    for m in &cell.chunk_map {
        let _ = writeln!(
            out,
            "chunkMap {} ignore={} world={},{} tiles={},{},{},{} swap={}",
            m.player_id,
            m.ignore,
            m.world_x,
            m.world_y,
            m.x_min_tiles,
            m.x_max_tiles,
            m.y_min_tiles,
            m.y_max_tiles,
            m.chunks_swap_a.len()
        );
    }
    let players = [None; 4];
    let mut loops = 0;
    while st.streamer.is_busy() {
        WorldStreamer::thread_loop(&mut st, &players, &mut h)?;
        loops += 1;
    }
    out.push_str(&std::mem::take(&mut h.out));
    let _ = writeln!(out, "streamer loops {loops}");
    let loaded: Vec<usize> = st.load_grid_square.iter().copied().collect();
    let _ = writeln!(out, "loadGridSquare {}", loaded.len());
    for c in loaded {
        let set = cell.chunk_map[0].set_chunk_direct(&mut st, &mut h, c);
        out.push_str(&std::mem::take(&mut h.out));
        let ch = &st.chunks[c];
        let _ = writeln!(
            out,
            "setChunkDirect {} {set} loaded={} refs={}",
            chunk(ch),
            ch.loaded,
            ch.refs.len()
        );
    }
    let swap = &cell.chunk_map[0].chunks_swap_a;
    let mut filled = 0;
    for (i, c) in swap.iter().enumerate() {
        if let Some(c) = c {
            filled += 1;
            let i = i as i32;
            let _ = writeln!(
                out,
                "slot {} {} {}",
                i % width,
                i / width,
                chunk(&st.chunks[*c])
            );
        }
    }
    let _ = writeln!(out, "slots {filled}/{}", swap.len());
    let mut shared: Vec<_> = st.shared_chunks.iter().collect();
    shared.sort();
    for (k, c) in shared {
        let _ = writeln!(out, "shared {k} {}", chunk(&st.chunks[*c]));
    }
    let _ = writeln!(out, "nextLoadID {}", st.next_load_id);
    Ok(out)
}

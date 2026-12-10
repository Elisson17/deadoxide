//! zombie.vehicles.VehiclesDB2: the save's vehicle store (`vehicles.db`, one row per vehicle with its chunk, position
//! and the bytes `BaseVehicle.save` wrote). Reading only; the port does not write saves.
use super::base_vehicle::BaseVehicle;
use crate::java_nio::ByteBuffer;
use crate::zombie::inventory::inventory_item::ItemFactory;
use crate::zombie::iso::iso_chunk::IsoChunk;

/// zombie.iso.IsoObject.factoryVehicle: the class id `IsoMovingObject.save` writes for a vehicle.
pub const FACTORY_VEHICLE_CLASS_ID: i8 = 33;

/// zombie.vehicles.VehiclesDB2.VehicleBuffer: one row of the store.
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleBuffer {
    pub id: i32,
    pub wx: i32,
    pub wy: i32,
    pub x: f32,
    pub y: f32,
    pub world_version: i32,
    pub in_meta: bool,
    pub bb: Vec<u8>,
}

impl VehicleBuffer {
    /// zombie.vehicles.VehiclesDB2.QueueLoadChunk.vehicleLoaded: `new BaseVehicle(cell)`, then `load` from the bytes
    /// after the serialise flag and class id. On an error the original logs it and deletes the row from the store.
    pub fn load_vehicle(&self, factory: &dyn ItemFactory) -> Result<BaseVehicle, String> {
        let mut b = ByteBuffer::wrap(&self.bb);
        b.set_position(2)?;
        BaseVehicle::load(&mut b, self.world_version, factory)
    }
}

/// zombie.vehicles.VehiclesDB2.SQLStore, the reading part.
#[cfg(not(target_arch = "wasm32"))]
pub struct SqlStore {
    conn: rusqlite::Connection,
}

#[cfg(not(target_arch = "wasm32"))]
impl SqlStore {
    /// Opens `vehicles.db` read-only (the original opens it for writing).
    pub fn open(db: &std::path::Path) -> Result<Self, String> {
        let conn = rusqlite::Connection::open_with_flags(
            db,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| format!("{}: {e}", db.display()))?;
        Ok(SqlStore { conn })
    }

    /// zombie.vehicles.VehiclesDB2.SQLStore.loadChunk (int, int, consumer): the rows of chunk (wx, wy) in the order
    /// SQLite returns them, keeping those whose first byte (serialise) is set and whose class id is a vehicle's.
    pub fn load_chunk(&self, wx: i32, wy: i32) -> Result<Vec<VehicleBuffer>, String> {
        let mut st = self
            .conn
            .prepare(
                "SELECT id, x, y, data, worldversion, inMeta FROM vehicles WHERE wx=? AND wy=?",
            )
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map([wx, wy], |r| {
                Ok(VehicleBuffer {
                    id: r.get(0)?,
                    wx,
                    wy,
                    // ResultSet.getFloat of a REAL column
                    x: r.get::<_, f64>(1)? as f32,
                    y: r.get::<_, f64>(2)? as f32,
                    bb: r.get(3)?,
                    world_version: r.get(4)?,
                    // ResultSet.getBoolean: NULL is false
                    in_meta: r.get::<_, Option<i64>>(5)?.unwrap_or(0) != 0,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            let v = row.map_err(|e| e.to_string())?;
            let serialise = v.bb.first().is_some_and(|&s| s != 0);
            let class_id = v.bb.get(1).map(|&c| c as i8);
            if class_id == Some(FACTORY_VEHICLE_CLASS_ID) && serialise {
                out.push(v);
            }
        }
        Ok(out)
    }

    /// zombie.vehicles.VehiclesDB2.SQLStore.loadChunk (IsoChunk, consumer): the rows of the chunk in the order SQLite
    /// returns them; a row whose serialise byte is set and whose class id is a vehicle's goes to the consumer
    /// (`WorldStreamerThread.vehicleLoaded`, see `VehiclesDb2::load_chunk`). Every exception in the loop is caught,
    /// logged and ends the loop: NULL data (`getBinaryStream` null, `input.read` throws), data shorter than the two
    /// bytes read, an SQL error. Returns the rows taken before that and the exception's text.
    fn load_chunk_rows(&self, wx: i32, wy: i32) -> (Vec<VehicleBuffer>, Option<String>) {
        let mut out = Vec::new();
        let mut st = match self.conn.prepare(
            "SELECT id, x, y, data, worldversion, inMeta FROM vehicles WHERE wx=? AND wy=?",
        ) {
            Ok(st) => st,
            Err(e) => return (out, Some(format!("java.sql.SQLException: {e}"))),
        };
        let mut rows = match st.query([wx, wy]) {
            Ok(rows) => rows,
            Err(e) => return (out, Some(format!("java.sql.SQLException: {e}"))),
        };
        loop {
            let r = match rows.next() {
                Ok(Some(r)) => r,
                Ok(None) => return (out, None),
                Err(e) => return (out, Some(format!("java.sql.SQLException: {e}"))),
            };
            let row = (|| -> rusqlite::Result<_> {
                Ok((
                    r.get::<_, i32>(0)?,
                    // ResultSet.getFloat of a REAL column (NULL is 0)
                    r.get::<_, Option<f64>>(1)?.unwrap_or(0.0) as f32,
                    r.get::<_, Option<f64>>(2)?.unwrap_or(0.0) as f32,
                    r.get::<_, Option<Vec<u8>>>(3)?,
                    // ResultSet.getInt / getBoolean: NULL is 0 / false
                    r.get::<_, Option<i32>>(4)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(5)?.unwrap_or(0) != 0,
                ))
            })();
            let (id, x, y, data, world_version, in_meta) = match row {
                Ok(row) => row,
                Err(e) => return (out, Some(format!("java.sql.SQLException: {e}"))),
            };
            // getBinaryStream of NULL is null: setBytes(InputStream) calls read on it
            let Some(bb) = data else {
                return (out, Some("java.lang.NullPointerException".into()));
            };
            // bb.get() twice: the serialise flag, the class id
            if bb.len() < 2 {
                return (out, Some("java.nio.BufferUnderflowException".into()));
            }
            let serialise = bb[0] != 0;
            let class_id = bb[1] as i8;
            if class_id == FACTORY_VEHICLE_CLASS_ID && serialise {
                out.push(VehicleBuffer {
                    id,
                    wx,
                    wy,
                    x,
                    y,
                    world_version,
                    in_meta,
                    bb,
                });
            }
        }
    }

    /// The chunks that hold vehicles, ordered (for dumps and for loading a region).
    pub fn chunks(&self) -> Result<Vec<(i32, i32)>, String> {
        let mut st = self
            .conn
            .prepare("SELECT DISTINCT wx, wy FROM vehicles ORDER BY wx, wy")
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?;
        rows.map(|r| r.map_err(|e| e.to_string())).collect()
    }

    /// Load all valid serialized vehicle rows within chunk rectangle `[wx0..=wx1, wy0..=wy1]`.
    pub fn load_rect(
        &self,
        wx0: i32,
        wy0: i32,
        wx1: i32,
        wy1: i32,
    ) -> Result<Vec<VehicleBuffer>, String> {
        let mut st = self
            .conn
            .prepare(
                "SELECT id, wx, wy, x, y, data, worldversion, inMeta FROM vehicles \
                 WHERE wx BETWEEN ?1 AND ?2 AND wy BETWEEN ?3 AND ?4 ORDER BY id",
            )
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map([wx0, wx1, wy0, wy1], |r| {
                Ok(VehicleBuffer {
                    id: r.get(0)?,
                    wx: r.get(1)?,
                    wy: r.get(2)?,
                    x: r.get::<_, f64>(3)? as f32,
                    y: r.get::<_, f64>(4)? as f32,
                    bb: r.get(5)?,
                    world_version: r.get(6)?,
                    in_meta: r.get::<_, Option<i64>>(7)?.unwrap_or(0) != 0,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            let v = row.map_err(|e| e.to_string())?;
            let serialise = v.bb.first().is_some_and(|&s| s != 0);
            let class_id = v.bb.get(1).map(|&c| c as i8);
            if class_id == Some(FACTORY_VEHICLE_CLASS_ID) && serialise {
                out.push(v);
            }
        }
        Ok(out)
    }
}

/// One vehicle `VehiclesDB2.WorldStreamerThread.vehicleLoaded` takes for a chunk, up to the cut: its row and the
/// chunk-local square it computes, `(int) (x - wx * 8)`, `(int) (y - wy * 8)` at level 0 (float arithmetic; the
/// square itself is `chunk.getGridSquare(square_x, square_y, 0)`, None when the chunk has none there).
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleLoaded {
    pub buffer: VehicleBuffer,
    pub square_x: i32,
    pub square_y: i32,
}

/// What `VehiclesDB2.loadChunk` gave for one chunk: the vehicles in row order, and the exception SQLStore.loadChunk
/// caught and logged (ExceptionLogger.logException) if one ended its loop.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VehicleChunkLoad {
    pub loaded: Vec<VehicleLoaded>,
    pub exception: Option<String>,
}

/// zombie.vehicles.VehiclesDB2: the world-streamer side, `worldStreamer.store` (an SQLStore; `None` is its
/// `conn == null`: `SQLStore.init` never opened `vehicles.db`, as with Core.isNoSave).
#[cfg(not(target_arch = "wasm32"))]
pub struct VehiclesDb2 {
    pub store: Option<SqlStore>,
}

#[cfg(not(target_arch = "wasm32"))]
impl VehiclesDb2 {
    /// zombie.vehicles.VehiclesDB2.loadChunk(IsoChunk) on the World Streamer thread: WorldStreamerThread.loadChunk →
    /// SQLStore.loadChunk(chunk, this::vehicleLoaded) (nothing without a connection or a chunk). For each row taken,
    /// vehicleLoaded computes the square; the port stops there. NOT PORTED (the caller's part, in order, per vehicle):
    /// `chunk.getGridSquare(square_x, square_y, 0)`, `new BaseVehicle(IsoWorld.instance.currentCell)`,
    /// `setSquare(sq)`, `setCurrent(sq)`, `load(bb, worldVersion)` from byte 2 (`VehicleBuffer::load_vehicle`; on an
    /// exception the original logs "vehicle %d is being deleted because an error occurred loading it" and deletes the
    /// row: `store.removeVehicle(id)`), `sqlId = id`, `vehicle.chunk = chunk`, `softReset()` for a SoftReset job, and
    /// `chunk.vehicles.add(vehicle)`. An exception out of vehicleLoaded would end the row loop like the ones above.
    pub fn load_chunk(&self, chunk: Option<&IsoChunk>) -> VehicleChunkLoad {
        let (Some(store), Some(chunk)) = (&self.store, chunk) else {
            return VehicleChunkLoad::default();
        };
        let (rows, exception) = store.load_chunk_rows(chunk.wx, chunk.wy);
        let loaded = rows
            .into_iter()
            .map(|buffer| {
                let square_x = (buffer.x - chunk.wx.wrapping_mul(8) as f32) as i32;
                let square_y = (buffer.y - chunk.wy.wrapping_mul(8) as f32) as i32;
                VehicleLoaded {
                    buffer,
                    square_x,
                    square_y,
                }
            })
            .collect();
        VehicleChunkLoad { loaded, exception }
    }
}

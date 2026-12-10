//! zombie.savefile.PlayerDBHelper: the players of a save (`players.db`), read for the menu. `Core.noSave` is false
//! there, so its checks are left out.
use std::path::Path;

use rusqlite::{Connection, OptionalExtension};

use crate::zombie::vehicles::vehicle_db_helper;

/// `SELECT isDead FROM localPlayers WHERE id=?` (`ResultSet.getBoolean`: null reads false); a missing file, no row
/// or an error is not alive.
pub(crate) fn alive_in(db_file: &Path, id: i32) -> bool {
    if !db_file.exists() {
        return false;
    }
    let query = || -> rusqlite::Result<Option<bool>> {
        Connection::open(db_file)?
            .query_row("SELECT isDead FROM localPlayers WHERE id=?", [id], |r| {
                Ok(r.get::<_, Option<i64>>(0)?.unwrap_or(0) != 0)
            })
            .optional()
    };
    matches!(query(), Ok(Some(false)))
}

/// zombie.savefile.PlayerDBHelper.isPlayerAlive: `map_p.bin`, then `vehicles.db`, then `players.db`.
pub fn is_player_alive(save_dir: &str, player_sql_id: i32) -> bool {
    let dir = Path::new(save_dir);
    if dir.join("map_p.bin").exists() || vehicle_db_helper::is_player_alive(save_dir, player_sql_id)
    {
        return true;
    }
    player_sql_id != -1 && alive_in(&dir.join("players.db"), player_sql_id)
}

/// zombie.savefile.PlayerDBHelper.getPlayers: (id, name, isDead) of every `localPlayers` row; none without
/// `players.db`.
pub fn get_players(save_dir: &str) -> rusqlite::Result<Vec<(i32, Option<String>, bool)>> {
    let db_file = Path::new(save_dir).join("players.db");
    if !db_file.exists() {
        return Ok(Vec::new());
    }
    let connection = Connection::open(db_file)?;
    let mut statement = connection.prepare("SELECT id, name, isDead FROM localPlayers")?;
    let rows = statement.query_map([], |r| {
        Ok((
            r.get::<_, Option<i32>>(0)?.unwrap_or(0),
            r.get(1)?,
            r.get::<_, Option<i64>>(2)?.unwrap_or(0) != 0,
        ))
    })?;
    rows.collect()
}

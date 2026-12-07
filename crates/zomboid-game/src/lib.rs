//! `zomboid-game`: live 60 Hz game session, snapshot/command contracts, and `zomboid-ctl` IPC.
pub mod commands;
pub mod ipc;
pub mod save_io;
pub mod session;
pub mod snapshot;
pub mod world_stream;

pub use commands::GameCommand;
pub use session::{GameSession, TICK_HZ};
pub use snapshot::{
    BodyPartSnapshot, ClimateSnapshot, ContainerSnapshot, GameSnapshot, ItemSnapshot,
    MoodleSnapshot, PlayerSnapshot, SoundEventSnapshot, TimeSnapshot, ZombieSnapshot,
    ZombieStateKind,
};
pub use world_stream::{ChunkWindow, CHUNK_TILES};

#[cfg(test)]
mod tests {
    use super::*;
    use zomboid_scene::sim::Collision;

    #[test]
    fn movement_combat_and_snapshot_roundtrip() {
        let col = Collision::default();
        let mut session = GameSession::new(10.5, 10.5, 0);
        let zid = session.spawn_zombie(10.5, 11.6, false);
        assert_eq!(zid, 1);

        // Player attacks southward toward the zombie
        session.apply_command(GameCommand::Attack, &col);
        let snap1 = session.snapshot();
        assert_eq!(snap1.zombies.len(), 1);
        assert_eq!(snap1.zombies[0].state, ZombieStateKind::StaggerBack);
        assert!(snap1.zombies[0].health < snap1.zombies[0].max_health);

        // Step past cooldown and finish the zombie
        session.apply_command(GameCommand::StepTicks { ticks: 35 }, &col);
        session.apply_command(
            GameCommand::Aim {
                x: session.snapshot().zombies[0].x,
                y: session.snapshot().zombies[0].y,
                aiming: true,
            },
            &col,
        );
        session.apply_command(GameCommand::Attack, &col);
        let snap2 = session.snapshot();
        assert_eq!(snap2.zombies[0].state, ZombieStateKind::Dead);

        // JSON snapshot roundtrip
        let json = serde_json::to_string(&snap2).expect("serialize snapshot");
        let parsed: GameSnapshot = serde_json::from_str(&json).expect("deserialize snapshot");
        assert_eq!(parsed, snap2);
    }

    #[cfg(unix)]
    #[test]
    fn unix_ipc_state_and_command_roundtrip() {
        let col = Collision::default();
        let mut session = GameSession::new(5.0, 5.0, 0);
        let sock =
            std::env::temp_dir().join(format!("zomboid-game-ipc-test-{}.sock", std::process::id()));
        let server = ipc::unix::IpcServer::bind(&sock).expect("bind");
        let sock_client = sock.clone();
        let handle = std::thread::spawn(move || {
            let r1 = ipc::unix::send_request(
                &sock_client,
                &ipc::IpcRequest::Command {
                    command: GameCommand::StepTicks { ticks: 10 },
                },
            )
            .expect("send cmd");
            let r2 =
                ipc::unix::send_request(&sock_client, &ipc::IpcRequest::State).expect("send state");
            (r1, r2)
        });

        let mut handled = 0;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while handled < 2 && std::time::Instant::now() < deadline {
            server.poll(|req| {
                handled += 1;
                match req {
                    ipc::IpcRequest::State => ipc::IpcResponse::Ok {
                        state: Some(Box::new(session.snapshot())),
                        message: None,
                    },
                    ipc::IpcRequest::Command { command } => {
                        session.apply_command(command, &col);
                        ipc::IpcResponse::Ok {
                            state: Some(Box::new(session.snapshot())),
                            message: None,
                        }
                    }
                    ipc::IpcRequest::Shot { .. } => ipc::IpcResponse::Ok {
                        state: None,
                        message: Some("ok".into()),
                    },
                }
            });
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        let (_, r2) = handle.join().expect("client thread");
        match r2 {
            ipc::IpcResponse::Ok {
                state: Some(st), ..
            } => assert_eq!(st.tick, 10),
            other => panic!("unexpected response: {other:?}"),
        }
    }

    #[test]
    fn from_real_save_loads_time_player_and_containers() {
        let save_dir = std::path::Path::new(
            "/Users/lakomoor/ported/ProjectZomboid/zomboid-rs/profile/Saves/Sandbox/2026-11-07_22-34-13",
        );
        if !save_dir.join("players.db").is_file() {
            return;
        }
        let game_root = std::path::Path::new("/Users/lakomoor/ported/ProjectZomboid");
        let session = GameSession::from_save(save_dir, game_root).expect("load real save");
        let snap = session.snapshot();

        // Exact player position & health from players.db
        let expected_player = zomboid_content::save::load_player(&save_dir.join("players.db"))
            .expect("read players.db")
            .expect("player row");
        assert!((snap.player.x - expected_player.x as f32).abs() < 1e-3);
        assert!((snap.player.y - expected_player.y as f32).abs() < 1e-3);
        assert_eq!(snap.player.z, expected_player.z);
        assert_eq!(snap.player.dead, expected_player.dead);
        if !expected_player.dead {
            assert!(snap.player.health > 0.0);
        }

        // Exact game time from map_t.bin
        let expected_time = zomboid_content::save::load_game_time(&save_dir.join("map_t.bin"))
            .expect("read map_t.bin");
        assert_eq!(snap.time.year, expected_time.year);
        assert_eq!(snap.time.month, expected_time.month_index);
        assert_eq!(snap.time.day, expected_time.day_index);
        assert_eq!(snap.time.nights_survived, expected_time.nights_survived);
        assert!((snap.time.time_of_day - expected_time.time_of_day).abs() < 1e-4);

        // Inventory & nearby containers populated with real items
        assert!(!snap.player.inventory.items.is_empty());
        assert!(!snap.containers.is_empty());
        assert!(snap.containers.iter().all(|c| !c.items.is_empty()));

        // Authentic climate computed from loaded time
        assert!((0.2..=1.0).contains(&snap.climate.ambient_light));
        assert!((-20.0..=45.0).contains(&snap.climate.temperature_c));
    }

    #[test]
    fn save_snapshot_json_roundtrip() {
        let col = Collision::default();
        let mut session = GameSession::new(42.5, 88.25, 0);
        session.game_time.year = 1993;
        session.game_time.month = 6;
        session.game_time.day = 8;
        session.game_time.time_of_day = 14.5;
        session.refresh_climate();
        session.spawn_zombie(45.0, 89.0, true);
        session.apply_command(GameCommand::StepTicks { ticks: 5 }, &col);

        let path = std::env::temp_dir().join(format!(
            "zomboid-game-snapshot-roundtrip-{}.json",
            std::process::id()
        ));
        session
            .save_snapshot_json(&path)
            .expect("save_snapshot_json");
        let restored = GameSession::from_snapshot_json(&path).expect("from_snapshot_json");
        let _ = std::fs::remove_file(&path);

        assert_eq!(restored.snapshot(), session.snapshot());

        // Also test via GameCommand::SaveGame
        let path2 =
            std::env::temp_dir().join(format!("zomboid-game-cmd-save-{}.json", std::process::id()));
        session.apply_command(
            GameCommand::SaveGame {
                path: path2.to_string_lossy().into_owned(),
            },
            &col,
        );
        let restored2 = GameSession::from_snapshot_json(&path2).expect("from cmd save");
        let _ = std::fs::remove_file(&path2);
        assert_eq!(restored2.snapshot(), session.snapshot());
    }

    #[test]
    fn climate_curve_and_body_damage_moodles() {
        let col = Collision::default();
        let mut session = GameSession::new(10.0, 10.0, 0);

        // July afternoon should be warm and bright
        session.game_time.month = 6;
        session.game_time.day = 15;
        session.game_time.time_of_day = 14.0;
        session.step_one(&col);
        let july_day = session.climate_snapshot();
        assert!(july_day.ambient_light > 0.95);
        assert!(july_day.temperature_c > 22.0);

        // January midnight should be cold and dark
        session.game_time.month = 0;
        session.game_time.day = 15;
        session.game_time.time_of_day = 2.0;
        session.step_one(&col);
        let jan_night = session.climate_snapshot();
        assert!((jan_night.ambient_light - 0.20).abs() < 0.01);
        assert!(jan_night.temperature_c < 5.0);
        assert!(july_day.temperature_c > jan_night.temperature_c + 15.0);

        // Zombie bite injures a specific BodyPart, causes bleeding & pain moodles, and bandage stems it
        session.spawn_zombie(10.2, 10.2, false);
        session.apply_command(GameCommand::StepTicks { ticks: 5 }, &col);
        assert!(session.bleeding_parts() >= 1);
        let parts = session.body_parts_snapshot();
        assert_eq!(parts.len(), 17);
        assert!(parts.iter().any(|p| p.bleeding && p.health < 100.0));
        let snap = session.snapshot();
        assert!(snap.player.moodles.iter().any(|m| m.id == "Bleeding"));

        // Use bandage (slot 1 in starter inventory) to stem bleeding
        let bandage_slot = snap
            .player
            .inventory
            .items
            .iter()
            .position(|i| i.category == "FirstAid")
            .expect("starter bandage");
        session.apply_command(GameCommand::UseItem { slot: bandage_slot }, &col);
        assert_eq!(session.bleeding_parts(), 0);
        assert!(session.body_parts_snapshot().iter().any(|p| p.bandaged));
    }
}

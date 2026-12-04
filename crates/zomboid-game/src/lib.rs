//! `zomboid-game`: live 60 Hz game session, snapshot/command contracts, and `zomboid-ctl` IPC.
pub mod commands;
pub mod ipc;
pub mod session;
pub mod snapshot;

pub use commands::GameCommand;
pub use session::{GameSession, TICK_HZ};
pub use snapshot::{
    ClimateSnapshot, ContainerSnapshot, GameSnapshot, ItemSnapshot, MoodleSnapshot, PlayerSnapshot,
    SoundEventSnapshot, TimeSnapshot, ZombieSnapshot, ZombieStateKind,
};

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
}

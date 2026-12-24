//! zombie.core.physics.Bullet: the player's own PZBullet library, run in the game's bundled JVM (as `population_bridge`
//! does with PZPopMan). The host is `tools/bullet_bridge`, our own sources; no game class is opened. Commands go one
//! way and in order; only `read` and the constraint commands wait, so a frame costs one round trip.
//! Deviation: `Bullet.onVehicleConstraintImpulse` runs inside the step in the original (a tow that breaks lets go
//! there); here the impulses of a frame come back with `read`, after its last sub-step.
use std::fs;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::population_bridge::{kill_and_reap, lock, plain, PrivateCache, Watchdog};

const MAGIC: i32 = 0x505a_4231;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const STARTUP_TIMEOUT: Duration = Duration::from_secs(60);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);

macro_rules! class {
    ($path:literal) => {
        (
            $path,
            include_bytes!(concat!(
                "../../../../tools/bullet_bridge/classes/",
                $path
            )) as &[u8],
        )
    };
}
/// The host's classes (`tools/bullet_bridge/build.sh`): the game ships a JRE, without javac.
const CLASSES: [(&str, &[u8]); 4] = [
    class!("BulletBridgeMain.class"),
    class!("zombie/core/physics/Bullet.class"),
    class!("zombie/core/skinnedmodel/model/SkeletonBone.class"),
    class!("zombie/debug/DebugLog.class"),
];

/// One vehicle of `Bullet.getVehiclePhysics`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VehiclePhysics {
    pub id: i32,
    pub origin: [f32; 3],
    /// x, y, z, w
    pub rotation: [f32; 4],
    pub velocity: [f32; 3],
    pub speed: f32,
    pub is_collide: f32,
    /// steering, rotation, skidInfo, suspensionLength
    pub wheels: Vec<[f32; 4]>,
}

/// The arguments of `Bullet.onVehicleConstraintImpulse`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConstraintImpulse {
    pub id: i32,
    pub vehicle_a: i32,
    pub vehicle_b: i32,
    pub impulse: f32,
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

/// The arguments of a command: Java's DataOutput order (big-endian).
#[derive(Default)]
struct Args(Vec<u8>);

impl Args {
    fn i(mut self, v: i32) -> Self {
        self.0.extend(v.to_be_bytes());
        self
    }
    fn b(mut self, v: bool) -> Self {
        self.0.push(u8::from(v));
        self
    }
    fn f(mut self, v: &[f32]) -> Self {
        for v in v {
            self.0.extend(v.to_be_bytes());
        }
        self
    }
    fn bytes(self, v: &[u8]) -> Self {
        let mut a = self.i(v.len() as i32);
        a.0.extend(v);
        a
    }
    fn floats(self, v: &[f32]) -> Self {
        self.i(v.len() as i32).f(v)
    }
}

pub struct BulletBridge {
    child: Arc<Mutex<Child>>,
    watchdog: Watchdog,
    failed: bool,
    input: BufWriter<ChildStdin>,
    output: BufReader<ChildStdout>,
    _cache: PrivateCache,
}

impl BulletBridge {
    /// zombie.core.physics.Bullet.init: loads the library and runs `initPZBullet`.
    pub fn start(game_root: &Path) -> io::Result<Self> {
        let game_root = plain(game_root.canonicalize()?);
        let (java, library) = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            ("jre64/bin/java", "natives/libPZBullet64.so")
        } else if cfg!(all(windows, target_arch = "x86_64")) {
            ("jre64/bin/java.exe", "PZBullet64.dll")
        } else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "the physics bridge runs on Windows and Linux x86_64 only",
            ));
        };
        let (java, library) = (game_root.join(java), game_root.join(library));
        for file in [&java, &library] {
            if !file.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("missing {}", file.display()),
                ));
            }
        }
        let cache = PrivateCache::create()?;
        let classes = cache.0.join("classes");
        for (name, bytes) in CLASSES {
            let file = classes.join(name);
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(file, bytes)?;
        }
        let mut command = Command::new(java);
        command
            .args(["--enable-native-access=ALL-UNNAMED", "-Xmx64m"])
            .args(["-XX:+UseSerialGC", "-XX:TieredStopAtLevel=1"])
            .arg("-cp")
            .arg(&classes)
            .arg("BulletBridgeMain")
            .arg(library)
            .current_dir(&cache.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn()?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            kill_and_reap(&mut child);
            return Err(io::Error::other("physics bridge pipes unavailable"));
        };
        let child = Arc::new(Mutex::new(child));
        let watchdog = match Watchdog::start(Arc::clone(&child)) {
            Ok(watchdog) => watchdog,
            Err(error) => {
                kill_and_reap(&mut lock(&child));
                return Err(error);
            }
        };
        let mut bridge = Self {
            child,
            watchdog,
            failed: false,
            input: BufWriter::with_capacity(1 << 16, input),
            output: BufReader::new(output),
            _cache: cache,
        };
        bridge.request(STARTUP_TIMEOUT, |b| {
            if b.read_int()? == MAGIC {
                Ok(())
            } else {
                Err(invalid("physics bridge start response mismatch"))
            }
        })?;
        Ok(bridge)
    }

    /// A frame that failed cannot be sent again (the library may have stepped): the bridge ends there.
    fn request<T>(
        &mut self,
        timeout: Duration,
        operation: impl FnOnce(&mut Self) -> io::Result<T>,
    ) -> io::Result<T> {
        if self.failed {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "the physics bridge ended after an earlier failure",
            ));
        }
        self.watchdog.arm(timeout)?;
        let result = operation(self);
        let result = if self.watchdog.disarm() {
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the physics library did not answer in time",
            ))
        } else {
            result
        };
        if result.is_err() {
            self.failed = true;
            kill_and_reap(&mut lock(&self.child));
        }
        result
    }

    fn read_int(&mut self) -> io::Result<i32> {
        let mut b = [0; 4];
        self.output.read_exact(&mut b)?;
        Ok(i32::from_be_bytes(b))
    }
    fn read_floats<const N: usize>(&mut self) -> io::Result<[f32; N]> {
        let mut out = [0.0; N];
        for v in &mut out {
            *v = f32::from_bits(self.read_int()? as u32);
        }
        Ok(out)
    }

    fn send(&mut self, op: u8, args: Args) -> io::Result<()> {
        self.request(REQUEST_TIMEOUT, |b| {
            b.input.write_all(&[op])?;
            b.input.write_all(&args.0)
        })
    }
    fn ask(&mut self, op: u8, args: Args) -> io::Result<i32> {
        self.request(REQUEST_TIMEOUT, |b| {
            b.input.write_all(&[op])?;
            b.input.write_all(&args.0)?;
            b.input.flush()?;
            b.read_int()
        })
    }

    /// Bullet.initWorld: the meta grid's bounds in cells, the world offset in squares.
    pub fn init_world(&mut self, bounds: [i32; 4], offset: [i32; 2]) -> io::Result<()> {
        let args = bounds.iter().chain(&offset);
        self.send(1, args.fold(Args::default(), |a, v| a.i(*v)))
    }
    pub fn destroy_world(&mut self) -> io::Result<()> {
        self.send(30, Args::default())
    }
    /// Bullet.activateChunkMap: the chunk map's lowest chunk and its width.
    pub fn activate_chunk_map(&mut self, player: i32, wx: i32, wy: i32, w: i32) -> io::Result<()> {
        self.send(2, Args::default().i(player).i(wx).i(wy).i(w))
    }
    /// Bullet.scrollChunkMapLeft (0), Right (1), Up (2) and Down (3).
    pub fn scroll_chunk_map(&mut self, player: i32, direction: i32) -> io::Result<()> {
        self.send(3, Args::default().i(player).i(direction))
    }
    pub fn set_chunk_min_max_level(
        &mut self,
        wx: i32,
        wy: i32,
        min: i32,
        max: i32,
    ) -> io::Result<()> {
        self.send(29, Args::default().i(wx).i(wy).i(min).i(max))
    }
    /// IsoChunkLevel.physicsCheck = true: `command` is what Bullet.beginUpdateChunk, updateChunk and endUpdateChunk
    /// would send for the level, which the host keeps until the library asks for it.
    pub fn level_changed(
        &mut self,
        wx: i32,
        wy: i32,
        level: i32,
        command: &[u8],
    ) -> io::Result<()> {
        self.send(8, Args::default().i(wx).i(wy).i(level).bytes(command))
    }
    pub fn clear_physics_meshes(&mut self) -> io::Result<()> {
        self.send(4, Args::default())
    }
    pub fn define_physics_mesh(
        &mut self,
        id: i32,
        compound: bool,
        points: &[f32],
    ) -> io::Result<()> {
        self.send(5, Args::default().i(id).b(compound).floats(points))
    }
    pub fn define_vehicle_physics_mesh(
        &mut self,
        script: &str,
        shape: i32,
        points: &[f32],
    ) -> io::Result<()> {
        let args = Args::default().bytes(script.as_bytes());
        self.send(6, args.i(shape).floats(points))
    }
    pub fn define_vehicle_script(&mut self, name: &str, params: &[f32]) -> io::Result<()> {
        self.send(7, Args::default().bytes(name.as_bytes()).floats(params))
    }
    pub fn add_vehicle(
        &mut self,
        id: i32,
        origin: [f32; 3],
        rotation: [f32; 4],
        script: &str,
    ) -> io::Result<()> {
        let args = Args::default().i(id).f(&origin).f(&rotation);
        self.send(9, args.bytes(script.as_bytes()))
    }
    pub fn remove_vehicle(&mut self, id: i32) -> io::Result<()> {
        self.send(10, Args::default().i(id))
    }
    pub fn control_vehicle(
        &mut self,
        id: i32,
        engine_force: f32,
        brake: f32,
        steering: f32,
    ) -> io::Result<()> {
        let args = Args::default().i(id);
        self.send(11, args.f(&[engine_force, brake, steering]))
    }
    pub fn set_vehicle_active(&mut self, id: i32, active: bool) -> io::Result<()> {
        self.send(12, Args::default().i(id).b(active))
    }
    pub fn set_vehicle_static(&mut self, id: i32, is_static: bool) -> io::Result<()> {
        self.send(13, Args::default().i(id).b(is_static))
    }
    pub fn apply_central_force(&mut self, id: i32, force: [f32; 3]) -> io::Result<()> {
        self.send(14, Args::default().i(id).f(&force))
    }
    pub fn apply_torque(&mut self, id: i32, torque: [f32; 3]) -> io::Result<()> {
        self.send(15, Args::default().i(id).f(&torque))
    }
    pub fn teleport_vehicle(
        &mut self,
        id: i32,
        origin: [f32; 3],
        rotation: [f32; 4],
    ) -> io::Result<()> {
        self.send(16, Args::default().i(id).f(&origin).f(&rotation))
    }
    pub fn set_tire_inflation(&mut self, id: i32, wheel: i32, inflation: f32) -> io::Result<()> {
        self.send(17, Args::default().i(id).i(wheel).f(&[inflation]))
    }
    pub fn set_tire_removed(&mut self, id: i32, wheel: i32, removed: bool) -> io::Result<()> {
        self.send(18, Args::default().i(id).i(wheel).b(removed))
    }
    pub fn set_vehicle_params(&mut self, id: i32, params: &[f32]) -> io::Result<()> {
        self.send(19, Args::default().i(id).floats(params))
    }
    pub fn set_vehicle_mass(&mut self, id: i32, mass: f32) -> io::Result<()> {
        self.send(20, Args::default().i(id).f(&[mass]))
    }
    pub fn set_vehicle_velocity_multiplier(
        &mut self,
        id: i32,
        max_speed: f32,
        multiplier: f32,
    ) -> io::Result<()> {
        self.send(21, Args::default().i(id).f(&[max_speed, multiplier]))
    }
    pub fn add_point_constraint(&mut self, a: i32, b: i32, points: [f32; 6]) -> io::Result<i32> {
        self.ask(22, Args::default().i(a).i(b).f(&points))
    }
    pub fn add_6dof_constraint(&mut self, a: i32, b: i32, params: [f32; 18]) -> io::Result<i32> {
        self.ask(23, Args::default().i(a).i(b).f(&params))
    }
    /// The two points, then the length.
    pub fn add_rope_constraint(&mut self, a: i32, b: i32, params: [f32; 7]) -> io::Result<i32> {
        self.ask(24, Args::default().i(a).i(b).f(&params))
    }
    pub fn set_constraint_erp(&mut self, id: i32, erp: f32, axis: i32) -> io::Result<()> {
        self.send(25, Args::default().i(id).f(&[erp]).i(axis))
    }
    pub fn remove_constraint(&mut self, id: i32) -> io::Result<()> {
        self.send(26, Args::default().i(id))
    }
    /// Bullet.stepSimulation(0.01F, 0, 0.0F)
    pub fn step(&mut self) -> io::Result<()> {
        self.send(27, Args::default())
    }

    /// Bullet.getVehiclePhysics of every vehicle, and the constraint impulses since the last read.
    pub fn read(&mut self) -> io::Result<(Vec<VehiclePhysics>, Vec<ConstraintImpulse>)> {
        self.request(REQUEST_TIMEOUT, |b| {
            b.input.write_all(&[28])?;
            b.input.flush()?;
            let mut vehicles = Vec::new();
            loop {
                let n = b.read_int()?;
                if n == 0 {
                    break;
                }
                if !(0..=8192).contains(&n) {
                    return Err(invalid("invalid vehicle count"));
                }
                for _ in 0..n {
                    let [id, x, y, z, qx, qy, qz, qw, vx, vy, vz, speed, is_collide, wheels] =
                        b.read_floats()?;
                    let mut v = VehiclePhysics {
                        id: id as i32,
                        origin: [x, y, z],
                        rotation: [qx, qy, qz, qw],
                        velocity: [vx, vy, vz],
                        speed,
                        is_collide,
                        wheels: Vec::with_capacity(4),
                    };
                    for _ in 0..wheels as i32 {
                        v.wheels.push(b.read_floats()?);
                    }
                    vehicles.push(v);
                }
            }
            let n = b.read_int()?;
            let mut impulses = Vec::new();
            for _ in 0..n {
                impulses.push(ConstraintImpulse {
                    id: b.read_int()?,
                    vehicle_a: b.read_int()?,
                    vehicle_b: b.read_int()?,
                    impulse: f32::from_bits(b.read_int()? as u32),
                });
            }
            Ok((vehicles, impulses))
        })
    }
}

impl Drop for BulletBridge {
    fn drop(&mut self) {
        if !self.failed {
            let _ = self.request(SHUTDOWN_TIMEOUT, |b| {
                b.input.write_all(&[0])?;
                b.input.flush()?;
                let deadline = Instant::now() + SHUTDOWN_TIMEOUT;
                while lock(&b.child).try_wait()?.is_none() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Ok(())
            });
        }
        kill_and_reap(&mut lock(&self.child));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn embedded_classes_are_current() {
        let mut hash = Sha256::new();
        for source in [
            include_str!("../../../../tools/bullet_bridge/BulletBridgeMain.java"),
            include_str!("../../../../tools/bullet_bridge/zombie/core/physics/Bullet.java"),
            include_str!("../../../../tools/bullet_bridge/zombie/debug/DebugLog.java"),
            include_str!(
                "../../../../tools/bullet_bridge/zombie/core/skinnedmodel/model/SkeletonBone.java"
            ),
        ] {
            hash.update(source.replace('\r', ""));
        }
        assert_eq!(
            format!("{:x}", hash.finalize()),
            include_str!("../../../../tools/bullet_bridge/classes/sources.sha256").trim(),
            "run sh tools/bullet_bridge/build.sh"
        );
    }

    /// The installed library: a world without a vehicle steps and answers.
    #[test]
    fn original_library_steps() -> io::Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        if !root.join("projectzomboid.jar").is_file() {
            return Ok(());
        }
        let mut b = BulletBridge::start(&root)?;
        b.init_world([32, 45, 33, 46], [32 * 256, 45 * 256])?;
        b.activate_chunk_map(0, 1024, 1440, 13)?;
        b.step()?;
        assert_eq!(b.read()?, (vec![], vec![]));
        Ok(())
    }
}

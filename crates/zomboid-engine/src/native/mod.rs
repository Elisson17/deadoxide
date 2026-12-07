//! Ports of the native libraries the game calls through JNI (the Java side is in `zombie::**`).
pub mod assimp;
pub mod bink;
pub mod clipper2;
pub mod earcut;
pub mod fmod;
#[cfg(not(target_arch = "wasm32"))]
pub mod population_bridge;

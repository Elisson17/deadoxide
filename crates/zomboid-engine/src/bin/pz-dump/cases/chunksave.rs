//! pz-dump chunksave: moved out of pz-dump.rs unchanged (see `route` for the arms).

use std::path::Path;
use crate::common::{chunksave};



pub fn route(a: &[String]) -> Option<Result<String, String>> {
    Some(match a.get(1).map(String::as_str) {
        Some("chunksave" | "corpsesave") if a.len() == 4 => chunksave(Path::new(&a[2]), Path::new(&a[3])),
        _ => return None,
    })
}

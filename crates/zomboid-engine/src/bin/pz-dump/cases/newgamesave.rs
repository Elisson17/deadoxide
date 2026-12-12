//! pz-dump newgamesave: bytes of the original new-game map version file.

use std::fmt::Write as _;
use std::path::Path;
use zomboid_engine::zombie::iso::world_version::write_map_ver;
use zomboid_engine::zombie::world::dictionary_data::DictionaryData;

/// zombie.GameWindow.save(boolean): write and print each `map_ver.bin` fixture in the scratch save.
fn newgamesave(scratch: &Path, source: &Path) -> Result<String, String> {
    let cases = [
        ("rosewood", Some("Muldraugh, KY")),
        (
            "map-list",
            Some("Brandenburg, KY;Echo Creek, KY;Muldraugh, KY"),
        ),
        ("empty", Some("")),
        ("null", None),
        ("utf16", Some("Café € 😀")),
    ];
    let mut out = String::new();
    for (label, map) in cases {
        let dir = scratch.join(format!("rust-{label}"));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let bytes = write_map_ver(map);
        std::fs::write(dir.join("map_ver.bin"), &bytes).map_err(|e| e.to_string())?;
        let _ = write!(out, "map_ver {label} {} ", bytes.len());
        for byte in bytes {
            let _ = write!(out, "{byte:02x}");
        }
        out.push('\n');
    }
    for (label, dictionary) in [
        ("empty", DictionaryData::new_empty()),
        (
            "loaded",
            DictionaryData::load_from_byte_buffer(
                &std::fs::read(source).map_err(|e| e.to_string())?,
            )?,
        ),
    ] {
        let dir = scratch.join(format!("rust-dictionary-{label}"));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let bytes = dictionary.save_to_byte_buffer()?;
        std::fs::write(dir.join("WorldDictionary.bin"), &bytes).map_err(|e| e.to_string())?;
        let _ = write!(out, "dictionary {label} {} ", bytes.len());
        for byte in bytes {
            let _ = write!(out, "{byte:02x}");
        }
        out.push('\n');
    }
    Ok(out)
}

pub fn route(a: &[String]) -> Option<Result<String, String>> {
    Some(match a.get(1).map(String::as_str) {
        Some("newgamesave") if a.len() == 5 => newgamesave(Path::new(&a[3]), Path::new(&a[4])),
        _ => return None,
    })
}

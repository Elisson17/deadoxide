//! zombie.characters.BodyDamage.Fitness: muscle stiffness and exercise regularity, as a save stores them.
use std::collections::BTreeMap;

use crate::java_nio::{read_string, write_string, ByteBuffer, ByteBufferWriter};

/// zombie.characters.BodyDamage.Fitness, the saved maps (HashMaps in the original; ordered here). `load` adds to the
/// maps of a fresh Fitness.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fitness {
    pub stiffness_inc_map: BTreeMap<String, f32>,
    pub stiffness_timer_map: BTreeMap<String, i32>,
    pub regularity_map: BTreeMap<String, f32>,
    pub bodypart_to_inc_stiffness: Vec<String>,
    pub exe_timer: BTreeMap<String, i64>,
}

impl Fitness {
    /// zombie.characters.BodyDamage.Fitness.save: five collections in field order, with the original HashMap
    /// iteration order for each keyed collection.
    pub fn save(&self, output: &mut ByteBufferWriter) {
        fn ordered<T>(map: &BTreeMap<String, T>) -> Vec<(&String, &T)> {
            let entries: Vec<_> = map.iter().collect();
            let keys: Vec<_> = entries.iter().map(|(key, _)| key.as_str()).collect();
            crate::java::hash_map_order(&keys)
                .into_iter()
                .map(|index| entries[index])
                .collect()
        }
        output.put_int(self.stiffness_inc_map.len() as i32);
        for (key, value) in ordered(&self.stiffness_inc_map) {
            write_string(output, Some(key));
            output.put_float(*value);
        }
        output.put_int(self.stiffness_timer_map.len() as i32);
        for (key, value) in ordered(&self.stiffness_timer_map) {
            write_string(output, Some(key));
            output.put_int(*value);
        }
        output.put_int(self.regularity_map.len() as i32);
        for (key, value) in ordered(&self.regularity_map) {
            write_string(output, Some(key));
            output.put_float(*value);
        }
        output.put_int(self.bodypart_to_inc_stiffness.len() as i32);
        for name in &self.bodypart_to_inc_stiffness {
            write_string(output, Some(name));
        }
        output.put_int(self.exe_timer.len() as i32);
        for (key, value) in ordered(&self.exe_timer) {
            write_string(output, Some(key));
            output.put_long(*value);
        }
    }

    /// zombie.characters.BodyDamage.Fitness.load
    pub fn load(b: &mut ByteBuffer) -> Result<Self, String> {
        let mut f = Fitness::default();
        for _ in 0..b.get_int()? {
            let k = read_string(b)?;
            f.stiffness_inc_map.insert(k, b.get_float()?);
        }
        for _ in 0..b.get_int()? {
            let k = read_string(b)?;
            f.stiffness_timer_map.insert(k, b.get_int()?);
        }
        for _ in 0..b.get_int()? {
            let k = read_string(b)?;
            f.regularity_map.insert(k, b.get_float()?);
        }
        for _ in 0..b.get_int()? {
            f.bodypart_to_inc_stiffness.push(read_string(b)?);
        }
        for _ in 0..b.get_int()? {
            let k = read_string(b)?;
            f.exe_timer.insert(k, b.get_long()?);
        }
        Ok(f)
    }
}

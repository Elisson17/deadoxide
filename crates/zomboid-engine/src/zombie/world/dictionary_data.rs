//! zombie.world.DictionaryData: a save's `WorldDictionary.bin`, the id tables chunk saves refer to (item and entity
//! registry ids, object-name ids, sprite-name ids) plus the string and script registers.
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use crate::java_nio::{
    read_string, write_string, BitHeaderRead, BitHeaderWrite, ByteBlock, ByteBuffer,
    ByteBufferWriter, HeaderSize,
};
use crate::zombie::iso::sprite::iso_sprite_manager::IsoSpriteManager;

/// zombie.world.DictionaryInfo (ItemInfo and EntityInfo share it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictionaryInfo {
    pub registry_id: i16,
    pub module_name: String,
    pub name: String,
    pub full_type: String,
    pub mod_id: String,
    pub is_modded: bool,
    pub exists_as_vanilla: bool,
    pub obsolete: bool,
    pub removed: bool,
    pub mod_overrides: Option<Vec<String>>,
}

/// zombie.world.DictionaryStringInfo
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictionaryStringInfo {
    pub registry_id: i16,
    pub string: String,
    pub is_loaded: bool,
}

/// zombie.world.DictionaryScriptInfo
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictionaryScriptInfo {
    pub registry_id: i16,
    pub version: i64,
    pub name: String,
    pub is_loaded: bool,
}

/// zombie.world.StringDictionary.StringRegister / zombie.world.ScriptsDictionary.ScriptRegister: entries by id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Register<T> {
    pub name: &'static str,
    pub next_id: i16,
    pub by_id: BTreeMap<i16, T>,
}

/// zombie.world.StringDictionary.registers (in declaration order).
pub const STRING_REGISTERS: [&str; 1] = ["Generic"];
/// zombie.world.ScriptsDictionary.registers (in declaration order).
pub const SCRIPT_REGISTERS: [&str; 3] = [
    "SpriteConfigs",
    "SpriteOverlayConfigs",
    "ContextMenuConfigs",
];

/// zombie.world.DictionaryData
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictionaryData {
    pub version: i32,
    pub next_info_id: i16,
    pub next_object_name_id: i8,
    pub next_sprite_name_id: i32,
    pub mod_ids: Vec<String>,
    pub modules: Vec<String>,
    /// itemIdToInfoMap
    pub items: BTreeMap<i16, DictionaryInfo>,
    /// itemTypeToInfoMap, as full type -> registry id
    pub item_types: HashMap<String, i16>,
    pub entities: BTreeMap<i16, DictionaryInfo>,
    pub entity_types: HashMap<String, i16>,
    /// objectIdToNameMap
    pub object_names: BTreeMap<i8, String>,
    pub object_ids: HashMap<String, i8>,
    /// spriteIdToNameMap
    pub sprite_names: BTreeMap<i32, String>,
    pub sprite_ids: HashMap<String, i32>,
    pub string_registers: Vec<Register<DictionaryStringInfo>>,
    pub script_registers: Vec<Register<DictionaryScriptInfo>>,
}

/// `modules.get(modules.size() > 127 ? bb.getShort() : bb.get())`
fn index_into<'a>(list: &'a [String], b: &mut ByteBuffer) -> Result<&'a String, String> {
    let i = if list.len() > 127 {
        i32::from(b.get_short()?)
    } else {
        i32::from(b.get()?)
    };
    usize::try_from(i)
        .ok()
        .and_then(|i| list.get(i))
        .ok_or_else(|| {
            format!(
                "java.lang.IndexOutOfBoundsException: Index {i} out of bounds for length {}",
                list.len()
            )
        })
}

impl DictionaryInfo {
    /// zombie.world.DictionaryInfo.load
    fn load(b: &mut ByteBuffer, mod_ids: &[String], modules: &[String]) -> Result<Self, String> {
        let registry_id = b.get_short()?;
        let module_name = index_into(modules, b)?.clone();
        let name = read_string(b)?;
        let full_type = format!("{module_name}.{name}");
        let bits = i32::from(b.get()?);
        let has = |f: i32| bits & f == f;
        let (mod_id, is_modded) = if has(1) {
            (index_into(mod_ids, b)?.clone(), true)
        } else {
            ("pz-vanilla".to_string(), false)
        };
        let mut mod_overrides = None;
        if has(16) {
            let mut list = Vec::new();
            if !has(32) {
                list.push(index_into(mod_ids, b)?.clone());
            } else {
                let count = b.get()?;
                for _ in 0..count {
                    list.push(index_into(mod_ids, b)?.clone());
                }
            }
            mod_overrides = Some(list);
        }
        Ok(DictionaryInfo {
            registry_id,
            module_name,
            name,
            full_type,
            mod_id,
            is_modded,
            exists_as_vanilla: has(2),
            obsolete: has(4),
            removed: has(8),
            mod_overrides,
        })
    }

    /// zombie.world.DictionaryInfo.save: registry id, module index, name, then the flag byte and optional mod ids.
    fn save(
        &self,
        w: &mut ByteBufferWriter,
        mod_ids: &[String],
        modules: &[String],
    ) -> Result<(), String> {
        fn index(w: &mut ByteBufferWriter, names: &[String], value: &str) {
            let i = names
                .iter()
                .position(|s| s == value)
                .map_or(-1, |i| i as i16);
            if names.len() > 127 {
                w.put_short(i);
            } else {
                w.put(i as i8);
            }
        }
        w.put_short(self.registry_id);
        index(w, modules, &self.module_name);
        write_string(w, Some(&self.name));
        let mut flags = BitHeaderWrite::alloc_write(HeaderSize::Byte, w);
        if self.is_modded {
            flags.add_flags(1);
            index(w, mod_ids, &self.mod_id);
        }
        if self.exists_as_vanilla {
            flags.add_flags(2);
        }
        if self.obsolete {
            flags.add_flags(4);
        }
        if self.removed {
            flags.add_flags(8);
        }
        if let Some(overrides) = &self.mod_overrides {
            flags.add_flags(16);
            if overrides.len() == 1 {
                index(w, mod_ids, &overrides[0]);
            } else {
                flags.add_flags(32);
                w.put(overrides.len() as i8);
                for name in overrides {
                    index(w, mod_ids, name);
                }
            }
        }
        flags.write(w)
    }
}

impl DictionaryData {
    /// zombie.world.DictionaryData.reset and the StringDictionary/ScriptsDictionary resets: blank new-world tables.
    pub fn new_empty() -> Self {
        DictionaryData {
            version: 1,
            next_info_id: 0,
            next_object_name_id: 0,
            next_sprite_name_id: 0,
            mod_ids: Vec::new(),
            modules: Vec::new(),
            items: BTreeMap::new(),
            item_types: HashMap::new(),
            entities: BTreeMap::new(),
            entity_types: HashMap::new(),
            object_names: BTreeMap::new(),
            object_ids: HashMap::new(),
            sprite_names: BTreeMap::new(),
            sprite_ids: HashMap::new(),
            string_registers: STRING_REGISTERS
                .iter()
                .map(|&name| Register {
                    name,
                    next_id: 0,
                    by_id: BTreeMap::new(),
                })
                .collect(),
            script_registers: SCRIPT_REGISTERS
                .iter()
                .map(|&name| Register {
                    name,
                    next_id: 0,
                    by_id: BTreeMap::new(),
                })
                .collect(),
        }
    }

    /// zombie.world.DictionaryData.parseInfoLoadList: assign ids to the non-obsolete entries in
    /// the Java HashMap iteration order of WorldDictionary's item load list. `entries` are in
    /// first insertion order from WorldDictionary.onLoadItem; a later script replaces its values
    /// without moving its key.
    pub fn register_item_load_list(
        &mut self,
        entries: &[(&str, &str, bool)],
    ) -> Result<(), String> {
        let keys: Vec<&str> = entries.iter().map(|entry| entry.0).collect();
        for index in crate::java::hash_map_order(&keys) {
            let (full_type, mod_id, obsolete) = entries[index];
            if obsolete || self.item_types.contains_key(full_type) {
                continue;
            }
            if self.next_info_id == i16::MAX {
                return Err("Max item ID value reached for WorldDictionary!".into());
            }
            let (module_name, name) = full_type
                .split_once('.')
                .ok_or_else(|| format!("invalid script item {full_type}"))?;
            let registry_id = self.next_info_id;
            self.next_info_id += 1;
            let info = DictionaryInfo {
                registry_id,
                module_name: module_name.to_string(),
                name: name.to_string(),
                full_type: full_type.to_string(),
                mod_id: mod_id.to_string(),
                is_modded: mod_id != "pz-vanilla",
                exists_as_vanilla: mod_id == "pz-vanilla",
                obsolete: false,
                removed: false,
                mod_overrides: None,
            };
            self.item_types.insert(full_type.to_string(), registry_id);
            self.items.insert(registry_id, info);
        }
        Ok(())
    }

    /// zombie.world.DictionaryData.parseInfoLoadList: assign ids to the entity load list after
    /// item registration, using the entity HashMap's iteration order and the shared nextInfoId.
    pub fn register_entity_load_list(&mut self, names: &[String]) -> Result<(), String> {
        let keys: Vec<&str> = names.iter().map(String::as_str).collect();
        for index in crate::java::hash_map_order(&keys) {
            let full_type = &names[index];
            if self.entity_types.contains_key(full_type) {
                continue;
            }
            if self.next_info_id == i16::MAX {
                return Err("Max item ID value reached for WorldDictionary!".into());
            }
            let (module_name, name) = full_type
                .split_once('.')
                .ok_or_else(|| format!("invalid entity script {full_type}"))?;
            let registry_id = self.next_info_id;
            self.next_info_id += 1;
            self.entities.insert(
                registry_id,
                DictionaryInfo {
                    registry_id,
                    module_name: module_name.to_string(),
                    name: name.to_string(),
                    full_type: full_type.clone(),
                    mod_id: "pz-vanilla".to_string(),
                    is_modded: false,
                    exists_as_vanilla: true,
                    obsolete: false,
                    removed: false,
                    mod_overrides: None,
                },
            );
            self.entity_types.insert(full_type.clone(), registry_id);
        }
        Ok(())
    }

    /// zombie.world.DictionaryData.parseObjectNameLoadList: assign signed-byte ids to the
    /// first occurrence of each erosion object name, stopping at the original's limit of 127.
    pub fn register_object_name_load_list(&mut self, names: &[String]) {
        for name in names {
            if self.object_ids.contains_key(name) || self.next_object_name_id == 127 {
                continue;
            }
            let id = self.next_object_name_id;
            self.next_object_name_id += 1;
            self.object_names.insert(id, name.clone());
            self.object_ids.insert(name.clone(), id);
        }
    }

    /// zombie.world.StringDictionary.StringRegister.parseLoadList for a fresh dictionary: ids are assigned to the
    /// registered strings in the Java HashMap iteration order of the register's load list. `strings` are in
    /// registration order (`StringRegister.register`); a repeat is ignored as `register` ignores it.
    pub fn register_string_load_list(
        &mut self,
        register: &str,
        strings: &[String],
    ) -> Result<(), String> {
        let r = self
            .string_registers
            .iter_mut()
            .find(|r| r.name == register)
            .ok_or_else(|| format!("no string register {register}"))?;
        let keys: Vec<&str> = strings.iter().map(String::as_str).collect();
        for index in crate::java::hash_map_order(&keys) {
            if r.next_id == i16::MAX {
                return Err(format!("Max string ID value reached for {register}!"));
            }
            let registry_id = r.next_id;
            r.next_id += 1;
            r.by_id.insert(
                registry_id,
                DictionaryStringInfo {
                    registry_id,
                    string: strings[index].clone(),
                    is_loaded: true,
                },
            );
        }
        Ok(())
    }

    /// zombie.world.ScriptsDictionary.ScriptRegister.parseLoadList for a fresh dictionary: ids and version hashes
    /// (`getVersionHash`) for the registered scripts, in the Java HashMap iteration order of the register's load list.
    /// `scripts` are (full type, version) in registration order.
    pub fn register_script_load_list(
        &mut self,
        register: &str,
        scripts: &[(String, i64)],
    ) -> Result<(), String> {
        let r = self
            .script_registers
            .iter_mut()
            .find(|r| r.name == register)
            .ok_or_else(|| format!("no script register {register}"))?;
        let keys: Vec<&str> = scripts.iter().map(|s| s.0.as_str()).collect();
        for index in crate::java::hash_map_order(&keys) {
            if r.next_id == i16::MAX {
                return Err(format!("[{register}] Max script ID value reached for {register}!"));
            }
            let registry_id = r.next_id;
            r.next_id += 1;
            r.by_id.insert(
                registry_id,
                DictionaryScriptInfo {
                    registry_id,
                    version: scripts[index].1,
                    name: scripts[index].0.clone(),
                    is_loaded: true,
                },
            );
        }
        Ok(())
    }

    /// zombie.world.DictionaryData.saveAsText (with StringDictionary.saveAsText and ScriptsDictionary.saveAsText): the
    /// text of `WorldDictionaryReadable.lua`. Every map is walked in its Java HashMap order and every entry is loaded.
    pub fn save_as_text(&self) -> String {
        fn hash_ordered<K: Copy + Into<i32>, T>(map: &BTreeMap<K, T>) -> Vec<(K, &T)> {
            let entries: Vec<(K, &T)> = map.iter().map(|(k, v)| (*k, v)).collect();
            let ids: Vec<i32> = entries.iter().map(|(k, _)| (*k).into()).collect();
            crate::java::int_hash_map_order(&ids)
                .into_iter()
                .map(|i| entries[i])
                .collect()
        }
        fn name_ordered<T>(map: &BTreeMap<i16, T>, name: impl Fn(&T) -> &str) -> Vec<&T> {
            let entries: Vec<&T> = map.values().collect();
            let names: Vec<&str> = entries.iter().map(|i| name(i)).collect();
            crate::java::hash_map_order(&names)
                .into_iter()
                .map(|i| entries[i])
                .collect()
        }
        fn info_text(out: &mut String, eol: &str, info: &DictionaryInfo) {
            let _ = write!(out, "\t\t");
            let _ = write!(out, "registryID = {},{eol}", info.registry_id);
            let _ = write!(out, "\t\tfulltype = \"{}\",{eol}", info.full_type);
            let _ = write!(out, "\t\tmodID = \"{}\",{eol}", info.mod_id);
            let _ = write!(out, "\t\texistsAsVanilla = {},{eol}", info.exists_as_vanilla);
            let _ = write!(out, "\t\tisModded = {},{eol}", info.is_modded);
            let _ = write!(out, "\t\tobsolete = {},{eol}", info.obsolete);
            let _ = write!(out, "\t\tremoved = {},{eol}", info.removed);
            if let Some(overrides) = &info.mod_overrides {
                let list: Vec<String> = overrides.iter().map(|m| format!("\"{m}\"")).collect();
                let _ = write!(out, "\t\tmodOverrides = {{ {} }},{eol}", list.join(", "));
            }
        }
        let eol = crate::java::line_separator();
        let mut out = String::new();
        let _ = write!(out, "--[[ ---- ITEMS ---- --]]{eol}items = {{{eol}");
        for (_, info) in hash_ordered(&self.items) {
            let _ = write!(out, "\t{{{eol}");
            info_text(&mut out, eol, info);
            let _ = write!(out, "\t}},{eol}");
        }
        let _ = write!(out, "}}{eol}{eol}--[[ ---- ENTITIES ---- --]]{eol}entities = {{{eol}");
        for (_, info) in hash_ordered(&self.entities) {
            let _ = write!(out, "\t{{{eol}");
            info_text(&mut out, eol, info);
            let _ = write!(out, "\t}},{eol}");
        }
        let _ = write!(out, "}}{eol}{eol}--[[ ---- OBJECTS ---- --]]{eol}objects = {{{eol}");
        for (id, name) in hash_ordered(&self.object_names) {
            let _ = write!(out, "\t{id} = \"{name}\",{eol}");
        }
        let _ = write!(out, "}}{eol}{eol}--[[ ---- SPRITES ---- --]]{eol}sprites = {{{eol}");
        for (id, name) in hash_ordered(&self.sprite_names) {
            let _ = write!(out, "\t{id} = \"{name}\",{eol}");
        }
        let _ = write!(out, "}}{eol}{eol}--[[ ---- STRINGS ---- --]]{eol}strings = {{{eol}");
        for r in &self.string_registers {
            let _ = write!(out, "\t{} = {{{eol}", r.name);
            for info in name_ordered(&r.by_id, |i| &i.string) {
                let _ = write!(out, "\t\t{{{eol}");
                let _ = write!(out, "\t\t\tregistryID = {},{eol}", info.registry_id);
                let _ = write!(out, "\t\t\tstring = \"{}\",{eol}", info.string);
                let _ = write!(out, "\t\t\tisLoaded = {},{eol}", info.is_loaded);
                let _ = write!(out, "\t\t}},{eol}");
            }
            let _ = write!(out, "\t}},{eol}");
        }
        let _ = write!(out, "}}{eol}{eol}}}{eol}--[[ ---- SCRIPTS ---- --]]{eol}scripts = {{{eol}");
        for r in &self.script_registers {
            let _ = write!(out, "\t{} = {{{eol}", r.name);
            for info in name_ordered(&r.by_id, |i| &i.name) {
                let _ = write!(out, "\t\t{{{eol}");
                let _ = write!(out, "\t\t\tregistryID = {},{eol}", info.registry_id);
                let _ = write!(out, "\t\t\tname = \"{}\",{eol}", info.name);
                let _ = write!(out, "\t\t\tversion = \"{}\",{eol}", info.version);
                let _ = write!(out, "\t\t\tisLoaded = {},{eol}", info.is_loaded);
                let _ = write!(out, "\t\t}},{eol}");
            }
            let _ = write!(out, "\t}},{eol}");
        }
        let _ = write!(out, "}}{eol}");
        out
    }

    /// zombie.world.DictionaryData.saveToByteBuffer: serialize the dictionary and both register families.
    pub fn save_to_byte_buffer(&self) -> Result<Vec<u8>, String> {
        fn ordered<K: Copy + Ord + Into<i32>, T>(map: &BTreeMap<K, T>) -> Vec<&T> {
            let entries: Vec<_> = map.iter().collect();
            let ids: Vec<i32> = entries.iter().map(|(k, _)| (**k).into()).collect();
            crate::java::int_hash_map_order(&ids)
                .into_iter()
                .map(|i| entries[i].1)
                .collect()
        }
        fn ordered_names<T>(map: &BTreeMap<i16, T>, name: impl Fn(&T) -> &str) -> Vec<&T> {
            let entries: Vec<_> = map.values().collect();
            let names: Vec<_> = entries.iter().map(|i| name(i)).collect();
            crate::java::hash_map_order(&names)
                .into_iter()
                .map(|i| entries[i])
                .collect()
        }
        fn end_block(w: &mut ByteBufferWriter, start: usize) -> Result<(), String> {
            let end = w.position();
            w.set_position(start - 4)?;
            w.put_int((end - start) as i32);
            w.set_position(end)
        }
        let items = ordered(&self.items);
        let entities = ordered(&self.entities);
        let mut mod_ids = Vec::<String>::new();
        let mut modules = Vec::<String>::new();
        for info in items.iter().chain(entities.iter()) {
            if !mod_ids.contains(&info.mod_id) {
                mod_ids.push(info.mod_id.clone());
            }
            if let Some(overrides) = &info.mod_overrides {
                for name in overrides {
                    if !mod_ids.contains(name) {
                        mod_ids.push(name.clone());
                    }
                }
            }
        }
        for info in items.iter().chain(entities.iter()) {
            if !modules.contains(&info.module_name) {
                modules.push(info.module_name.clone());
            }
        }
        let mut w = ByteBufferWriter::new();
        w.put_int(1);
        w.put_short(self.next_info_id);
        w.put(self.next_object_name_id);
        w.put_int(self.next_sprite_name_id);
        w.put_int(mod_ids.len() as i32);
        for name in &mod_ids {
            write_string(&mut w, Some(name));
        }
        w.put_int(modules.len() as i32);
        for name in &modules {
            write_string(&mut w, Some(name));
        }
        w.put_int(items.len() as i32);
        for info in items {
            info.save(&mut w, &mod_ids, &modules)?;
        }
        w.put_int(entities.len() as i32);
        for info in entities {
            info.save(&mut w, &mod_ids, &modules)?;
        }
        w.put_int(self.object_names.len() as i32);
        let object_ids: Vec<i8> = self.object_names.keys().copied().collect();
        for i in crate::java::int_hash_map_order(
            &object_ids.iter().map(|&x| i32::from(x)).collect::<Vec<_>>(),
        ) {
            let id = object_ids[i];
            w.put(id);
            write_string(&mut w, self.object_names.get(&id).map(String::as_str));
        }
        let sprite_ids: Vec<i32> = self.sprite_names.keys().copied().collect();
        w.put_int(sprite_ids.len() as i32);
        for i in crate::java::int_hash_map_order(&sprite_ids) {
            let id = sprite_ids[i];
            w.put_int(id);
            write_string(&mut w, self.sprite_names.get(&id).map(String::as_str));
        }
        w.put_int(self.string_registers.len() as i32);
        for r in &self.string_registers {
            write_string(&mut w, Some(r.name));
            w.put_int(0);
            let start = w.position();
            w.put_short(r.next_id);
            w.put_int(r.by_id.len() as i32);
            for info in ordered_names(&r.by_id, |i| &i.string) {
                let mut header = BitHeaderWrite::alloc_write(HeaderSize::Byte, &mut w);
                w.put_short(info.registry_id);
                if let Some(base) = info.string.strip_prefix("Base.").filter(|s| !s.is_empty()) {
                    header.add_flags(1);
                    write_string(&mut w, Some(base));
                } else {
                    write_string(&mut w, Some(&info.string));
                }
                if info.is_loaded {
                    header.add_flags(2);
                }
                header.write(&mut w)?;
            }
            end_block(&mut w, start)?;
        }
        w.put_int(self.script_registers.len() as i32);
        for r in &self.script_registers {
            write_string(&mut w, Some(r.name));
            w.put_int(0);
            let start = w.position();
            w.put_short(r.next_id);
            w.put_int(r.by_id.len() as i32);
            for info in ordered_names(&r.by_id, |i| &i.name) {
                let mut header = BitHeaderWrite::alloc_write(HeaderSize::Byte, &mut w);
                w.put_short(info.registry_id);
                w.put_long(info.version);
                if let Some(base) = info.name.strip_prefix("Base.").filter(|s| !s.is_empty()) {
                    header.add_flags(1);
                    write_string(&mut w, Some(base));
                } else {
                    write_string(&mut w, Some(&info.name));
                }
                if info.is_loaded {
                    header.add_flags(2);
                }
                header.write(&mut w)?;
            }
            end_block(&mut w, start)?;
        }
        Ok(w.bytes().to_vec())
    }

    /// zombie.world.DictionaryData.loadFromByteBuffer (with StringDictionary and ScriptsDictionary.loadFromByteBuffer):
    /// HashMap `put` semantics, so a repeated id or name keeps the last entry; an unknown register is skipped.
    pub fn load_from_byte_buffer(data: &[u8]) -> Result<Self, String> {
        let mut b = ByteBuffer::wrap(data);
        let version = b.get_int()?;
        let next_info_id = b.get_short()?;
        let next_object_name_id = b.get()?;
        let next_sprite_name_id = b.get_int()?;
        let strings = |b: &mut ByteBuffer| -> Result<Vec<String>, String> {
            let n = b.get_int()?;
            (0..n).map(|_| read_string(b)).collect()
        };
        let mod_ids = strings(&mut b)?;
        let modules = strings(&mut b)?;
        let mut d = DictionaryData {
            version,
            next_info_id,
            next_object_name_id,
            next_sprite_name_id,
            mod_ids,
            modules,
            items: BTreeMap::new(),
            item_types: HashMap::new(),
            entities: BTreeMap::new(),
            entity_types: HashMap::new(),
            object_names: BTreeMap::new(),
            object_ids: HashMap::new(),
            sprite_names: BTreeMap::new(),
            sprite_ids: HashMap::new(),
            string_registers: STRING_REGISTERS
                .iter()
                .map(|n| Register {
                    name: n,
                    next_id: 0,
                    by_id: BTreeMap::new(),
                })
                .collect(),
            script_registers: SCRIPT_REGISTERS
                .iter()
                .map(|n| Register {
                    name: n,
                    next_id: 0,
                    by_id: BTreeMap::new(),
                })
                .collect(),
        };
        for _ in 0..b.get_int()? {
            let info = DictionaryInfo::load(&mut b, &d.mod_ids, &d.modules)?;
            d.item_types
                .insert(info.full_type.clone(), info.registry_id);
            d.items.insert(info.registry_id, info);
        }
        for _ in 0..b.get_int()? {
            let info = DictionaryInfo::load(&mut b, &d.mod_ids, &d.modules)?;
            d.entity_types
                .insert(info.full_type.clone(), info.registry_id);
            d.entities.insert(info.registry_id, info);
        }
        for _ in 0..b.get_int()? {
            let id = b.get()?;
            let name = read_string(&mut b)?;
            d.object_names.insert(id, name.clone());
            d.object_ids.insert(name, id);
        }
        for _ in 0..b.get_int()? {
            let id = b.get_int()?;
            let name = read_string(&mut b)?;
            d.sprite_names.insert(id, name.clone());
            d.sprite_ids.insert(name, id);
        }
        // zombie.world.StringDictionary.loadFromByteBuffer -> StringRegister.load / loadEmpty
        for _ in 0..b.get_int()? {
            let register = read_string(&mut b)?;
            let block = ByteBlock::start(&mut b)?;
            let Some(r) = d.string_registers.iter_mut().find(|r| r.name == register) else {
                block.skip_and_end(&mut b)?;
                continue;
            };
            r.next_id = b.get_short()?;
            for _ in 0..b.get_int()? {
                // zombie.world.DictionaryStringInfo.load
                let header = BitHeaderRead::alloc_read(HeaderSize::Byte, &mut b)?;
                let registry_id = b.get_short()?;
                let s = read_string(&mut b)?;
                let string = if header.has_flags(1)? {
                    format!("Base.{s}")
                } else {
                    s
                };
                r.by_id.insert(
                    registry_id,
                    DictionaryStringInfo {
                        registry_id,
                        string,
                        is_loaded: header.has_flags(2)?,
                    },
                );
            }
            block.end(&b)?;
        }
        // zombie.world.ScriptsDictionary.loadFromByteBuffer -> ScriptRegister.load / loadEmpty
        for _ in 0..b.get_int()? {
            let register = read_string(&mut b)?;
            let block = ByteBlock::start(&mut b)?;
            let Some(r) = d.script_registers.iter_mut().find(|r| r.name == register) else {
                block.skip_and_end(&mut b)?;
                continue;
            };
            r.next_id = b.get_short()?;
            for _ in 0..b.get_int()? {
                // zombie.world.DictionaryScriptInfo.load
                let header = BitHeaderRead::alloc_read(HeaderSize::Byte, &mut b)?;
                let registry_id = b.get_short()?;
                let version = b.get_long()?;
                let s = read_string(&mut b)?;
                let name = if header.has_flags(1)? {
                    format!("Base.{s}")
                } else {
                    s
                };
                r.by_id.insert(
                    registry_id,
                    DictionaryScriptInfo {
                        registry_id,
                        version,
                        name,
                        is_loaded: header.has_flags(2)?,
                    },
                );
            }
            block.end(&b)?;
        }
        Ok(d)
    }

    /// zombie.world.WorldDictionary.getItemTypeFromID, for the loaded table.
    pub fn get_item_type_from_id(&self, id: i16) -> Option<&str> {
        self.items.get(&id).map(|i| i.full_type.as_str())
    }

    /// zombie.world.WorldDictionary.getObjectNameFromID, for the loaded table.
    pub fn get_object_name_from_id(&self, id: i8) -> Option<&str> {
        self.object_names.get(&id).map(String::as_str)
    }

    /// zombie.world.DictionaryData.getSpriteNameFromID: the table's name for a non-negative id, else the name of the
    /// tile sprite with that id.
    pub fn get_sprite_name_from_id<'a>(
        &'a self,
        id: i32,
        sprites: &'a IsoSpriteManager,
    ) -> Option<&'a str> {
        if id < 0 {
            return None;
        }
        if let Some(n) = self.sprite_names.get(&id) {
            return Some(n);
        }
        sprites
            .get_sprite_by_id(id)
            .and_then(|s| sprites.sprite(s).name.as_deref())
    }
}

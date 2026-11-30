//! Scoped restore of the saved local player's key inventory.
use std::{collections::HashSet, path::Path};
use zomboid_engine::{
    java_nio::{read_string, ByteBuffer, ByteBufferWriter},
    zombie::{
        characters::{iso_player::{player_db, PlayerData}, survivor_desc::SurvivorDesc},
        core::{random::rand_abstract::RandAbstract, skinnedmodel::visual::human_visual::HumanVisual},
        inventory::{inventory_item::ItemType, runtime::{ContainerId, World, item::{Kind, is_key_ring_script}}},
        iso::iso_moving_object::IsoMovingObject,
    },
};

/// PlayerDB.SQLPlayerStore.load: select the same explicit local player row as the caller.
pub fn load_saved_player_keys(w: &mut World<'_>, root: ContainerId, db: &Path, sql_id: i32) -> Result<usize, String> {
    let row = player_db::load_local_players(db)?.into_iter().find(|p| p.sql_id == sql_id)
        .ok_or_else(|| format!("missing saved local player {sql_id}"))?;
    import_saved_player_keys(w, root, &row)
}

/// IsoGameCharacter.load and CompressIdenticalItems.load: select complete native
/// key/ring groups without decoding unrelated clothing or weapon subclasses.
/// Scripts must use the saved World's dictionary, not newly assigned registry IDs.
fn selected_container(w: &World<'_>, player: &PlayerData) -> Result<Vec<u8>, String> {
    if player.world_version != 249 { return Err(format!("unsupported saved key world version {}", player.world_version)); }
    let mut b = ByteBuffer::wrap(&player.data);
    if b.get()? == 0 { return Err("player is not serialized".into()); }
    if b.get()? != 1 { return Err("not an IsoPlayer record".into()); }
    IsoMovingObject::load(&mut b, player.world_version)?;
    if b.get()? != 0 { SurvivorDesc::load(&mut b, player.world_version)?; }
    HumanVisual::load(&mut b)?;
    let start = b.position();
    read_string(&mut b)?;
    b.get()?; // explored
    let groups_at = b.position();
    let groups = b.get_short()?;
    if groups < 0 { return Err("negative player inventory group count".into()); }
    let mut selected = Vec::new();
    for _ in 0..groups {
        let group_start = b.position();
        let repeat = b.get_int()?;
        let size = b.get_int()?;
        if repeat <= 0 || size < 7 { return Err("invalid player inventory framing".into()); }
        let payload = b.get_bytes(size as usize)?;
        let mut item = ByteBuffer::wrap(payload);
        let registry = item.get_short()?;
        let tail = (repeat as usize - 1).checked_mul(4).ok_or("compressed player ID overflow")?;
        b.get_bytes(tail)?;
        // InventoryItem.loadItem returns null for a missing registry/script;
        // CompressIdenticalItems then skips the remaining repetition IDs.
        // Both boundaries have already been checked above. Selected ring
        // contents still go through the strict recursive runtime loader.
        let Some(full) = w.scripts.registry_type(registry) else { continue; };
        let Some(script) = w.scripts.find_item(full) else { continue; };
        // Only ask the runtime to classify actual keys/rings. Other item
        // classes can legitimately be outside its supported factory subset.
        let ring = is_key_ring_script(w.scripts.item(script));
        let key = matches!(w.script_class(script), Ok(ItemType::Key));
        if ring || key {
            if w.scripts.registry_id(full) != registry || w.scripts.is_obsolete(script) {
                return Err(format!("invalid saved key registry mapping {full}"));
            }
            selected.push(&player.data[group_start..b.position()]);
        }
    }
    let tail_start = b.position();
    b.get()?; // hasBeenLooted
    b.get_int()?; // capacity
    let mut out = ByteBufferWriter::new();
    out.put_bytes(&player.data[start..groups_at]);
    out.put_short(i16::try_from(selected.len()).map_err(|_| "too many selected key groups")?);
    for group in selected { out.put_bytes(group); }
    out.put_bytes(&player.data[tail_start..b.position()]);
    Ok(out.bytes().to_vec())
}

/// Restore selected objects atomically, preserving arena ownership and Java
/// item IDs (including compressed additional IDs). No new keys are fabricated.
pub fn import_saved_player_keys(w: &mut World<'_>, root: ContainerId, player: &PlayerData) -> Result<usize, String> {
    if player.is_dead { return Err("cannot restore keys of dead player".into()); }
    if root >= w.containers.len() { return Err("missing player inventory root".into()); }
    let bytes = selected_container(w, player)?;
    let mut stage = World::new(w.scripts, w.sandbox.clone(), f64::from(w.equipped_multiplier), 0);
    stage.rand = RandAbstract::new(w.rand.rand.clone());
    stage.game_time = w.game_time.clone();
    let src = stage.new_container("none", 50);
    let mut b = ByteBuffer::wrap(&bytes);
    let loaded = stage.container_load_strict_keys(src, &mut b, player.world_version)?;
    if b.remaining() != 0 || loaded.iter().any(Option::is_none) { return Err("incomplete saved key load".into()); }
    let mut ids: HashSet<i32> = w.items.iter().map(|i| i.id).collect();
    let mut seen_items = HashSet::new();
    let mut seen_containers = HashSet::new();
    let mut todo = vec![src];
    while let Some(c) = todo.pop() {
        if !seen_containers.insert(c) { return Err("shared or cyclic key ring".into()); }
        for &id in &stage.containers.get(c).ok_or("missing saved ring container")?.items {
            let item = stage.items.get(id).ok_or("missing saved ring item")?;
            if !seen_items.insert(id) || item.container != Some(c) || !ids.insert(item.id) {
                return Err(format!("duplicate or invalid saved item ID {}", item.id));
            }
            match item.kind {
                Kind::Key { key_id, .. } if key_id >= 0 => {},
                Kind::KeyRing { container: Some(inner), .. } => todo.push(inner),
                // Real normal keychain accessories (e.g. Base.P38) are
                // complete runtime objects and keep their native item IDs.
                Kind::Combo if c != src && stage.has_tag(id,"base:fitskeyring") => {},
                _ => return Err(format!("unsupported saved ring content {}", item.full_type)),
            }
        }
    }
    if seen_items.len() != stage.items.len() || seen_containers.len() != stage.containers.len() {
        return Err("orphan saved ring state".into());
    }
    let count = stage.items.len();
    let item_offset = w.items.len();
    let container_offset = w.containers.len();
    // The staged root is index zero; its children are restored into the live
    // root, while every inner ring gets a fresh arena handle.
    let remap = |c: usize| if c == src { root } else { container_offset + c - 1 };
    let top = stage.containers[src].items.clone();
    for mut item in stage.items {
        item.container = item.container.map(remap);
        if let Kind::KeyRing { ref mut container, .. } = item.kind { *container = container.map(remap); }
        w.items.push(item);
    }
    for (c, mut container) in stage.containers.into_iter().enumerate() {
        if c == src { continue; }
        for id in &mut container.items { *id += item_offset; }
        w.containers.push(container);
    }
    w.containers[root].items.extend(top.into_iter().map(|id| item_offset + id));
    for id in item_offset..w.items.len() { w.add_to_process_items(id); }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zomboid_engine::{java_nio::write_string, zombie::{
        inventory::runtime::Scripts, sandbox_options::SandboxOptions,
        scripting::script_manager::ScriptManager,
    }};

    // Native prefix from IsoMovingObject.save, SurvivorDesc.save and
    // HumanVisual.save. Only the inventory prefix is consumed by this module.
    fn player_prefix() -> ByteBufferWriter {
        let mut b = ByteBufferWriter::new();
        b.put(1); b.put(1); // serialized, Player class id
        for v in [0., 0., 100., 200., 0.] { b.put_float(v); }
        b.put_int(0); b.put(0); // facing, no moving object modData
        b.put(1); b.put_int(7); // descriptor present, id
        for s in ["Test", "Player", "Base_Torso"] { write_string(&mut b, Some(s)); }
        b.put_int(0); write_string(&mut b, Some("base:unemployed"));
        b.put_int(0); b.put_int(0); // no extras / perk boosts
        write_string(&mut b, Some("VoiceMale")); b.put_float(1.); b.put_int(0);
        b.put(0); b.put(-1); b.put(-1); b.put(-1); // visual flags, body hair, texture, rot
        for _ in 0..4 { b.put(0); } // blood, dirt, holes, body visuals
        write_string(&mut b, None); b.put(0); // nonattached hair, second flags
        b
    }

    fn row(w: &World<'_>, root: ContainerId) -> PlayerData {
        let mut b = player_prefix();
        w.container_save(root, &mut b).expect("native inventory");
        PlayerData { sql_id:1, name:Some("Test Player".into()), x:100., y:200., z:0.,
            world_version:249, is_dead:false, data:b.bytes().to_vec() }
    }

    // Measured by the original 42.21 KeyInventoryProbe with Rand seed 17.
    #[test]
    #[ignore = "requires installed original item scripts"]
    fn installed_key_native_bytes_match_original() {
        let path = std::path::PathBuf::from(std::env::var_os("PZ_ROOT").expect("PZ_ROOT"));
        let manager = ScriptManager::load(&path).unwrap();
        let scripts = Scripts::new(&manager);
        let mut w = World::new(&scripts, SandboxOptions::default(), 1., 17);
        let k = w.create_item("Base.Key1").unwrap().unwrap();
        w.items[k].id = 1111;
        let Kind::Key {ref mut key_id,..}=w.items[k].kind else {panic!("key")};
        *key_id=7341;
        fn check(w:&World<'_>, k:usize, expected:&str) {
            let mut b=ByteBufferWriter::new(); w.save_item(k,&mut b).unwrap();
            let actual:String=b.bytes().iter().map(|v|format!("{v:02x}")).collect();
            assert_eq!(actual,expected);
        }
        check(&w,k,"0449ff00000457402600200000000000020000001400010800030700000000050000000006000000000000000f000901010009426173652e4b6579310000000000001cad00");
        for (id,v) in w.items[k].key_origin.as_mut().unwrap(){*v=match id{5=>8287,6=>11660,7=>-1,_=>panic!("attribute")};}
        check(&w,k,"0449ff000004574026002000000000000200000014000108000307ffffffff050000205f0600002d8c0000000f000901010009426173652e4b6579310000000000001cad00");
        let mut b=ByteBufferWriter::new();w.save_item_with_size(k,&mut b).unwrap();
        let restored=w.load_item(&mut ByteBuffer::wrap(b.bytes()),249).unwrap().unwrap();
        check(&w,restored,"0449ff0000045740260020010000000100000a637573746f6d4e616d650000034b6579000000000200000014000108000307ffffffff050000205f0600002d8c0000000f000901010009426173652e4b6579310000000000001cad00");
    }

    #[test]
    #[ignore = "requires installed game and isolated original save (PZ_ROOT)"]
    fn isolated_saved_player_keys_read_only() {
        use zomboid_engine::zombie::world::dictionary_data::DictionaryData;
        let path = std::path::PathBuf::from(std::env::var_os("PZ_ROOT").expect("PZ_ROOT"));
        let save = std::env::var_os("DEADOXIDE_SAVE_FIXTURE").map(std::path::PathBuf::from)
            .unwrap_or_else(||path.join("zomboid-rs/profile/Saves/Sandbox/2026-11-07_22-34-13"));
        let db = save.join("players.db");
        let before = std::fs::read(&db).expect("isolated players.db");
        let dictionary = DictionaryData::load_from_byte_buffer(&std::fs::read(save.join("WorldDictionary.bin")).expect("isolated dictionary")).unwrap();
        let manager = ScriptManager::load(&path).expect("installed scripts");
        let scripts = Scripts::from_dictionary(&manager,&dictionary);
        let rows = player_db::load_local_players(&db).unwrap();
        let row = rows.iter().filter(|p| !p.is_dead).min_by_key(|p| p.sql_id).expect("living local player fixture");
        let mut w = World::new(&scripts,SandboxOptions::default(),1.,99);
        let root = w.new_container("none",50);
        let count = load_saved_player_keys(&mut w,root,&db,row.sql_id).expect("native saved player key restore");
        assert_eq!(count,w.items.len());
        assert_eq!(w.items.iter().map(|i|i.id).collect::<HashSet<_>>().len(),count);
        assert!(w.items.iter().enumerate().all(|(id,i)|matches!(i.kind,Kind::Key{key_id,..} if key_id>=0)||matches!(i.kind,Kind::KeyRing{container:Some(_),..})||(matches!(i.kind,Kind::Combo)&&w.has_tag(id,"base:fitskeyring"))));
        assert_eq!(std::fs::read(&db).unwrap(),before);
        eprintln!("ISOLATED SAVED PLAYER KEYS id={} restored={count}",row.sql_id);
    }

    #[test]
    #[ignore = "requires installed Project Zomboid 42.21 scripts (PZ_ROOT)"]
    fn installed_saved_player_key_prefix_compression_and_strict_rejection() {
        let path = std::path::PathBuf::from(std::env::var_os("PZ_ROOT").expect("PZ_ROOT"));
        let manager = ScriptManager::load(&path).expect("installed scripts");
        let scripts = Scripts::new(&manager);
        let mut saved = World::new(&scripts, SandboxOptions::default(), 1., 17);
        let src = saved.new_container("none", 50);
        let ring = saved.create_item("Base.KeyRing").unwrap().unwrap();
        let Kind::KeyRing { container:Some(inner), .. } = saved.items[ring].kind else { panic!("ring"); };
        let mut keys = Vec::new();
        for id in [1111,2222] {
            let k = saved.create_item("Base.Key1").unwrap().unwrap();
            let Kind::Key { ref mut key_id, .. } = saved.items[k].kind else { panic!("key"); };
            *key_id = 7341;
            saved.items[k].id = id;
            saved.add_item(inner,k).unwrap();
            keys.push(k);
        }
        saved.items[ring].id = 3333;
        saved.add_item(src,ring).unwrap();
        // Original compression compares attributes as well as serialized
        // bytes; separately constructed keys need not be identical.
        // Clone the first complete runtime state, changing only its item ID.
        let mut identical = saved.items[keys[0]].clone();
        identical.id = 2222;
        saved.items[keys[1]] = identical;
        let mut compressed = ByteBufferWriter::new();
        saved.container_save(inner,&mut compressed).unwrap();
        let mut b = ByteBuffer::wrap(compressed.bytes());
        read_string(&mut b).unwrap(); b.get().unwrap();
        assert_eq!(b.get_short().unwrap(),1);
        assert_eq!(b.get_int().unwrap(),2);
        let accessory = saved.create_item("Base.P38").unwrap().unwrap();
        saved.items[accessory].id = 4444;
        assert!(saved.has_tag(accessory,"base:fitskeyring"));
        saved.add_item(inner,accessory).unwrap();
        let good = row(&saved,src);
        let mut live = World::new(&scripts,SandboxOptions::default(),1.,99);
        let root = live.new_container("none",50);
        assert_eq!(import_saved_player_keys(&mut live,root,&good).unwrap(),4);
        let ids: HashSet<_> = live.items.iter().map(|i|i.id).collect();
        assert_eq!(ids,HashSet::from([1111,2222,3333,4444]));
        let before = (live.items.len(),live.containers.len(),live.rand.id(),live.rand.rand.clone());
        assert!(import_saved_player_keys(&mut live,root,&good).is_err());
        assert_eq!((live.items.len(),live.containers.len(),live.rand.id(),live.rand.rand.clone()),before);
        // Fresh destination proves rejection is not just duplicate-ID detection.
        let Kind::Key { ref mut key_id,.. } = saved.items[keys[0]].kind else { panic!("key"); };
        *key_id = -1;
        let bad = row(&saved,src);
        let mut fresh = World::new(&scripts,SandboxOptions::default(),1.,99);
        let root = fresh.new_container("none",50);
        assert!(import_saved_player_keys(&mut fresh,root,&bad).is_err());
        assert!(fresh.items.is_empty());
        assert_eq!(fresh.containers.len(),1);
        assert_eq!(fresh.rand.id(),0);
    }
}

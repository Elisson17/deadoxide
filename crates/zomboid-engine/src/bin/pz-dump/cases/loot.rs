//! pz-dump loot: moved out of pz-dump.rs unchanged (see `route` for the arms).

use std::fmt::Write as _;
use std::path::Path;
use zomboid_engine::java;
use zomboid_engine::zombie::characters::survivor_factory::SurvivorFactory;
use zomboid_engine::zombie::core::random::rand_abstract::RandAbstract;
use zomboid_engine::zombie::inventory::item_picker_roll::LootMedia;

/// The state the loot rolls start from, as LootProbe and the dedicated server make it with the game's Lua.
pub(crate) struct LootLua {
    pub startup: std::rc::Rc<zomboid_engine::zombie::game_window::ClientStartup>,
    pub picker: zomboid_engine::zombie::inventory::item_picker_java::ItemPickerJava,
    pub sandbox: std::rc::Rc<zomboid_engine::zombie::lua::exposed_methods::SandboxOptionsObject>,
    pub stash: zomboid_engine::zombie::inventory::item_picker_roll::StashInfo,
    /// The recorded media of the Lua `RecMedia` table, registered as ISRecordedMedia.init does.
    pub media: LootMedia,
    /// `SurvivorFactory`'s female forenames, male forenames and surnames, counted.
    pub survivor_names: Option<[i32; 3]>,
}

impl LootLua {
    pub(crate) fn load(root: &Path, cache_dir: &str) -> Result<LootLua, String> {
        use std::rc::Rc;
        use zomboid_engine::se::krka::kahlua::j2se::kahlua_table_impl::KahluaTableImpl;
        use zomboid_engine::se::krka::kahlua::vm::object::Object;
        use zomboid_engine::zombie::game_window::ClientStartup;
        use zomboid_engine::zombie::inventory::item_picker_java::ItemPickerJava;
        use zomboid_engine::zombie::inventory::item_picker_roll::StashInfo;
        use zomboid_engine::zombie::lua::lua_manager::LuaManager;

        let startup = ClientStartup::init(root).map_err(|e| format!("startup: {e}"))?;
        let mut lm = LuaManager::init_after(root, Some(Rc::new(startup)))
            .map_err(|e| format!("init: {e:?}"))?;
        *lm.statics.cache_dir.borrow_mut() = Some(cache_dir.to_string());
        zomboid_engine::zombie::lua::exposed_game::init_shared(&lm.statics)
            .map_err(|e| format!("initShared: {e}"))?;
        for dir in ["shared", "server"] {
            lm.load_dir_base(dir)
                .map_err(|e| format!("LoadDirBase {dir}: {e:?}"))?;
        }
        for e in [
            "OnPreDistributionMerge",
            "OnDistributionMerge",
            "OnPostDistributionMerge",
        ] {
            lm.events
                .trigger_event(e, &lm.env, &mut lm.thread, &[])
                .map_err(|e| format!("event: {e:?}"))?;
        }
        let startup = lm
            .statics
            .state
            .client
            .borrow()
            .clone()
            .ok_or("no client startup")?;
        let mut picker = ItemPickerJava::default();
        picker
            .parse(&lm.env, &startup)
            .map_err(|e| format!("ItemPickerJava.Parse: {e:?}"))?;
        let so = zomboid_engine::zombie::lua::exposed_methods::sandbox_options_instance(
            &lm.statics,
            &mut lm.thread,
        )
        .map_err(|e| format!("SandboxOptions.instance: {e:?}"))?;
        picker.init_sandbox_loot_settings(&so.0.borrow());

        // StashSystem.initAllStashes: one possible stash building per `StashDescriptions` entry
        let mut stash = StashInfo::default();
        if let Object::Table(t) =
            KahluaTableImpl::rawget(&lm.env, &Object::str("StashDescriptions"))
                .map_err(|e| format!("StashDescriptions: {e:?}"))?
        {
            for (_, v) in KahluaTableImpl::iterate_snapshot(&t) {
                if let Object::Table(d) = v {
                    stash.possible += 1;
                    if let Some(item) = KahluaTableImpl::rawget_str(&d, "item")
                        .map_err(|e| format!("stash item: {e:?}"))?
                    {
                        stash.items.insert(item);
                    }
                }
            }
        }
        // MapDefinitions.definitions: the `LootMaps.Init` keys of the Lua environment (the client Lua defines them)
        let mut map_definitions: Vec<String> = Vec::new();
        if let Object::Table(lm_table) = KahluaTableImpl::rawget(&lm.env, &Object::str("LootMaps"))
            .map_err(|e| format!("LootMaps: {e:?}"))?
        {
            if let Object::Table(init) = KahluaTableImpl::rawget(&lm_table, &Object::str("Init"))
                .map_err(|e| format!("LootMaps.Init: {e:?}"))?
            {
                for (k, _) in KahluaTableImpl::iterate_snapshot(&init) {
                    if let Object::String(_) = k {
                        map_definitions.push(k.java_to_string());
                    }
                }
            }
        }
        stash.map_definitions = map_definitions;

        let mut entries = Vec::new();
        if let Object::Table(t) = KahluaTableImpl::rawget(&lm.env, &Object::str("RecMedia"))
            .map_err(|e| format!("RecMedia: {e:?}"))?
        {
            for (k, v) in KahluaTableImpl::iterate_snapshot(&t) {
                if let Object::Table(d) = v {
                    let category = KahluaTableImpl::rawget_str(&d, "category")
                        .map_err(|e| format!("RecMedia category: {e:?}"))?
                        .unwrap_or_default();
                    let spawning = match KahluaTableImpl::rawget(&d, &Object::str("spawning")) {
                        Ok(Object::Number(n)) => n as i32,
                        _ => 0,
                    };
                    entries.push((category, k.java_to_string(), spawning));
                }
            }
        }
        entries.sort_by(|a, b| a.1.encode_utf16().cmp(b.1.encode_utf16()));
        let media = LootMedia::new(Vec::new(), &entries);
        let lua =
            std::fs::read_to_string(root.join("media/lua/shared/NPCs/MainCreationMethods.lua"))
                .map_err(|e| format!("MainCreationMethods.lua: {e}"))?;
        let f = SurvivorFactory::from_main_creation_methods(&lua, &mut |k| Ok(k.to_string()))?;
        let names = [&f.female_forenames, &f.male_forenames, &f.surnames].map(|l| l.len() as i32);
        Ok(LootLua {
            startup,
            picker,
            sandbox: so,
            stash,
            media,
            survivor_names: Some(names),
        })
    }
}

/// LootProbe on the port: the client's startup and the Lua state as luagame builds them, LoadDirBase of shared and
/// server, IsoWorld.init's distribution merge events, `ItemPickerJava.Parse` and `InitSandboxLootSettings`, then the
/// tables printed as LootProbe prints them.
pub fn loot(root: &Path, cache_dir: &str, scenarios: &[String]) -> Result<String, String> {
    use zomboid_engine::zombie::inventory::item_picker_java::{
        ItemPickerContainer, ItemPickerRoom,
    };

    fn esc(s: Option<&str>) -> String {
        let Some(s) = s else {
            return "nil".into();
        };
        let mut b = String::from("\"");
        for c in s.encode_utf16() {
            if (0x20..0x7f).contains(&c) && c != u16::from(b'"') && c != u16::from(b'\\') {
                b.push(char::from(c as u8));
            } else {
                let _ = write!(b, "\\u{c:04x}");
            }
        }
        b.push('"');
        b
    }
    fn fbits(f: f32) -> String {
        format!("{:x}", f.to_bits())
    }
    fn list(l: &Option<Vec<String>>) -> String {
        match l {
            None => "nil".into(),
            Some(l) => format!(
                "[{}]",
                l.iter().map(|s| esc(Some(s))).collect::<Vec<_>>().join(",")
            ),
        }
    }
    fn flag(b: bool) -> &'static str {
        if b {
            "1"
        } else {
            "0"
        }
    }
    fn sorted<V>(m: &std::collections::HashMap<String, V>) -> Vec<(&String, &V)> {
        let mut v: Vec<_> = m.iter().collect();
        v.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
        v
    }
    fn container(out: &mut String, prefix: &str, label: &str, c: Option<&ItemPickerContainer>) {
        let Some(c) = c else {
            let _ = writeln!(out, "{prefix}{label} nil");
            return;
        };
        let _ = writeln!(
            out,
            "{prefix}{label} rolls={} flags={}{}{}{}{}{}{}{}{}{}{}{}{} fillRand={} maxMap={} stashChance={} items={}",
            fbits(c.rolls),
            flag(c.no_auto_age),
            flag(c.is_shop),
            flag(c.procedural),
            flag(c.dont_spawn_ammo),
            flag(c.gun_storage),
            flag(c.ignore_zombie_density),
            flag(c.cook_food),
            flag(c.can_burn),
            flag(c.is_trash),
            flag(c.is_worn),
            flag(c.is_rotten),
            flag(c.only_one),
            flag(c.default_inventory_loot),
            c.fill_rand,
            c.max_map,
            c.stash_chance,
            c.items.len()
        );
        let _ = write!(out, "{prefix} ITEMS");
        for i in &c.items {
            let _ = write!(out, " {}={}", esc(Some(&i.item_name)), fbits(i.chance));
        }
        out.push('\n');
        match &c.procedural_items {
            None => {
                let _ = writeln!(out, "{prefix} PROC nil");
            }
            Some(p) => {
                let _ = writeln!(out, "{prefix} PROC {}", p.len());
                for p in p {
                    let _ = writeln!(
                        out,
                        "{prefix}  {} min={} max={} weight={} items={} zones={} tiles={} rooms={}",
                        esc(p.name.as_deref()),
                        p.min,
                        p.max,
                        p.weight_chance,
                        list(&p.force_for_items),
                        list(&p.force_for_zones),
                        list(&p.force_for_tiles),
                        list(&p.force_for_rooms)
                    );
                }
            }
        }
        if let Some(j) = &c.junk {
            container(out, &format!("{prefix} "), "JUNK", Some(j));
        }
        if let Some(b) = &c.bags {
            container(out, &format!("{prefix} "), "BAGS", Some(b));
        }
    }
    fn room(out: &mut String, label: &str, r: &ItemPickerRoom) {
        let o = |s: &Option<String>| esc(s.as_deref());
        let _ = writeln!(
            out,
            "{label} fillRand={} isShop={} specificId={} professionChance={} professionChanceInt={} outfit={} outfitFemale={} outfitMale={} outfitChance={} vehicle={} vehicles={} vehicleChance={} vehicleDistribution={} vehicleSkin={} femaleChance={} roomTypes={} zoneRequires={} zoneDisallows={} containerChance={} femaleOdds={} bagType={} bagTable={} containers={}",
            r.fill_rand,
            flag(r.is_shop),
            o(&r.specific_id),
            r.profession_chance,
            r.profession_chance_int,
            o(&r.outfit),
            o(&r.outfit_female),
            o(&r.outfit_male),
            o(&r.outfit_chance),
            o(&r.vehicle),
            list(&r.vehicles),
            o(&r.vehicle_chance),
            o(&r.vehicle_distribution),
            r.vehicle_skin.map_or("null".to_string(), |v| v.to_string()),
            o(&r.female_chance),
            o(&r.room_types),
            o(&r.zone_requires),
            o(&r.zone_disallows),
            o(&r.container_chance),
            o(&r.female_odds),
            o(&r.bag_type),
            o(&r.bag_table),
            r.containers.len()
        );
        for (k, c) in sorted(&r.containers) {
            container(out, " ", &format!("RC {}", esc(Some(k))), Some(c));
        }
    }

    let LootLua {
        startup,
        picker,
        sandbox: so,
        stash,
        ..
    } = LootLua::load(root, cache_dir)?;

    let mut out = String::new();
    let m = &picker.modifiers;
    for (n, v) in [
        ("otherLootModifier", m.other),
        ("foodLootModifier", m.food),
        ("cannedFoodLootModifier", m.canned_food),
        ("weaponLootModifier", m.weapon),
        ("rangedWeaponLootModifier", m.ranged_weapon),
        ("ammoLootModifier", m.ammo),
        ("literatureLootModifier", m.literature),
        ("survivalGearsLootModifier", m.survival_gears),
        ("medicalLootModifier", m.medical),
        ("bagLootModifier", m.bag),
        ("mechanicsLootModifier", m.mechanics),
        ("clothingLootModifier", m.clothing),
        ("containerLootModifier", m.container),
        ("keyLootModifier", m.key),
        ("keyLootModifierD100", m.key_d100),
        ("mediaLootModifier", m.media),
        ("mementoLootModifier", m.memento),
        ("cookwareLootModifier", m.cookware),
        ("materialLootModifier", m.material),
        ("farmingLootModifier", m.farming),
        ("toolLootModifier", m.tool),
        ("skillBookLootModifier", m.skill_book),
        ("recipeResourceLootModifier", m.recipe_resource),
    ] {
        let _ = writeln!(out, "LOOTMOD {n} {}", fbits(v));
    }
    let _ = writeln!(
        out,
        "LOOTMOD zombieDensityCap {}",
        fbits(picker.zombie_density_cap)
    );
    let _ = write!(out, "NOFILL {}", picker.no_container_fill_rooms.len());
    for s in &picker.no_container_fill_rooms {
        let _ = write!(out, " {}", esc(Some(s)));
    }
    out.push('\n');
    for w in &picker.weapon_upgrades {
        let _ = writeln!(
            out,
            "UPGRADE {} {} {}",
            esc(Some(&w.name)),
            w.upgrades.len(),
            list(&Some(w.upgrades.clone()))
        );
    }
    let mut names: Vec<String> = picker.weapon_upgrade_map.keys().cloned().collect();
    names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    let _ = writeln!(
        out,
        "WEAPONUPGRADEMAP {} {}",
        names.len(),
        list(&Some(names))
    );
    let _ = writeln!(out, "ADDEDINVALID {}", picker.added_invalid_already.len());
    let _ = writeln!(out, "ROOMS {}", picker.rooms.len());
    for (k, r) in sorted(&picker.rooms) {
        room(&mut out, &format!("ROOM {}", esc(Some(k))), r);
    }
    let _ = writeln!(out, "CONTAINERS {}", picker.containers.len());
    for (k, c) in sorted(&picker.containers) {
        container(
            &mut out,
            "",
            &format!("CONTAINER {}", esc(Some(k))),
            Some(c),
        );
    }
    let _ = writeln!(out, "PROCDISTS {}", picker.procedural_distributions.len());
    for (k, c) in sorted(&picker.procedural_distributions) {
        container(&mut out, "", &format!("PROCDIST {}", esc(Some(k))), Some(c));
    }
    let _ = writeln!(out, "VEHDISTS {}", picker.vehicle_distributions.len());
    for (k, v) in sorted(&picker.vehicle_distributions) {
        let _ = writeln!(
            out,
            "VEHDIST {} specific={}",
            esc(Some(k)),
            v.specific.len()
        );
        if let Some(n) = &v.normal {
            room(&mut out, " VEHNORMAL", n);
        }
        for (i, r) in v.specific.iter().enumerate() {
            room(&mut out, &format!(" VEHSPECIFIC {i}"), r);
        }
    }
    let mut can: Vec<String> = picker
        .can_spawn_as_loot
        .iter()
        .filter_map(|i| startup.item(*i).map(|i| i.full_name()))
        .collect();
    can.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    let _ = writeln!(out, "CANSPAWN {}", can.len());
    for s in &can {
        let _ = writeln!(out, "CANSPAWNITEM {s}");
    }

    let sandbox = so.0.borrow();
    eprintln!("LOOT sandbox MaximumDiminishedLoot={:?} DaysUntil={:?} Zombies={:?} AnnotatedMapChance={:?}", sandbox.get("MaximumDiminishedLoot"), sandbox.get("DaysUntilMaximumDiminishedLoot"), sandbox.get("Zombies"), sandbox.get("AnnotatedMapChance"));
    // the Moveable scripts instanced so far persist over the scenarios of one run (the original's scripts do)
    let mut moveables = std::collections::HashMap::new();
    for spec in scenarios {
        loot_scenario(
            &mut out,
            spec,
            &startup,
            &picker,
            &sandbox,
            &stash,
            &mut moveables,
        )?;
    }
    Ok(out)
}

/// One scenario `seed:room:container:times[:capacity[:same|fresh[:building rooms joined by +[:world]]]]` (see
/// LootProbe.java): `times` containers filled one after another from one seeded generator. `world` is a comma
/// separated list of `name=value`: `nights` (GameTime.nightsSurvived), `tod` (GameTime.timeOfDay) or a sandbox option.
fn loot_scenario(
    out: &mut String,
    spec: &str,
    startup: &zomboid_engine::zombie::game_window::ClientStartup,
    picker: &zomboid_engine::zombie::inventory::item_picker_java::ItemPickerJava,
    sandbox: &zomboid_engine::zombie::sandbox_options::SandboxOptions,
    stash: &zomboid_engine::zombie::inventory::item_picker_roll::StashInfo,
    moveables: &mut std::collections::HashMap<usize, f32>,
) -> Result<(), String> {
    use zomboid_engine::zombie::inventory::item_picker_roll::{
        LootBuilding, LootContainer, LootRoller, LootRoom, LootRoomRef, LootSquare,
    };
    let p: Vec<&str> = spec.split(':').collect();
    if p.len() < 4 {
        return Err(format!("bad loot scenario {spec}"));
    }
    let seed: i64 = p[0].parse().map_err(|_| format!("seed of {spec}"))?;
    let (room, type_name) = (p[1], p[2]);
    let times: usize = p[3].parse().map_err(|_| format!("times of {spec}"))?;
    let capacity: i32 = p
        .get(4)
        .map_or(Ok(50), |c| c.parse())
        .map_err(|_| format!("capacity of {spec}"))?;
    let same = p.get(5) == Some(&"same");
    let bld: Vec<&str> = p.get(6).map_or(vec![room], |b| b.split('+').collect());
    let _ = writeln!(out, "SCENARIO {spec}");
    let mut world_sandbox = sandbox.clone();
    let mut game_time = zomboid_engine::zombie::game_time::GameTime::default();
    for kv in p.get(7).map_or(Vec::new(), |w| w.split(',').collect()) {
        let (k, v) = kv
            .split_once('=')
            .ok_or_else(|| format!("world setting {kv} of {spec}"))?;
        let num: f64 = v
            .parse()
            .map_err(|_| format!("world value {kv} of {spec}"))?;
        match k {
            "nights" => game_time.nights_survived = num as i32,
            "tod" => game_time.time_of_day = num as f32,
            _ => {
                if !world_sandbox.set_by_name(
                    k,
                    &zomboid_engine::se::krka::kahlua::vm::object::Object::Number(num),
                ) {
                    return Err(format!("unknown sandbox option {k} in {spec}"));
                }
            }
        }
    }
    let sandbox = &world_sandbox;
    let mut roller = LootRoller::new(
        startup,
        picker,
        sandbox,
        stash,
        RandAbstract::new(java::Random::new(seed)),
    );
    roller.moveables_instanced = std::mem::take(moveables);
    roller.game_time = game_time;
    let mut square: Option<LootSquare> = None;
    for t in 0..times {
        let mut c;
        if let Some(key) = room.strip_prefix("veh/") {
            c = LootContainer::new(type_name, capacity, None);
            let _ = key;
        } else {
            if square.is_none() || !same {
                let building = LootBuilding {
                    def: None,
                    rooms: bld
                        .iter()
                        .map(|n| LootRoom {
                            name: (*n).to_string(),
                            procedural_spawned: std::collections::HashMap::new(),
                        })
                        .collect(),
                };
                let ri = bld.iter().position(|n| *n == room).unwrap_or(0);
                roller.buildings.push(building);
                square = Some(LootSquare {
                    x: 0,
                    y: 0,
                    z: 0,
                    room: Some(LootRoomRef {
                        building: roller.buildings.len() - 1,
                        room: ri,
                    }),
                });
            }
            c = LootContainer::new(type_name, capacity, square);
            // `corpse/<outfit>`: the container of an IsoDeadBody with that outfit
            c.dead_body = room.strip_prefix("corpse/").map(str::to_string);
        }
        let before = roller.rand.id();
        let res = if let Some(key) = room.strip_prefix("veh/") {
            let rd = picker
                .vehicle_distributions
                .get(key)
                .and_then(|v| v.normal.as_ref());
            roller.fill_container_type(rd, &mut c, "all")
        } else {
            roller.fill_container(&mut c)
        };
        let draws = (roller.rand.id() - before + 10000) % 10000;
        // a state the lines cannot print exactly (a bag whose weight rests on a fluid amount) is as unported as a
        // fill that stopped
        let mut lines = String::new();
        // an `EXC <class>` result is a Java exception the original throws too (the fill ends there, its items stay)
        let exc = res
            .as_ref()
            .err()
            .and_then(|e| e.strip_prefix("EXC "))
            .map(str::to_string);
        let res = match &exc {
            Some(_) => roller.item_lines("", &c, &mut lines),
            None => res.and_then(|()| roller.item_lines("", &c, &mut lines)),
        };
        match res {
            Ok(()) if exc.is_some() => {
                let _ = write!(
                    out,
                    "FILL {t} draws={draws} n={} EXC {}",
                    c.items.len(),
                    exc.as_deref().unwrap_or("")
                );
            }
            Ok(()) => {
                let _ = write!(out, "FILL {t} draws={draws} n={}", c.items.len());
            }
            Err(e) => {
                let _ = write!(
                    out,
                    "FILL {t} draws={draws} n={} UNPORTED {e}",
                    c.items.len()
                );
            }
        }
        for i in &c.items {
            let _ = write!(out, " {}", i.full_type);
        }
        out.push('\n');
        out.push_str(&lines);
    }
    let _ = writeln!(out, "END {spec} rand={}", roller.rand.id());
    *moveables = std::mem::take(&mut roller.moveables_instanced);
    Ok(())
}

pub fn route(a: &[String]) -> Option<Result<String, String>> {
    Some(match a.get(1).map(String::as_str) {
        Some("loot") if a.len() == 6 && a[4] == "--scenarios" => std::fs::read_to_string(&a[5])
            .map_err(|e| format!("{}: {e}", a[5]))
            .and_then(|text| {
                loot(
                    Path::new(&a[2]),
                    &a[3],
                    &text
                        .split_whitespace()
                        .map(str::to_owned)
                        .collect::<Vec<_>>(),
                )
            }),
        Some("loot") if a.len() >= 4 => loot(Path::new(&a[2]), &a[3], &a[4..]),
        _ => return None,
    })
}

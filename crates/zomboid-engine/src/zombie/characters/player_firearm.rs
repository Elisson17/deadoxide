//! Live detachable-magazine Pistol operations at the original Lua animation events.
//! The caller owns the animation, primary-hand check, XP, and sounds.
use super::player_equipment::owned_item;
use crate::zombie::inventory::runtime::{ContainerId, ItemId, World};
use crate::zombie::inventory::runtime::item::FirearmData;
use crate::zombie::inventory::inventory_item::ItemType;
use crate::zombie::inventory::item_picker_roll::script_float;

#[derive(Clone, Copy, Debug, Default)]
pub struct JamContext {
    pub multiplier: f32,
    pub aiming: i32,
    pub strength: i32,
    pub panic: i32,
    pub stress: i32,
    pub drunk: i32,
    pub dextrous: bool,
    pub all_thumbs: bool,
}

/// HandWeapon.isContainsClip/isRoundChambered/isJammed, validated against the live item.
pub fn state(world: &World<'_>, gun: ItemId) -> Result<FirearmData, String> {
    let item = world.items.get(gun).ok_or("unknown firearm")?;
    let s = item.firearm.as_ref().ok_or("not ported: firearm class")?;
    if item.full_type != "Base.Pistol" || item.item_type != ItemType::Weapon
        || item.ammo_item.as_deref() != Some("Base.Bullets9mm")
        || s.magazine_type != "Base.9mmClip" || !s.have_chamber || item.max_ammo != 15
        || !(0..=item.max_ammo).contains(&item.current_ammo_count)
        || (!s.contains_clip && item.current_ammo_count != 0)
        || (s.round_chambered && s.spent_round_chambered) {
        return Err("unsupported firearm state".into());
    }
    Ok(s.clone())
}

fn magazine(world: &World<'_>, id: ItemId) -> Result<i32, String> {
    let item = world.items.get(id).ok_or("unknown magazine")?;
    if item.full_type != "Base.9mmClip" || item.item_type != ItemType::Normal
        || item.ammo_item.as_deref() != Some("Base.Bullets9mm") || item.max_ammo != 15
        || !(0..=item.max_ammo).contains(&item.current_ammo_count) {
        return Err("unsupported magazine state".into());
    }
    Ok(item.current_ammo_count)
}

/// ISLoadBulletsInMagazine.animEvent('InsertBullet'): consume one loose round.
pub fn load_magazine_round(world: &mut World<'_>, root: ContainerId, mag: ItemId, round: ItemId) -> Result<(), String> {
    owned_item(world, root, mag)?;
    let count = magazine(world, mag)?;
    if count >= world.items[mag].max_ammo { return Err("magazine full".into()); }
    let ammo = owned_item(world, root, round)?;
    if ammo.full_type != "Base.Bullets9mm" || ammo.item_type != ItemType::Normal {
        return Err("wrong ammunition".into());
    }
    if world.current_uses(round) > 1 {
        let uses = world.current_uses(round) - 1;
        world.set_current_uses(round, uses);
    } else {
        world.remove_item(root, round)?;
    }
    world.items[mag].current_ammo_count = count + 1;
    Ok(())
}

/// ISUnloadBulletsFromMagazine.animEvent('RemoveBullet'): restore one loose round.
pub fn unload_magazine_round(world: &mut World<'_>, root: ContainerId, mag: ItemId) -> Result<ItemId, String> {
    owned_item(world, root, mag)?;
    let count = magazine(world, mag)?;
    if count == 0 { return Err("magazine empty".into()); }
    let round = world.add_item_type(root, "Base.Bullets9mm")?.ok_or("missing ammunition script")?;
    world.items[mag].current_ammo_count = count - 1;
    Ok(round)
}

/// ISInsertMagazine.loadAmmo: remove the physical magazine and transfer its round count.
pub fn insert_magazine(world: &mut World<'_>, root: ContainerId, gun: ItemId, mag: ItemId) -> Result<(), String> {
    owned_item(world, root, gun)?;
    owned_item(world, root, mag)?;
    let mut s = state(world, gun)?;
    if s.contains_clip { return Err("magazine already inserted".into()); }
    let count = magazine(world, mag)?;
    world.remove_item(root, mag)?;
    world.items[gun].current_ammo_count = count;
    s.contains_clip = true;
    world.items[gun].firearm = Some(s);
    Ok(())
}

/// ISEjectMagazine.unloadAmmo: instantiate a fresh magazine, preserving the chamber.
pub fn eject_magazine(world: &mut World<'_>, root: ContainerId, gun: ItemId) -> Result<ItemId, String> {
    owned_item(world, root, gun)?;
    let mut s = state(world, gun)?;
    if !s.contains_clip { return Err("no magazine inserted".into()); }
    let count = world.items[gun].current_ammo_count;
    let mag = world.add_item_type(root, &s.magazine_type)?.ok_or("missing magazine script")?;
    world.items[mag].current_ammo_count = count;
    world.items[gun].current_ammo_count = 0;
    s.contains_clip = false;
    world.items[gun].firearm = Some(s);
    Ok(mag)
}

/// ISReloadWeaponAction.canRack, for the admitted external magazine pistol.
pub fn can_rack(world: &World<'_>, gun: ItemId) -> Result<bool, String> {
    let s = state(world, gun)?;
    Ok(s.jammed || s.round_chambered || s.spent_round_chambered || world.items[gun].current_ammo_count > 0)
}

/// HandWeapon.checkJam: original condition, skill, and sandbox modifier, with world RNG.
fn check_jam(world: &mut World<'_>, gun: ItemId, s: &mut FirearmData, ctx: JamContext, racking: bool) {
    let item = &world.items[gun];
    let chance = script_float(world.scripts.item(item.script), "jamGunChance") * ctx.multiplier;
    if chance == 0.0 { return; }
    let limp = !racking && ((ctx.aiming < 3 && ctx.strength < 5) || (ctx.aiming < 5 && ctx.strength < 3));
    let modifier = 8.0 * (item.condition as f32 / item.condition_max as f32);
    let chance = (chance + (if limp { 0.5 } else { 0.0 }) + (item.condition_max - item.condition) as f32 / modifier) * 0.01;
    if world.rand.next_float(0.0, 1.0) < chance { s.jammed = true; }
}

/// HandWeapon.checkUnJam: true when the weapon remains jammed.
fn check_unjam(world: &mut World<'_>, gun: ItemId, s: &mut FirearmData, ctx: JamContext) -> bool {
    let item = &world.items[gun];
    let modifier = 8.0 * (item.condition as f32 / item.condition_max as f32);
    let mut chance = 8.0 - ctx.aiming as f32 * 0.5 + ((ctx.panic + ctx.stress + ctx.drunk) * 3) as f32;
    if ctx.dextrous { chance -= 2.0; }
    if ctx.all_thumbs { chance += 2.0; }
    let chance = 1.0 - (chance.max(1.0) + (item.condition_max - item.condition) as f32 / modifier) * 0.01;
    if world.rand.next_float(0.0, 1.0) < chance { s.jammed = false; }
    s.jammed
}

/// ISRackFirearm.start/ejectSpentRounds: remove the spent cartridge before the animation event.
pub fn begin_rack(world: &mut World<'_>, root: ContainerId, gun: ItemId) -> Result<(), String> {
    owned_item(world, root, gun)?;
    let mut s = state(world, gun)?;
    s.spent_round_chambered = false;
    world.items[gun].firearm = Some(s);
    Ok(())
}

/// ISRackFirearm.rackBullet: return a live chamber round and feed another if present.
pub fn rack_with_context(world: &mut World<'_>, root: ContainerId, gun: ItemId, ctx: JamContext) -> Result<(), String> {
    owned_item(world, root, gun)?;
    let mut s = state(world, gun)?;
    if s.jammed && check_unjam(world, gun, &mut s, ctx) {
        world.items[gun].firearm = Some(s);
        return Ok(());
    }
    if !s.jammed && s.round_chambered {
        world.add_item_type(root, "Base.Bullets9mm")?.ok_or("missing ammunition script")?;
    }
    s.round_chambered = false;
    s.jammed = false;
    if world.items[gun].current_ammo_count >= 1 {
        s.round_chambered = true;
        world.items[gun].current_ammo_count -= 1;
        check_jam(world, gun, &mut s, ctx, true);
    }
    world.items[gun].firearm = Some(s);
    Ok(())
}

/// Full rack operation for the default no-jam sandbox (animation adapters should use the split events).
pub fn rack(world: &mut World<'_>, root: ContainerId, gun: ItemId) -> Result<(), String> {
    begin_rack(world, root, gun)?;
    rack_with_context(world, root, gun, JamContext::default())
}

/// ISReloadWeaponAction.onShoot: discharge the chamber and feed the next round.
/// A dry or jammed weapon produces no shot and does not consume ammunition.
pub fn fire_round_with_context(world: &mut World<'_>, root: ContainerId, gun: ItemId, ctx: JamContext) -> Result<bool, String> {
    let item = owned_item(world, root, gun)?;
    let mut s = state(world, gun)?;
    if item.broken || s.jammed || !s.round_chambered { return Ok(false); }
    s.round_chambered = false;
    s.spent_round_chambered = true;
    // The Pistol does not require manual racking or retain spent rounds.
    s.spent_round_chambered = false;
    if world.items[gun].current_ammo_count >= 1 {
        s.round_chambered = true;
        world.items[gun].current_ammo_count -= 1;
        check_jam(world, gun, &mut s, ctx, false);
    }
    world.items[gun].firearm = Some(s);
    Ok(true)
}

/// Default no-jam sandbox convenience; use fire_round_with_context for live player stats.
pub fn fire_round(world: &mut World<'_>, root: ContainerId, gun: ItemId) -> Result<bool, String> {
    fire_round_with_context(world, root, gun, JamContext::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zombie::inventory::runtime::Scripts;
    use crate::zombie::sandbox_options::SandboxOptions;
    use crate::zombie::scripting::script_manager::ScriptManager;

    #[test]
    #[ignore = "requires installed Project Zomboid 42.21 scripts"]
    fn actual_pistol_rounds_and_magazine_conservation() {
        let path = std::path::PathBuf::from(std::env::var_os("PZ_ROOT").expect("PZ_ROOT"));
        let manager = ScriptManager::load(&path).unwrap();
        let scripts = Scripts::new(&manager);
        let mut world = World::new(&scripts, SandboxOptions::default(), 0.3, 17);
        let root = world.new_container("inventory", 20);
        let gun = world.add_item_type(root, "Base.Pistol").unwrap().unwrap();
        let mag = world.add_item_type(root, "Base.9mmClip").unwrap().unwrap();
        assert!(!fire_round(&mut world, root, gun).unwrap());
        for _ in 0..3 {
            let bullet = world.add_item_type(root, "Base.Bullets9mm").unwrap().unwrap();
            load_magazine_round(&mut world, root, mag, bullet).unwrap();
            assert_eq!(world.items[bullet].container, None);
        }
        insert_magazine(&mut world, root, gun, mag).unwrap();
        assert_eq!(world.items[mag].container, None);
        assert!(!state(&world, gun).unwrap().round_chambered);
        rack(&mut world, root, gun).unwrap();
        assert_eq!(world.items[gun].current_ammo_count, 2);
        assert!((world.contents_weight(gun) - 0.26).abs() < 1e-6);
        // The native frame must preserve the detachable magazine and separate
        // chamber bit, independently from the base currentAmmoCount field.
        let mut bytes = crate::java_nio::ByteBufferWriter::new();
        world.save_item_with_size(gun, &mut bytes).unwrap();
        let mut restored = World::new(&scripts, SandboxOptions::default(), 0.3, 19);
        let loaded = restored.load_item(&mut crate::java_nio::ByteBuffer::wrap(bytes.bytes()), 249).unwrap().unwrap();
        assert_eq!(state(&restored, loaded).unwrap(), state(&world, gun).unwrap());
        assert_eq!(restored.items[loaded].current_ammo_count, 2);
        assert!(fire_round(&mut world, root, gun).unwrap());
        let mag = eject_magazine(&mut world, root, gun).unwrap();
        assert_eq!(world.items[mag].current_ammo_count, 1);
        let loose = unload_magazine_round(&mut world, root, mag).unwrap();
        assert_eq!(world.items[mag].current_ammo_count, 0);
        load_magazine_round(&mut world, root, mag, loose).unwrap();
        assert!(state(&world, gun).unwrap().round_chambered);
        assert!(fire_round(&mut world, root, gun).unwrap());
        assert!(!fire_round(&mut world, root, gun).unwrap());
        insert_magazine(&mut world, root, gun, mag).unwrap();
        rack(&mut world, root, gun).unwrap();
        rack(&mut world, root, gun).unwrap();
        assert!(!state(&world, gun).unwrap().round_chambered);
        assert_eq!(world.containers[root].items.iter().filter(|&&id| world.items[id].full_type == "Base.Bullets9mm").count(), 1);
    }
}

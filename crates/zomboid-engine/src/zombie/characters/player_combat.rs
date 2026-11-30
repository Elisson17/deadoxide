//! Bounded local, standing, unarmed shove. The caller supplies current world
//! visibility and target facts, animation samples and RNG-visible inputs.
//! Prone/stomp, grapple, held weapons, vehicles, PvP, armor effects, scripted
//! hooks and full CombatManager RNG/event ordering are not implemented here.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShoveOwner {
    pub position: [f32; 3],
    pub forward: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShoveTarget {
    pub id: usize,
    pub position: [f32; 3],
    /// World-space head sample (midpoint of Head and HeadNub, or original
    /// head-axis sample). None means the bounded center-only approximation.
    pub head: Option<[f32; 3]>,
    pub pelvis: Option<[f32; 3]>,
    pub standing: bool,
    pub shootable: bool,
    pub dead: bool,
    pub fake_dead: bool,
    pub grapple_only: bool,
    pub lunging_at_owner: bool,
    pub resident: bool,
    /// LosUtil.Blocked/ClearThroughClosedDoor, windowBlockedTo or transparent wall.
    pub blocked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShoveWeapon {
    pub max_range: f32,
    pub min_angle: f32,
    pub max_angle: f32,
    pub push_back_mod: f32,
    pub hit_angle_mod: f32,
}

impl ShoveWeapon {
    /// Installed generated/items/weapon.txt Base.BareHands and Item/HandWeapon defaults.
    pub const BARE_HANDS: Self = Self {
        max_range: 1.1, min_angle: 0.5, max_angle: 1.0,
        push_back_mod: 0.5, hit_angle_mod: 0.0,
    };

    /// zombie.scripting.objects.Item.InstanceItem: read the actual loaded
    /// BareHands definition. MaxAngle remains the HandWeapon constructor's
    /// default; HitAngleMod is converted from script degrees to radians.
    pub fn from_bare_hands_item(item: &crate::zombie::scripting::item::Item) -> Result<Self, String> {
        use crate::zombie::scripting::item::Value;
        if item.module != "Base" || item.name != "BareHands" || !item.enabled {
            return Err("standing shove requires enabled Base.BareHands".into());
        }
        for field in ["ranged", "rangeFalloff", "twoHandWeapon"] {
            if !matches!(item.get(field), Some(Value::Bool(false))) {
                return Err(format!("unsupported Base.BareHands {field}"));
            }
        }
        let weapon = Self {
            max_range: bare_hands_float(item, "maxRange")?,
            min_angle: bare_hands_float(item, "minAngle")?,
            max_angle: 1.0,
            push_back_mod: bare_hands_float(item, "pushBackMod")?,
            hit_angle_mod: (f64::from(bare_hands_float(item, "hitAngleMod")?).to_radians()) as f32,
        };
        if weapon.max_range <= 0.0 || !(-1.0..=1.0).contains(&weapon.min_angle) || weapon.push_back_mod < 0.0 {
            return Err("invalid Base.BareHands range, angle or pushback".into());
        }
        Ok(weapon)
    }

    /// CombatManager.ConnectSwing passes both float values to Rand.Next(float,float).
    pub fn bare_hands_damage_bounds(item: &crate::zombie::scripting::item::Item) -> Result<(f32,f32), String> {
        Self::from_bare_hands_item(item)?;
        let min = bare_hands_float(item, "minDamage")?;
        let max = bare_hands_float(item, "maxDamage")?;
        if min < 0.0 || max < min { return Err("invalid Base.BareHands damage bounds".into()); }
        Ok((min,max))
    }
}

fn bare_hands_float(item: &crate::zombie::scripting::item::Item, field: &str) -> Result<f32,String> {
    match item.get(field) {
        Some(crate::zombie::scripting::item::Value::F32(v)) if v.is_finite() => Ok(*v),
        _ => Err(format!("invalid Base.BareHands {field}")),
    }
}

impl Default for ShoveWeapon {
    fn default() -> Self { Self::BARE_HANDS }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShoveHit {
    pub id: usize,
    pub dot: f32,
    pub dist_sq: f32,
    pub point: [f32; 3],
}

fn length_sq(v: [f32; 2]) -> f32 { v[0]*v[0] + v[1]*v[1] }
fn delta(a: [f32; 3], b: [f32; 3]) -> [f32; 2] { [a[0]-b[0], a[1]-b[1]] }

// IsoUtils.DistanceToSquared uses Math.pow on float differences, with the
// double sum rounded only once. Vector2.lengthSq is separately float-only.
fn iso_dist_sq(v:[f32;2],dz:f32)->f32 {
    let (x,y,z)=(v[0] as f64,v[1] as f64,dz as f64);
    (x*x+y*y+z*z) as f32
}

/// zombie.iso.Vector2.normalize: preserves vectors already within the unit tolerance.
fn normalize(v: [f32; 2]) -> [f32; 2] {
    let len_sq = length_sq(v);
    if (len_sq-1.0).abs() < 1e-5 { v }
    else if len_sq == 0.0 { [0.0; 2] }
    else { let len = len_sq.sqrt(); [v[0]/len,v[1]/len] }
}

/// zombie.CombatManager.getNearestTargetPosAndDot: the best dot and closest
/// point are independent reductions. Strict distance comparisons preserve
/// the original head, pelvis, center tie order.
pub fn nearest_shove_point(owner: ShoveOwner, target: &ShoveTarget) -> ShoveHit {
    let forward = normalize(owner.forward);
    let dz = owner.position[2].floor()*3.0-target.position[2].floor()*3.0;
    let mut point=target.position;
    let mut best_dist=f32::MAX;
    let mut best_dot=f32::NEG_INFINITY;
    for candidate in [target.head, target.pelvis, Some(target.position)].into_iter().flatten() {
        let offset=delta(candidate,owner.position);
        let unit=normalize(offset);
        let dot=(unit[0]*forward[0]+unit[1]*forward[1]).clamp(-1.0,1.0);
        best_dot=best_dot.max(dot);
        let dist=iso_dist_sq(offset,dz);
        if dist<best_dist { best_dist=dist; point=candidate; }
    }
    // calcHitListShove uses the selected point's z for the final sort key.
    let sort_dz=owner.position[2].floor()*3.0-point[2].floor()*3.0;
    ShoveHit { id:target.id,dot:best_dot,dist_sq:iso_dist_sq(delta(point,owner.position),sort_dz),point }
}

/// zombie.CombatManager.calcHitListShove / calculateHitInfoList and
/// IsoGameCharacter.isMeleeAttackRange: single bare-hand standing target.
/// Caller provides objects in cell iteration order, excluding the owner.
pub fn select_shove_target(owner: ShoveOwner, weapon: ShoveWeapon, targets: &[ShoveTarget]) -> Option<ShoveHit> {
    if !owner.position.into_iter().chain(owner.forward).all(f32::is_finite) { return None; }
    let mut best:Option<ShoveHit>=None;
    for target in targets {
        if !target.resident||target.blocked||!target.standing||!target.shootable
            ||target.dead||target.fake_dead||target.grapple_only
            ||!target.position.into_iter().chain(target.head.into_iter().flatten()).chain(target.pelvis.into_iter().flatten()).all(f32::is_finite) { continue; }
        if iso_dist_sq(delta(target.position,owner.position),0.0)>9.0
            ||(target.position[2]-owner.position[2]).abs()>=0.5 { continue; }
        let hit=nearest_shove_point(owner,target);
        if hit.dot<weapon.min_angle||hit.dot>weapon.max_angle { continue; }
        let dist=iso_dist_sq(delta(hit.point,owner.position),0.0);
        let mut range=weapon.max_range;
        if dist<4.0&&target.lunging_at_owner { range+=0.2; }
        if dist>=range*range { continue; }
        // MeleeTargetComparator for two standing targets compares distance only.
        if best.is_none_or(|old|hit.dist_sq<old.dist_sq) { best=Some(hit); }
    }
    best
}

/// zombie.iso.IsoGameCharacter.getShovingMod/getHittingMod: table, not a lerp.
pub fn strength_modifier(level:i32)->f32 {
    match level {1=>0.8,2=>0.85,3=>0.9,4=>0.95,5=>1.0,6=>1.05,7=>1.1,8=>1.15,9=>1.2,10=>1.25,_=>0.75}
}

/// zombie.characters.IsoPlayer.calculateCritChance and CombatManager attack
/// setup: unarmed shove against a standing zombie, default combat config.
/// `from_behind` is the original isBehind result; `target_has_target` is
/// whether the zombie already has a target at attack initiation.
pub fn shove_critical_chance(strength:i32,endurance_level:i32,heavy_load_level:i32,panic_level:i32,
    from_behind:bool,target_has_target:bool)->f32 {
    let mut chance=35.0f32;
    chance-=(endurance_level*5) as f32;
    chance-=(heavy_load_level*5) as f32;
    chance-=panic_level as f32*1.3;
    chance+=(strength*2) as f32;
    // calculateCritChance returns int before CombatManager adds its bonus.
    let mut chance=chance as i32 as f32;
    if from_behind {chance+=if target_has_target {5.0}else{30.0};}
    chance
}

/// zombie.inventory.types.HandWeapon.getStaggerBackTimeMod and
/// zombie.ai.states.StaggerBackState.getMaxStaggerTime: bare hands vs zombie.
pub fn shove_stagger_time(hit_force:f32,strength:i32)->f32 {
    let stagger_mod=0.5*strength_modifier(strength);
    (35.0*hit_force*stagger_mod).clamp(20.0,30.0)
}

/// zombie.CombatManager.ConnectSwing: melee center distance / max range,
/// doubled; very close targets use 1.0. BareHands has RangeFalloff=false.
pub fn shove_range_delta(owner:ShoveOwner,weapon:ShoveWeapon,target:&ShoveTarget)->f32 {
    let mut range=length_sq(delta(target.position,owner.position)).sqrt()/weapon.max_range;
    range*=2.0;
    if range<0.3 {range=1.0;}
    range
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct ShoveDamageInput {
    /// Original Rand.Next(0.2F,0.4F) draw for bare hands.
    pub rolled_damage:f32,
    pub strength:i32,
    pub arms_pain:f32,
    pub trait_damage_modifier:f32,
    pub panic_level:i32,
    pub stress_level:i32,
    pub endurance_level:i32,
    pub tired_level:i32,
    /// Already calculated total defense for the rolled hit body part.
    pub total_defense:f32,
}

/// zombie.CombatManager.ConnectSwing / applyTotalDefense: single ordinary
/// standing BareHands hit, no head/leg floor modifiers. Draw ordering lives
/// with caller; this pure function does not fabricate an RNG stream.
pub fn shove_damage_split(input:ShoveDamageInput)->f32 {
    let mut damage=input.rolled_damage*strength_modifier(input.strength);
    if input.arms_pain>10.0 {damage/=(input.arms_pain/10.0).clamp(1.0,30.0);}
    damage*=input.trait_damage_modifier;
    let mut split=damage/0.5;
    if input.panic_level>1 {split-=input.panic_level as f32*0.1;}
    if input.stress_level>1 {split-=input.stress_level as f32*0.1;}
    if split<0.0 {split=0.1;}
    fn fatigue(level:i32)->f32 {match level{1=>0.5,2=>0.2,3=>0.1,4=>0.05,_=>1.0}}
    split*=fatigue(input.endurance_level);
    split*=fatigue(input.tired_level);
    split*(1.0-input.total_defense/100.0).abs()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShoveForceInput {
    pub damage_split:f32,
    pub range_delta:f32,
    pub strength:i32,
    pub endurance:f32,
    pub strong:bool,
    pub weak:bool,
    pub critical:bool,
    pub always_knocked_down:bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShoveOutcome {
    pub hit_direction:[f32;2],
    pub hit_force:f32,
    pub knocked_down:bool,
    pub ignore_damage:bool,
}

/// zombie.characters.IsoGameCharacter.Hit / calculateHitDirection /
/// processHitDamage and IsoZombie.hitConsequences: standing player shove
/// sets ignore damage, scales modDelta by 1.5, and does not remove health.
/// Normal local zombie only, no remote, hook or avoidDamage branch.
pub fn resolve_shove(owner:ShoveOwner,weapon:ShoveWeapon,target:&ShoveTarget,input:ShoveForceInput)->ShoveOutcome {
    let unit=normalize(delta(target.position,owner.position));
    let x=unit[0]*weapon.push_back_mod;
    let y=unit[1]*weapon.push_back_mod;
    let (sin,cos)=(weapon.hit_angle_mod as f64).sin_cos();
    let hit_direction=[(x as f64*cos-y as f64*sin) as f32,(x as f64*sin+y as f64*cos) as f32];
    let damage=input.damage_split*(input.range_delta*1.5);
    let mut hit_force=(damage/2.7)*strength_modifier(input.strength);
    if hit_force>1.0 {hit_force=1.0;}
    if input.strong {hit_force*=1.4;}
    if input.weak {hit_force*=0.6;}
    // ConnectSwing sets knockbackAttackMod=1 in ordinary shove.
    let mut del=input.endurance;
    if del<0.5 {del*=1.3;if del<0.4 {del=0.4;}hit_force*=del;}
    ShoveOutcome {hit_direction,hit_force,knocked_down:input.critical||input.always_knocked_down,ignore_damage:true}
}

#[cfg(test)]
mod tests {
    use super::*;
    fn owner()->ShoveOwner {ShoveOwner{position:[0.0;3],forward:[1.0,0.0]}}
    fn target(id:usize,x:f32,y:f32)->ShoveTarget {ShoveTarget{id,position:[x,y,0.0],head:None,pelvis:None,standing:true,shootable:true,dead:false,fake_dead:false,grapple_only:false,lunging_at_owner:false,resident:true,blocked:false}}
    #[test]
    fn standing_shove_cone_range_blockage_and_stable_ties() {
        let w=ShoveWeapon::BARE_HANDS;
        let mut blocked=target(1,0.2,0.0);blocked.blocked=true;
        let mut prone=target(2,0.3,0.0);prone.standing=false;
        let mut high=target(3,0.4,0.0);high.position[2]=0.5;
        assert_eq!(select_shove_target(owner(),w,&[blocked,prone,high,target(4,-0.2,0.0),target(5,1.1,0.0)]),None);
        assert_eq!(select_shove_target(owner(),w,&[target(8,0.7,0.0),target(7,0.7,0.0)]).unwrap().id,8);
        let mut lunge=target(9,1.2,0.0);lunge.lunging_at_owner=true;
        assert_eq!(select_shove_target(owner(),w,&[lunge]).unwrap().id,9);
    }
    #[test]
    fn nearest_sample_and_maximum_dot_are_independent() {
        let mut t=target(1,0.9,0.0);
        t.head=Some([0.2,0.6,0.0]);t.pelvis=Some([0.8,0.1,0.0]);
        let h=select_shove_target(owner(),ShoveWeapon::BARE_HANDS,&[t]).unwrap();
        assert_eq!(h.point,[0.2,0.6,0.0]);assert_eq!(h.dot,1.0);
    }
    #[test]
    fn shove_force_caps_before_traits_and_uses_endurance_floor() {
        let mut f=ShoveForceInput{damage_split:4.0,range_delta:1.0,strength:5,endurance:1.0,strong:true,weak:false,critical:true,always_knocked_down:false};
        let t=target(1,0.8,0.0);
        let h=resolve_shove(owner(),ShoveWeapon::BARE_HANDS,&t,f);
        assert_eq!(h.hit_direction,[0.5,0.0]);assert_eq!(h.hit_force,1.4);assert!(h.ignore_damage&&h.knocked_down);
        f.endurance=0.1;f.critical=false;
        let h=resolve_shove(owner(),ShoveWeapon::BARE_HANDS,&t,f);
        assert!((h.hit_force-0.56).abs()<1e-6);assert!(!h.knocked_down);
    }
    #[test]
    fn shove_crit_and_stagger_use_original_order_and_limits() {
        assert_eq!(shove_critical_chance(5,0,0,0,false,false),45.0);
        assert_eq!(shove_critical_chance(5,1,2,3,true,false),56.0);
        assert_eq!(shove_critical_chance(5,1,2,3,true,true),31.0);
        assert_eq!(shove_stagger_time(0.1,5),20.0);
        assert_eq!(shove_stagger_time(2.0,10),30.0);
        assert_eq!(shove_stagger_time(1.4,5),24.5);
    }
    #[test]
    fn bare_hands_definition_reads_script_fields_and_rejects_other_modes() {
        let mut item=crate::zombie::scripting::item::Item::new("Base","BareHands");
        item.load("item BareHands { MaxRange = 1.1, MinAngle = 0.5, PushBackMod = 0.5, MinDamage = 0.2, MaxDamage = 0.4, }").unwrap();
        assert_eq!(ShoveWeapon::from_bare_hands_item(&item).unwrap(),ShoveWeapon::BARE_HANDS);
        assert_eq!(ShoveWeapon::bare_hands_damage_bounds(&item).unwrap(),(0.2,0.4));
        item.set("ranged",crate::zombie::scripting::item::Value::Bool(true));
        assert!(ShoveWeapon::from_bare_hands_item(&item).is_err());
    }
}

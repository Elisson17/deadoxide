//! The local player's standing, unarmed keyboard locomotion graph. This is deliberately a
//! staged controller rather than IsoPlayer.update(): scene collision and the unported gameplay
//! subsystems are not replaced by velocity constants.
use std::rc::Rc;

use super::action::{
    action_context::ActionContext,
    action_group::{ActionGroup, ActionGroups},
};
use super::player_runtime::{LocalPlayer, LocalPlayerInput, MovementRateInputs};
use super::player_endurance::{update_endurance, EnduranceInputs};
use super::stats::CharacterStat;
use super::body_damage::body_sim::{update_awake_thirst, update_awake_hunger_fatigue, AwakeNeedsInput};
use crate::java::Random;
use crate::org::lwjgl::util::vector::matrix4f::Matrix4f;
use crate::zombie::{
    core::{
        math::pz_math,
        random::rand_abstract::RandAbstract,
        skinnedmodel::{
            advancedanimation::{
                advanced_animator::{self, AdvancedAnimator, AnimatorOwner, Env},
                anim_event::{AnimEvent, AnimEventKind},
                animation_set::{AnimationSet, AnimationSets},
                animation_variable_reference::AnimationVariableReference,
                animation_variable_source::{AnimationVariableSlot, SlotValue},
                i_animation_variable_source::IAnimationVariableSource,
            },
            animation::{
                animation_clips::AnimationClips, animation_player::AnimationPlayer,
                animation_track::AnimationTrack, pose::SkeletonPose,
            },
            model::{jassimp::imported_skinned_mesh::ImportedSkinnedMesh, skinning_data::SkinningData},
        },
    },
    game_time::GameTime,
    inventory::inventory_item::not_ported,
    iso::vector2::Vector2,
    sandbox_options::SandboxOptions,
    zomboid_file_system::ZomboidFileSystem,
    zomboid_globals::ZomboidGlobals,
};

/// Immutable shared asset data. The graph, blend fields and transitions are the original
/// media/actiongroups/player and media/AnimSets/player, not a four-clip substitute.
pub struct PlayerLocomotionAssets {
    pub action_group: Rc<ActionGroup>,
    pub animation_set: Rc<AnimationSet>,
    pub clips: Rc<AnimationClips>,
    pub motion_scale: f32,
    pub rotation_scale: f32,
    globals: ZomboidGlobals,
    end_regen: i32,
    sandbox: SandboxOptions,
}

impl PlayerLocomotionAssets {
    pub fn load(fs: &ZomboidFileSystem) -> Result<Self, String> {
        let mut groups = ActionGroups::default();
        let action_group = groups.get_action_group_rc(fs, "player");
        let mut sets = AnimationSets::default();
        let animation_set = sets.get_animation_set_rc(fs, "player", false)?;
        let (clips, _) = AnimationClips::load_with_keyframes(fs, "Human")?;
        let (motion_scale, rotation_scale) = advanced_animator::load_defaults(fs)?;
        for name in ["idle", "movement", "run", "sprint"] {
            if !action_group.state_lookup.contains_key(name) || !animation_set.contains_state(name) {
                return Err(format!("missing player action/animation state {name}"));
            }
        }
        if clips.skinning_data().is_none() || clips.skinned_mesh().is_none() {
            return Err("Human animation mesh has no skeleton or mesh".into());
        }
        // IsoGameCharacter.onAnimPlayerCreated binds the counter-rotation bone by this name.
        // Refuse a mismatched imported skeleton before the first deferred-rotation track.
        if clips.bone_index("Bip01").is_none() {
            return Err("Human skeleton has no Bip01 counter-rotation bone".into());
        }
        let globals = ZomboidGlobals::load_from_game(fs.base())?;
        // Same constructor preset as the current scene. Save sandbox restoration is not yet wired.
        let mut sandbox = SandboxOptions::new();
        let preset = crate::vfs::read(&fs.open_path("media/lua/shared/Sandbox/Apocalypse.lua"))
            .map_err(|e| format!("Apocalypse sandbox preset: {e}"))?;
        sandbox.load_game_file(&String::from_utf8_lossy(&preset));
        let end_regen = sandbox.get_int("EndRegen").ok_or("missing EndRegen sandbox option")?;
        Ok(Self { action_group, animation_set, clips: Rc::new(clips), motion_scale, rotation_scale, globals, end_regen, sandbox })
    }

    pub fn skinning(&self) -> &SkinningData {
        self.clips.skinning_data().expect("validated Human skeleton")
    }

    pub fn mesh(&self) -> &ImportedSkinnedMesh {
        self.clips.skinned_mesh().expect("validated Human mesh")
    }

    pub fn inventory_sandbox(&self) -> &SandboxOptions { &self.sandbox }

    pub fn equipped_encumbrance_multiplier(&self) -> f64 {
        self.globals.field("equippedOrWornEncumbranceMultiplier")
    }
}

/// Values from the same GameTime tick. Real seconds drive slowTimer; animation_delta
/// is getAnimationTimeDelta (the visible player does not skip animation frames).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerFrameTime {
    pub multiplier: f32,
    pub thirty_fps_multiplier: f32,
    pub real_seconds: f32,
    pub animation_delta: f32,
    pub delta_minutes_per_day: f32,
}

impl PlayerFrameTime {
    pub fn from_game_time(time: &GameTime, real_seconds: f32) -> Self {
        Self {
            multiplier: time.get_multiplier(),
            thirty_fps_multiplier: time.get_thirty_fps_multiplier(),
            real_seconds,
            animation_delta: time.get_time_delta(),
            delta_minutes_per_day: time.get_delta_minutes_per_day(),
        }
    }

    fn validate(self) -> Result<(), String> {
        if [self.multiplier, self.thirty_fps_multiplier, self.real_seconds, self.animation_delta, self.delta_minutes_per_day]
            .iter().any(|x| !x.is_finite() || *x < 0.0) {
            return Err("invalid player frame time".into());
        }
        Ok(())
    }
}

/// Sound output from the real Footstep event. This controller uses the no-FMOD
/// (DummyCharacterSoundEmitter) branch; the world-sound Rand.Next(2) still happens.
/// A caller can dispatch the corresponding audio and AI noise; enabling the live FMOD
/// emitter would additionally require its random-clip and playback-state lifecycle.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerFootstep {
    pub kind: String,
    pub position: (i32, i32, i32),
    pub volume: f32,
    /// Some(radius) is the WorldSoundManager.addSound call (volume and radius are both radius).
    pub world_sound_radius: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AiState {
    Idle,
    Movement,
}

fn ai_state_for(root: &str) -> Result<AiState, String> {
    match root.to_ascii_lowercase().as_str() {
        "idle" => Ok(AiState::Idle),
        "movement" | "run" | "sprint" => Ok(AiState::Movement),
        _ => Err(not_ported(&format!("player AI state {root}"))),
    }
}

/// Variables owned by the locomotion/state-machine component, not the save record.
struct AnimState {
    ai: AiState,
    state_run: bool,
    state_sprint: bool,
    momentum: f32,
    max_twist: f32,
    target_twist: f32,
    excess_twist: f32,
    turning: bool,
    turning90: bool,
    turning_around: bool,
    initial_turning_around_target: f32,
    previous_state: String,
    indoors: bool,
    footsteps: Vec<PlayerFootstep>,
}

impl Default for AnimState {
    fn default() -> Self {
        Self {
            ai: AiState::Idle, state_run: false, state_sprint: false, momentum: 0.0,
            max_twist: 15.0, target_twist: 0.0, excess_twist: 0.0,
            turning: false, turning90: false, turning_around: false, initial_turning_around_target: 0.0,
            previous_state: String::new(), indoors: false, footsteps: Vec::new(),
        }
    }
}

impl AnimState {
    /// IsoGameCharacter.updateMovementMomentum:9304; uses isPlayerMoving, not root displacement.
    fn update_momentum(&mut self, player: &LocalPlayer, dt: f32) {
        if player.player_moving && !player.aiming {
            let time = self.momentum * 0.55;
            self.momentum = if time >= 0.55 { 1.0 } else { ((time + dt) / 0.55).clamp(0.0, 1.0) };
        } else {
            let time = (1.0 - self.momentum) * 0.25;
            self.momentum = if time >= 0.25 { 0.0 } else { 1.0 - ((time + dt) / 0.25).clamp(0.0, 1.0) };
        }
    }

    /// IdleState.setParams/enter and PlayerMovementState.setParams/enter/exit. Java maps
    /// movement, run, sprint to the same singleton AI state, so a gait change alone does
    /// not re-enter it. Both states' execute/getDeltaModifiers are the base no-ops.
    fn change_ai(&mut self, player: &mut LocalPlayer, ai: AiState) {
        if self.ai == ai { return; }
        if self.ai == AiState::Movement {
            self.state_run = player.is_running();
            self.state_sprint = player.is_sprinting();
        }
        self.ai = ai;
        match ai {
            AiState::Idle => { player.aiming = false; player.on_floor = false; }
            AiState::Movement => {
                self.state_run = player.is_running();
                self.state_sprint = player.is_sprinting();
            }
        }
    }

    /// IsoGameCharacter.shouldBeTurning/90/Around:10919-10963.
    /// PlayerMovementState doesn't override isMoving; it uses the default false.
    fn update_turning(&mut self, player: &LocalPlayer, animation: &AnimationPlayer, ctx: &mut ActionContext) {
        let degrees = 180.0f32 / std::f32::consts::PI;
        self.target_twist = degrees * animation.target_twist_angle;
        self.excess_twist = degrees * animation.excess_twist;
        let twisting = self.target_twist.abs() > 1.0;
        self.turning = if player.player_moving { twisting }
            else { self.excess_twist.abs() > 1.0 || (self.turning && twisting) };
        self.turning90 = self.turning && (self.turning90 || self.target_twist.abs() > 65.0);
        let was_turning_around = self.turning_around;
        self.turning_around = self.turning && self.target_twist.abs() > if was_turning_around { 45.0 } else { 110.0 };
        // IsoGameCharacter.setTurningAround emits global events before action-context evaluation.
        let direction = pz_math::rad_to_deg(animation.target_angle);
        if self.turning_around && !was_turning_around {
            ctx.report_event("Turn180Started");
            self.initial_turning_around_target = direction;
        } else if self.turning_around && was_turning_around {
            let diff = pz_math::rad_to_deg(pz_math::get_closest_angle(
                pz_math::deg_to_rad(self.initial_turning_around_target), pz_math::deg_to_rad(direction)));
            if diff.abs() > 90.0 {
                ctx.report_event("Turn180TargetChanged");
                self.turning_around = false;
            }
        }
    }

    fn get_variable(&self, player: &LocalPlayer, key: &str) -> Option<AnimationVariableSlot> {
        let (value, read_only) = match key.trim().to_ascii_lowercase().as_str() {
            "isturning" => (SlotValue::Bool(self.turning), false),
            "isturning90" => (SlotValue::Bool(self.turning90), false),
            "isturningaround" => (SlotValue::Bool(self.turning_around), false),
            "targettwist" => (SlotValue::Float(self.target_twist), true),
            "excesstwist" => (SlotValue::Float(self.excess_twist), true),
            "maxtwist" => (SlotValue::Float(self.max_twist), false),
            "momentumscalar" => (SlotValue::Float(self.momentum), false),
            "previousstate" => (SlotValue::String(Some(self.previous_state.clone())), true),
            "bonfloor" => (SlotValue::Bool(player.on_floor), false),
            // These registered callbacks are false in the checked naked, standing, no-combat,
            // no-trees/no-timed-action slice. Unregistered variables remain absent, not false slots.
            "bumped" | "bknockeddown" | "hashitreaction" | "bdoshove" | "bdostomp"
            | "bisgrappling" | "bdograpple" | "bshoveaiming"
            | "initiateattack" | "isperforminganaction" | "isoverencumbered"
            | "intrees" | "attackanim" => (SlotValue::Bool(false), true),
            // WeaponType.UNARMED.getType() is the empty string.
            "weapon" => (SlotValue::String(Some(String::new())), false),
            _ => return player.get_variable(key),
        };
        Some(AnimationVariableSlot { key: key.to_string(), value, read_only })
    }
}

struct View<'a> {
    player: &'a LocalPlayer,
    state: &'a AnimState,
}
impl IAnimationVariableSource for View<'_> {
    fn get_variable(&self, key: &str) -> Option<AnimationVariableSlot> {
        self.state.get_variable(self.player, key)
    }
}

struct Owner<'a> {
    player: &'a mut LocalPlayer,
    state: &'a mut AnimState,
    ctx: &'a mut ActionContext,
}
impl IAnimationVariableSource for Owner<'_> {
    fn get_variable(&self, key: &str) -> Option<AnimationVariableSlot> {
        self.ctx.get_variable(key).or_else(|| self.state.get_variable(self.player, key))
    }
}

impl Owner<'_> {
    /// IsoGameCharacter.DoFootstepSound:5603-5670. No shoes, no ghost,
    /// no FMOD; preserve the world-noise RNG draw and expose the sound to the scene.
    fn footstep(&mut self, kind: &str, rand: &mut RandAbstract<Random>) -> Result<(), String> {
        if self.player.current_square.is_none() { return Ok(()); }
        let mut volume = match kind {
            "sneak_walk" => 0.2f32, "sneak_run" | "walk" => 0.5, "run" => 1.3, "sprint" => 1.8,
            _ => return Err(not_ported(&format!("player footstep kind {kind}"))),
        };
        volume *= 1.4;
        if self.player.has_trait("Graceful") { volume *= 0.6; }
        if self.player.has_trait("Clumsy") { volume *= 1.2; }
        volume *= 0.5;
        volume *= match self.player.perk_level("Lightfoot") {
            1=>0.9,2=>0.79,3=>0.71,4=>0.65,5=>0.59,6=>0.52,7=>0.45,8=>0.37,9=>0.3,10=>0.2,_=>0.99,
        };
        let nimble = match self.player.perk_level("Nimble") {
            1=>1.1,2=>1.14,3=>1.18,4=>1.22,5=>1.26,6=>1.3,7=>1.34,8=>1.38,9=>1.42,10=>1.5,_=>1.0,
        };
        volume *= 2.0 - nimble;
        if self.player.sneaking {
            let sneak = match self.player.perk_level("Sneak") {
                1=>0.9,2=>0.8,3=>0.75,4=>0.7,5=>0.65,6=>0.6,
                7=>0.55,8=>0.5,9=>0.45,10=>0.4,_=>0.95,
            };
            volume *= sneak * 1.2;
        }
        if volume <= 0.0 { return Ok(()); }
        let mut radius = (volume * 10.0).ceil() as i32;
        if self.player.sneaking { radius = radius.max(1); }
        if self.state.indoors { radius = (radius as f32 * 0.5) as i32; }
        let chance = if self.player.sneaking { (4 + self.player.perk_level("Lightfoot")).min(12) } else { 2 };
        let world_sound_radius = (rand.next(chance) == 0).then_some(radius);
        let p = &self.player.base.moving;
        self.state.footsteps.push(PlayerFootstep {
            kind: kind.to_string(), position: (p.x.floor() as i32,p.y.floor() as i32,p.z.floor() as i32),
            volume, world_sound_radius,
        });
        Ok(())
    }
}

impl AnimatorOwner for Owner<'_> {
    fn is_player_ready(&self) -> bool { true }

    fn on_anim_event(
        &mut self, _layer_depth: i32, layer_state_name: Option<&str>, _track: Option<&AnimationTrack>,
        event: &AnimEvent, rand: &mut RandAbstract<Random>,
    ) -> Result<(), String> {
        let Some(name) = event.event_name.as_deref().filter(|n| !n.trim().is_empty()) else { return Ok(()); };
        // IsoGameCharacter.OnAnimEvent: handler, ActionContext.reportEvent, then AI state's event.
        // Idle and PlayerMovementState have no additional gameplay event in this asset subset.
        match name.to_ascii_lowercase().as_str() {
            "footstep" => self.footstep(event.parameter_value.as_deref().unwrap_or(""), rand)?,
            "activeanimlooped" | "activeanimfinished" | "activeanimfinishing"
            | "nonloopedanimfadeout" | "noanimconditionspass" => {},
            _ => return Err(not_ported(&format!("player locomotion animation event {name}"))),
        }
        if !matches!(&event.kind, AnimEventKind::Plain) {
            return Err(not_ported("player locomotion non-plain animation event"));
        }
        self.ctx.report_event_for_state(layer_state_name, name);
        Ok(())
    }

    fn set_variable_bool(&mut self, reference: &AnimationVariableReference, _value: bool) -> Result<(), String> {
        Err(not_ported(&format!("player locomotion animator flag {}", reference.name)))
    }

    fn set_variable_float(&mut self, key: &str, value: f32) -> Result<(), String> {
        if key.eq_ignore_ascii_case("maxTwist") {
            self.state.max_twist = value;
            Ok(())
        } else {
            Err(not_ported(&format!("player locomotion animator variable {key}")))
        }
    }
}

/// Controller stages preserve the previous-animation-root -> world collision -> post-animation order.
/// On failure a caller must stop the frame; unsupported states are not replaced with a synthetic clip.
pub struct PlayerController {
    pub player: LocalPlayer,
    pub animator: AdvancedAnimator,
    pub animation_player: AnimationPlayer,
    clips: Rc<AnimationClips>,
    state: AnimState,
    frame_time: Option<PlayerFrameTime>,
    input_prepared: bool,
    globals: ZomboidGlobals,
    end_regen: i32,
    sandbox: SandboxOptions,
}

impl PlayerController {
    pub fn new(mut player: LocalPlayer, assets: &PlayerLocomotionAssets) -> Result<Self, String> {
        // AnimationClips::load_with_keyframes("Human") currently imports MaleBody.x.
        // A female visual needs its own actual mesh/skeleton binding, not a male substitute.
        if player.base.female {
            return Err(not_ported("player controller female body mesh"));
        }
        player.initialize_action_group(Rc::clone(&assets.action_group))?;
        let mut animator = AdvancedAnimator::init(Some(Rc::clone(&assets.animation_set)), Rc::clone(&assets.clips));
        animator.motion_scale = assets.motion_scale;
        animator.rotation_scale = assets.rotation_scale;
        let root = player.action_context.get_current_state_name();
        let ai = ai_state_for(&root)?;
        if ai != AiState::Idle { return Err("player action graph initial state is not idle".into()); }
        animator.set_state_names(&root, &[])?;
        // ModelManager.Add:500 -> ModelInstance.SetForceDir -> setTargetAndCurrentDirection.
        let mut animation_player = AnimationPlayer::default();
        // IsoGameCharacter.onAnimPlayerCreated and IsoPlayer.onAnimPlayerCreated:
        // bind the original Human counter-rotation, twist and reparent bones.
        animation_player.enable_player_pose_adjustments();
        let dir = player.base.forward_direction;
        animation_player.set_target_direction(dir.x, dir.y);
        animation_player.angle = animation_player.target_angle;
        animation_player.target_twist_angle = 0.0;
        animation_player.excess_twist = 0.0;
        player.aiming = false;
        player.on_floor = false;
        Ok(Self { player, animator, animation_player, clips: Rc::clone(&assets.clips),
            state: AnimState::default(), frame_time: None, input_prepared: false,
            globals: assets.globals.clone(), end_regen: assets.end_regen, sandbox: assets.sandbox.clone() })
    }

    /// Consume the root calculated by the previous postupdate; no dt multiplication.
    /// Scene mover should resolve the returned displacement exactly once and update
    /// player.current_square/position before finish_frame. Source input rates are sampled
    /// at the old square, before collision is committed.
    pub fn begin_frame(&mut self, time: PlayerFrameTime) -> Result<Vector2, String> {
        time.validate()?;
        if self.frame_time.is_some() { return Err("previous player frame has not finished".into()); }
        if self.player.current_square.is_none() { return Err("player locomotion requires a resolved square".into()); }
        self.player.preupdate();
        self.player.update_running_time(&mut self.animation_player, time.thirty_fps_multiplier);
        let delta = self.player.try_consume_deferred_movement(&mut self.animation_player)?;
        // IsoMovingObject.moveUnmodded sets the next coordinates; its current coordinates
        // remain unchanged until the caller's collision resolution.
        self.player.next_x += delta.x;
        self.player.next_y += delta.y;
        self.player.update_last_position();
        self.frame_time = Some(time);
        self.input_prepared = false;
        Ok(delta)
    }

    fn validate_input(&self, input: &LocalPlayerInput, rates: &MovementRateInputs) -> Result<(), String> {
        if input.gamepad || input.aim_button || input.aim_vector.get_length_squared() != 0.0
            || self.player.aiming || self.player.force_aim
            || rates.tree_slow_factor.is_some()
            || rates.sprint_obstacle || rates.foot_injury_update_required
            || !rates.bag_speed_modifiers.is_empty() || rates.equipped_no_sprint || rates.tutorial
            || self.player.on_floor || self.player.is_dead() || self.player.asleep
            || self.player.ignore_movement || self.player.block_movement || self.player.has_path
            || self.player.in_vehicle || self.player.timed_action_active || self.player.grappling
            || self.player.auto_walk || self.player.animating_backwards || self.player.falling
            || self.player.fall_time > 2.0 || input.attack_pressed || input.interact_pressed
        {
            return Err(not_ported("player controller outside unarmed standing keyboard locomotion"));
        }
        self.player.inventory.current_carry_weight()?;
        if !input.move_vector.x.is_finite() || !input.move_vector.y.is_finite() {
            return Err("invalid player input vector".into());
        }
        Ok(())
    }

    fn prepare_input(&mut self, mut input: LocalPlayerInput, rates: &MovementRateInputs, time: PlayerFrameTime,
        auto_drink: impl FnOnce(&mut LocalPlayer) -> Result<(), String>) -> Result<(), String> {
        self.validate_input(&input, rates)?;
        input.animation_ready = true;
        input.rendered_angle = Some(self.animation_player.get_rendered_angle());
        let globals = &self.globals;
        let end_regen = self.end_regen;
        self.player.update_movement_input_with_endurance(input, rates, time.multiplier, time.thirty_fps_multiplier, time.real_seconds, |player| {
            let facts = EnduranceInputs {
                current_speed: player.current_speed,
                running: player.is_running(), sprinting: player.is_sprinting(),
                player_moving: player.player_moving, sneaking: player.sneaking,
                dragging_corpse: false, sitting: false, resting: false,
                in_vehicle: player.in_vehicle, is_animal: false, game_client: false, game_server: false,
                fitness_level: player.perk_level("Fitness"), multiplier: time.multiplier,
                running_endurance_reduce: globals.field("runningEnduranceReduce"),
                sprinting_endurance_reduce: globals.field("sprintingEnduranceReduce"),
                imobile_endurance_reduce: globals.field("imobileEnduranceReduce"), end_regen,
            };
            update_endurance(&mut player.stats, &player.moodles, &player.traits, &player.nutrition, facts)
        })?;
        // IsoPlayer.updateInternal1:2075 -> IsoGameCharacter.update:8952 ->
        // calculateStats:9059. Moodles read the stats before calculateStats.
        let dead = self.player.is_dead();
        self.player.moodles.update_endurance(&self.player.stats, &self.player.body_damage, dead)?;
        let carried = self.player.inventory.current_carry_weight()?;
        self.player.moodles.update_heavy_load(carried, self.player.max_weight, &self.player.body_damage, dead)?;
        self.player.moodles.update_awake_needs(&self.player.stats, &self.player.body_damage, dead)?;
        self.player.moodles.update_food_eaten(&self.player.body_damage, dead);
        self.player.update_carry_strength();
        // BodyDamage.Update occurs after Moodles.Update and before calculateStats.
        // Standing healthy slice: food healing is handled by the full body tick
        // once injuries/health updates are live.
        self.player.body_damage.advance_food_timer(time.multiplier);
        self.player.stats.last_endurance = self.player.stats.get(CharacterStat::Endurance);
        // IsoGameCharacter.updateThirst / updateStats_Awake call IsRunning(), which
        // observes the endurance moodle just updated above, not the raw input flag.
        let needs = AwakeNeedsInput {
            multiplier: time.multiplier,
            delta_minutes_per_day: time.delta_minutes_per_day,
            is_local_instance: true,
            running: self.player.is_running(),
            player_moving: self.player.player_moving,
            ..Default::default()
        };
        update_awake_thirst(&mut self.player.stats, &self.player.traits,
            &self.player.body_damage, &self.sandbox, &self.globals, needs);
        auto_drink(&mut self.player)?;
        update_awake_hunger_fatigue(&mut self.player.stats, &self.player.traits, &self.player.moodles,
            &self.player.body_damage, &self.sandbox, &self.globals, needs);
        self.state.update_momentum(&self.player, time.animation_delta);
        self.input_prepared = true;
        Ok(())
    }

    /// Preferred source-order entry: preupdate -> previous root -> local input and momentum.
    /// Caller applies the returned root to its persistent scene mover, then updates the
    /// player's resolved position and calls finish_tick. Standing endurance and its moodle
    /// and carried-weight moodle are updated, followed by awake needs. Other body lifecycle stages remain out of scope.
    pub fn begin_tick(&mut self, input: LocalPlayerInput, rates: &MovementRateInputs, time: PlayerFrameTime) -> Result<Vector2, String> {
        self.begin_tick_with_auto_drink(input, rates, time, |_| Ok(()))
    }

    /// IsoGameCharacter.updateThirst invokes autoDrink before awake needs.
    /// The desktop provides live inventory scripts at this exact stage.
    pub fn begin_tick_with_auto_drink(&mut self, input: LocalPlayerInput, rates: &MovementRateInputs, time: PlayerFrameTime,
        auto_drink: impl FnOnce(&mut LocalPlayer) -> Result<(), String>) -> Result<Vector2, String> {
        self.validate_input(&input, rates)?;
        let root = self.begin_frame(time)?;
        self.prepare_input(input, rates, time, auto_drink)?;
        Ok(root)
    }

    /// Postupdate after the scene has resolved collision. in_room is getRoom()!=null on
    /// the *resolved* square, not the pre-move terrain or a negated outside flag.
    pub fn finish_tick(&mut self, time: PlayerFrameTime, in_room: bool, rand: &mut RandAbstract<Random>) -> Result<(), String> {
        if self.frame_time != Some(time) || !self.input_prepared {
            return Err("player finish_tick requires the matching prepared frame".into());
        }
        if self.player.current_square.is_none() { return Err("player postupdate has no resolved square".into()); }
        self.state.indoors = in_room;
        if let Err(error) = self.post_update_animation(time.animation_delta, rand) {
            let root = self.player.action_context.get_current_state_name();
            let children = self.player.action_context.get_child_state_names();
            let tracks = self.animator.tracks().iter().map(|t| format!(
                "{}[layer={},weight={},mask_unported={},ragdoll={},grappler={},matching_grappled={:?},deferred_rotation={},deferred_bone={:?},finished={}]",
                t.name, t.layer_depth, t.get_blend_weight(), t.bone_mask_unported,
                t.is_ragdoll(), t.is_grappler(), t.matching_grappled_anim_node,
                t.use_deferred_rotation, t.deferred_bone, t.is_finished(),
            )).collect::<Vec<_>>().join(", ");
            return Err(format!("player postupdate root={root} children={children:?} tracks={tracks}: {error}"));
        }
        self.frame_time = None;
        self.input_prepared = false;
        Ok(())
    }

    /// Compatibility entry when the caller has already resolved the scene movement between
    /// begin_frame and finish_frame; all input facts must come from the pre-collision state.
    /// Prefer begin_tick/finish_tick so local input executes before collision as in Java.
    pub fn finish_frame(
        &mut self, input: LocalPlayerInput, rates: &MovementRateInputs, time: PlayerFrameTime,
        rand: &mut RandAbstract<Random>,
    ) -> Result<(), String> {
        if self.frame_time != Some(time) || self.input_prepared {
            return Err("player finish_frame requires the matching begin_frame".into());
        }
        self.prepare_input(input, rates, time, |_| Ok(()))?;
        self.finish_tick(time, rates.in_room, rand)
    }

    /// IsoGameCharacter.postUpdateAnimating, the visual AnimationPlayer.Update branch.
    fn post_update_animation(&mut self, dt: f32, rand: &mut RandAbstract<Random>) -> Result<(), String> {
        let mut ctx = std::mem::take(&mut self.player.action_context);
        let result = self.post_update_animation_inner(dt, rand, &mut ctx);
        self.player.action_context = ctx;
        result
    }

    fn post_update_animation_inner(
        &mut self, dt: f32, rand: &mut RandAbstract<Random>, ctx: &mut ActionContext,
    ) -> Result<(), String> {
        let dir = self.player.base.forward_direction;
        // IsoPlayer.allowsTwist: sneaking disables twist; shoulder weight
        // remains 0.6 rather than the standing non-aiming 0.75.
        self.animation_player.set_target_direction(dir.x, dir.y);
        let twisting = pz_math::rad_to_deg(self.animation_player.target_twist_angle).abs() > 1.0;
        let shoulder_weight = if self.player.sneaking { 0.6 } else { 0.75 };
        self.animation_player.update_forward_direction(dir, twisting && !self.player.sneaking, shoulder_weight);
        self.state.update_turning(&self.player, &self.animation_player, ctx);
        if ctx.update(&View { player: &self.player, state: &self.state }) {
            let root = ctx.get_current_state_name();
            let children = ctx.get_child_state_names();
            let ai = ai_state_for(&root)?;
            // IsoPlayer.initializeStates registers no AI state for these turning child states;
            // the original StateMachine receives null child slots. The AnimLayer itself owns
            // their timing/masks/deferred rotation. All other child states are out of scope.
            if children.iter().any(|s| !matches!(s.to_ascii_lowercase().as_str(),
                "turning" | "turning180" | "turningidle180" | "turningmovement180")) {
                return Err(not_ported(&format!("player animation sublayers {children:?}")));
            }
            self.state.previous_state = ctx.peek_previous_state_name();
            // StateMachineComponent.actionStateChanged updates the animator before entering the AI state.
            self.animator.set_state_names(&root, &children)?;
            self.state.change_ai(&mut self.player, ai);
        }
        {
            let mut owner = Owner { player: &mut self.player, state: &mut self.state, ctx };
            let mut env = Env { owner: &mut owner, rand };
            self.animator.update(dt, &mut env)?;
        }
        for event in ["ActiveAnimFinished", "ActiveAnimFinishing", "ActiveAnimLooped"] {
            ctx.clear_event(event);
        }
        // applyDeltas: default moveDelta=1, no timed actions, local base AI states do not override deltas.
        let mut turn = if self.player.is_sprinting() { 0.75 } else if self.player.is_running() { 0.8 }
            else { self.player.base.turn_delta_normal };
        let twist = turn * 1.8;
        if !self.state.turning { turn = 0.0; }
        let movement_turn = 0.5;
        self.animation_player.angle_step_delta = movement_turn * turn;
        self.animation_player.angle_twist_delta = movement_turn * twist;
        self.animation_player.max_twist_angle = (std::f64::consts::PI / 180.0) as f32 * self.state.max_twist;
        let twisting = pz_math::rad_to_deg(self.animation_player.target_twist_angle).abs() > 1.0;
        self.animation_player.update_forward_direction(self.player.base.forward_direction, twisting && !self.player.sneaking, shoulder_weight);
        {
            let mut owner = Owner { player: &mut self.player, state: &mut self.state, ctx };
            let mut env = Env { owner: &mut owner, rand };
            self.animator.update_animation_player(dt, &mut env)?;
        }
        // AnimationPlayer.updateAnimation_StandardAnimation: tracks are advanced above;
        // capture first-frame normalization before evaluating this frame's pose. DoAngles
        // and root displacement precede the twist/reparent and final model/skin stages.
        let skinning = self.clips.skinning_data().ok_or("missing Human skinning data")?;
        let normalize = self.animation_player.standard_pose_needs_first_frame(skinning);
        self.animation_player.do_angles(dt);
        self.animator.calculate_deferred_movement_with_normalization(&mut self.animation_player, normalize)?;
        self.animation_player.set_pose_aiming(self.player.aiming);
        self.animation_player.update_standard_pose_from_clips(&self.clips, self.animator.tracks(), true)?;
        Ok(())
    }

    pub fn pose(&self) -> Option<&SkeletonPose> { self.animation_player.standard_pose() }
    pub fn skin_palette(&self, target: &SkinningData) -> Result<Vec<Matrix4f>, String> {
        self.animation_player.standard_skin_transforms(target)
    }
    pub fn rendered_angle(&self) -> f32 { self.animation_player.get_rendered_angle() }
    pub fn action_state(&self) -> String { self.player.action_context.get_current_state_name() }
    /// Actual selected LiveAnimNode.getAnimName values in the root layer.
    /// Excludes inactive nodes retained only for transition blend-out.
    pub fn active_root_animations(&self) -> Vec<String> {
        self.animator.root_layer().get_live_anim_nodes().iter()
            .filter(|node| node.is_active())
            .map(|node| self.animator.node_anim_name(node))
            .collect()
    }
    pub fn take_footsteps(&mut self) -> Vec<PlayerFootstep> { std::mem::take(&mut self.state.footsteps) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zombie::{
        characters::{player_runtime::{BareHandsIdentity, LocalPlayerSpawn}, survivor_desc::SurvivorDesc},
        core::skinnedmodel::visual::human_visual::HumanVisual,
    };

    #[test]
    fn momentum_uses_game_time_and_movement_not_world_velocity() {
        let mut p = test_player(&mut RandAbstract::new(Random::new(1)));
        let mut state = AnimState::default();
        p.player_moving = true;
        state.update_momentum(&p, 0.55);
        assert_eq!(state.momentum, 1.0);
        p.player_moving = false;
        state.update_momentum(&p, 0.25);
        assert_eq!(state.momentum, 0.0);
    }

    fn test_player(rand: &mut RandAbstract<Random>) -> LocalPlayer {
        let mut p = LocalPlayer::new(rand,
            LocalPlayerSpawn { x:10,y:20,z:0,descriptor:Some(SurvivorDesc::default()),last_stand:false },
            &mut 0, |r| BareHandsIdentity::create_plain(r,7,None),
            |_,_| Ok(HumanVisual::default()), |_,_| Ok(())).unwrap();
        p.current_square = Some((10,20,0));
        p
    }

    /// Run explicitly with the pinned game's install directory; nothing from the game is committed.
    #[test]
    #[ignore = "requires original game assets (PZ_ROOT)"]
    fn real_player_asset_sneak_locomotion() {
        let root = std::env::var_os("PZ_ROOT").expect("PZ_ROOT");
        let fs = ZomboidFileSystem::init(std::path::Path::new(&root)).unwrap();
        let assets = PlayerLocomotionAssets::load(&fs).unwrap();
        let mut rand = RandAbstract::new(Random::new(42));
        let p = test_player(&mut rand);
        let mut c = PlayerController::new(p, &assets).unwrap();
        let time = PlayerFrameTime { multiplier: 1.6, thirty_fps_multiplier: 1.0,
            real_seconds: 1.0/30.0, animation_delta: 1.0/30.0, delta_minutes_per_day: 1.0 };
        // Hold the first press across a whole idle phase, release for walking,
        // run while crouched, repeat with wall geometry, then toggle off.
        let mut sneak_steps = Vec::new();
        for (moving, run, down, wall, sneaking, state, clip) in [
            (false,false,true,false,true,"idle","Bob_IdleSneak"),
            (true,false,false,false,true,"movement","Bob_WalkSneak"),
            (true,true,false,false,true,"run","Bob_RunSneak"),
            (false,false,false,true,true,"idle","Bob_IdleLowSneak"),
            (true,false,false,true,true,"movement","Bob_WalkLowSneak"),
            (true,true,false,true,true,"run","Bob_RunLowSneak"),
            (false,false,true,true,false,"idle",""),
        ] {
            let rates = MovementRateInputs { near_wall_crouching: wall, ..Default::default() };
            let mut distance = 0.0;
            for tick in 0..90 {
                let input = LocalPlayerInput {
                    move_vector: LocalPlayerInput::keyboard_move_vector(moving,false,moving,false,run,true),
                    run_button: run, crouch_button: down, ..Default::default()
                };
                let delta = c.begin_tick(input, &rates, time).unwrap();
                distance += delta.get_length();
                let p = &c.player.base.moving;
                let (x,y,z) = (p.x+delta.x,p.y+delta.y,p.z);
                c.player.set_resolved_position(x,y,z,Some((x.floor() as i32,y.floor() as i32,z.floor() as i32)));
                c.finish_tick(time, false, &mut rand).unwrap_or_else(|e| panic!("{clip} tick={tick}: {e}"));
                assert_eq!(c.player.sneaking, sneaking);
                assert_eq!(c.player.near_wall_crouching, wall && sneaking);
                sneak_steps.extend(c.take_footsteps().into_iter().map(|step| step.kind));
            }
            assert_eq!(c.action_state().to_ascii_lowercase(), state);
            let active = c.active_root_animations();
            if sneaking {
                assert!(active.iter().any(|name| name == clip), "expected {clip}, actual {active:?}");
            } else {
                assert!(!active.is_empty() && active.iter().all(|name| !name.to_ascii_lowercase().contains("sneak")),
                    "standing idle still selects sneak animations: {active:?}");
            }
            if moving { assert!(distance > 0.0, "{clip} has no animation root motion"); }
            assert_eq!(c.skin_palette(assets.skinning()).unwrap().len(), assets.skinning().num_bones());
        }
        assert!(sneak_steps.iter().any(|kind| kind == "sneak_walk"));
        assert!(sneak_steps.iter().any(|kind| kind == "sneak_run"));
    }

    /// Run explicitly with the pinned game's install directory; nothing from the game is committed.
    #[test]
    #[ignore = "requires original game assets (PZ_ROOT)"]
    fn real_player_asset_locomotion() {
        let root = std::env::var_os("PZ_ROOT").expect("PZ_ROOT");
        let fs = ZomboidFileSystem::init(std::path::Path::new(&root)).unwrap();
        let assets = PlayerLocomotionAssets::load(&fs).unwrap();
        let mut rand = RandAbstract::new(Random::new(42));
        let p = test_player(&mut rand);
        let mut c = PlayerController::new(p,&assets).unwrap();
        let time = PlayerFrameTime { multiplier:1.6,thirty_fps_multiplier:1.0,real_seconds:1.0/30.0,animation_delta:1.0/30.0,delta_minutes_per_day:1.0 };
        let rates = MovementRateInputs::default();
        // First run the four root gait states; then exercise a right-angle and
        // an about-face with real turning child states/clip masks.
        let mut footstep_count = 0;
        let mut turning_child_seen = false;
        for (keys,run,sprint,expected) in [
            ([false,false,false,false],false,false,"idle"),
            ([true,false,true,false],false,false,"movement"),
            ([true,false,true,false],true,false,"run"),
            ([true,false,true,false],true,true,"sprint"),
            ([true,false,false,true],false,false,"movement"),
            ([false,true,true,false],false,false,"movement"),
            ([false,false,false,false],false,false,"idle"),
        ] {
            let mut root = 0.0f32;
            let mut actual_displacement = Vector2::default();
            let moving = keys.iter().any(|v| *v);
            for tick in 0..90 {
                let input = LocalPlayerInput {
                    move_vector: LocalPlayerInput::keyboard_move_vector(keys[0],keys[1],keys[2],keys[3],run,true),
                    run_button:run,sprint_button:sprint,..Default::default()
                };
                let delta = c.begin_tick(input,&rates,time).unwrap();
                root += delta.get_length();
                actual_displacement.x += delta.x;
                actual_displacement.y += delta.y;
                let p = &c.player.base.moving;
                let (x,y,z)=(p.x+delta.x,p.y+delta.y,p.z);
                c.player.set_resolved_position(x,y,z,Some((x.floor() as i32,y.floor() as i32,z.floor() as i32)));
                c.finish_tick(time,false,&mut rand).unwrap_or_else(|e| panic!("{expected} keys={keys:?} tick={tick}: {e}"));
                turning_child_seen |= c.player.action_context.get_child_state_names()
                    .iter().any(|s| s.to_ascii_lowercase().starts_with("turning"));
                footstep_count += c.take_footsteps().len();
                assert!(c.pose().is_some());
            }
            assert_eq!(c.action_state().to_ascii_lowercase(),expected);
            if moving {
                assert!(root > 0.0, "moving state {expected} has no animation root");
                let dir = c.player.base.forward_direction;
                assert!(actual_displacement.x * dir.x + actual_displacement.y * dir.y > 0.0,
                    "root displacement {actual_displacement:?} opposes target {dir:?} in {expected}");
            }
            assert_eq!(c.skin_palette(assets.skinning()).unwrap().len(), assets.skinning().num_bones());
        }
        assert!(turning_child_seen, "direction changes did not select the real turning graph");
        assert!(footstep_count > 0, "locomotion graph emitted no footsteps");

        // Force a near-threshold initial condition, then let the real endurance
        // calculation and animation graph select the less strenuous gait.
        use crate::zombie::scripting::objects::moodle_type::MoodleType;
        c.player.stats.set(CharacterStat::Endurance, 0.5001);
        let step = |c: &mut PlayerController, rand: &mut RandAbstract<Random>, input: LocalPlayerInput| {
            let delta = c.begin_tick(input, &rates, time).unwrap();
            let p = &c.player.base.moving;
            let (x,y,z) = (p.x+delta.x,p.y+delta.y,p.z);
            c.player.set_resolved_position(x,y,z,Some((x.floor() as i32,y.floor() as i32,z.floor() as i32)));
            c.finish_tick(time,false,rand).unwrap();
        };
        let sprint = LocalPlayerInput {
            move_vector: LocalPlayerInput::keyboard_move_vector(true,false,true,false,true,true),
            run_button:true,sprint_button:true,..Default::default()
        };
        for _ in 0..30 { step(&mut c, &mut rand, sprint); }
        assert_eq!(c.player.moodles.get_moodle_level(MoodleType::Endurance), 2);
        assert!(!c.player.is_sprinting());
        assert_eq!(c.action_state().to_ascii_lowercase(), "run");
        c.player.stats.set(CharacterStat::Endurance, 0.25001);
        for _ in 0..30 { step(&mut c, &mut rand, sprint); }
        assert_eq!(c.player.moodles.get_moodle_level(MoodleType::Endurance), 3);
        assert!(!c.player.is_running());
        assert_eq!(c.action_state().to_ascii_lowercase(), "movement");
        let exhausted = c.player.stats.get(CharacterStat::Endurance);
        for _ in 0..90 { step(&mut c, &mut rand, LocalPlayerInput::default()); }
        assert_eq!(c.action_state().to_ascii_lowercase(), "idle");
        assert!(c.player.stats.get(CharacterStat::Endurance) > exhausted);
        assert_eq!(c.player.moodles.get_moodle_level(MoodleType::Endurance), 2);
    }
}

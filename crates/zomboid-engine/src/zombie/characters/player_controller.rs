//! The local player's standing, unarmed keyboard locomotion graph. This is deliberately a
//! staged controller rather than IsoPlayer.update(): scene collision and the unported gameplay
//! subsystems are not replaced by velocity constants.
use std::rc::Rc;

use super::action::{
    action_context::ActionContext,
    action_group::{ActionGroup, ActionGroups},
};
use super::player_runtime::{LocalPlayer, LocalPlayerInput, MovementRateInputs, MovementStage};
use super::player_collision::{WallContact,CharacterContact,CharacterBump,BumpChance,BumpSide,bump_side,bump_fall_bound};
use crate::zombie::scripting::objects::moodle_type::MoodleType;
use super::player_window::{climb_window_scratches, open_window_attempt, open_window_exertion, open_window_start, WindowAttempt, WindowAuxAction, WindowMutation};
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
    iso::{iso_directions::IsoDirections, vector2::Vector2},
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
        for name in ["idle", "movement", "run", "sprint", "aim", "strafe", "aim-strafe", "aim-sneak", "climbfence", "openwindow", "closewindow", "climbwindow", "smashwindow", "actions", "slowidleblend", "bumped", "bumped-bump", "collide", "getup"] {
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
    Aim,
    Strafe,
    ClimbFence,
    OpenWindow,
    CloseWindow,
    ClimbWindow,
    SmashWindow,
    WindowAux,
    SlowIdleBlend,
    Bumped,
    CollideWall,
    GetUp,
}

impl AiState {
    fn ignores_movement(self) -> bool {
        matches!(self, Self::ClimbFence | Self::OpenWindow | Self::CloseWindow | Self::ClimbWindow | Self::SmashWindow | Self::CollideWall | Self::GetUp)
    }
    fn is_window(self) -> bool {
        matches!(self, Self::OpenWindow | Self::CloseWindow | Self::ClimbWindow | Self::SmashWindow)
    }
    fn is_collision_reaction(self)->bool {
        matches!(self,Self::Bumped|Self::CollideWall|Self::GetUp)
    }
}

fn ai_state_for(root: &str) -> Result<AiState, String> {
    match root.to_ascii_lowercase().as_str() {
        "idle" => Ok(AiState::Idle),
        "movement" | "run" | "sprint" => Ok(AiState::Movement),
        "aim" | "aim-sneak" => Ok(AiState::Aim),
        "strafe" | "aim-strafe" => Ok(AiState::Strafe),
        "climbfence" => Ok(AiState::ClimbFence),
        "openwindow" => Ok(AiState::OpenWindow),
        "closewindow" => Ok(AiState::CloseWindow),
        "climbwindow" => Ok(AiState::ClimbWindow),
        "smashwindow" => Ok(AiState::SmashWindow),
        "slowidleblend" => Ok(AiState::SlowIdleBlend),
        "bumped" | "bumped-bump" => Ok(AiState::Bumped),
        "collide" => Ok(AiState::CollideWall),
        "getup" => Ok(AiState::GetUp),
        _ => Err(not_ported(&format!("player AI state {root}"))),
    }
}

type Square = (i32, i32, i32);

/// ClimbOverFenceState.setParams for the checked local, ordinary low-fence
/// success branch. The scene owns object/standability/rope checks.
#[derive(Clone, Copy, Debug)]
struct LowFenceClimb {
    start: Square,
    end: Square,
    dir: IsoDirections,
    event_reported: bool,
    started: bool,
    finished: bool,
    voice_played: bool,
}

impl LowFenceClimb {
    fn new(start: Square, end: Square) -> Result<Self, String> {
        let dir = match (end.0.checked_sub(start.0), end.1.checked_sub(start.1), end.2 == start.2) {
            (Some(0), Some(-1), true) => IsoDirections::N,
            (Some(0), Some(1), true) => IsoDirections::S,
            (Some(-1), Some(0), true) => IsoDirections::W,
            (Some(1), Some(0), true) => IsoDirections::E,
            _ => return Err("low fence requires cardinal same-level adjacent squares".into()),
        };
        Ok(Self { start, end, dir, event_reported: false, started: false, finished: false, voice_played: false })
    }

    /// ClimbOverFenceState.execute: preserve the consumed root in next,
    /// except for the explicit transverse clamp and along-axis slide.
    fn execute(&self, player: &mut LocalPlayer, thirty_fps_multiplier: f32) -> Result<([f32;2],[f32;2]), String> {
        player.base.set_forward_iso_direction(self.dir)?;
        let mut current = [player.base.moving.x, player.base.moving.y];
        let mut next = [player.next_x, player.next_y];
        let along = if matches!(self.dir, IsoDirections::N | IsoDirections::S) { 1 } else { 0 };
        let across = 1 - along;
        let end = [self.end.0 as f32, self.end.1 as f32];
        let start = [self.start.0 as f32, self.start.1 as f32];
        current[across] = current[across].clamp(end[across] + 0.05, end[across] + 1.0 - 0.05);
        next[across] = current[across];
        if self.started {
            let target = start[along] + if matches!(self.dir, IsoDirections::N | IsoDirections::W) { -0.1 } else { 1.0 };
            if current[along].floor() != target.floor() {
                let step = 0.05 * thirty_fps_multiplier;
                let delta = target - current[along];
                current[along] += if delta > 0.0 { step.min(delta) } else { (-step).max(delta) };
                next[along] = current[along];
            }
        }
        player.base.moving.x = current[0];
        player.base.moving.y = current[1];
        player.next_x = next[0];
        player.next_y = next[1];
        Ok((current, next))
    }
}

/// Original adjacent object actions share the PlayerActionsState child
/// animation, but floor debris has its own scene completion identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AdjacentAction {
    Window(WindowAuxAction),
    PickupFloorGlass,
}

impl AdjacentAction {
    fn animation(self)-> &'static str {
        match self {
            Self::Window(action)=>action.animation(),
            Self::PickupFloorGlass=>"Loot",
        }
    }
    fn metabolic_target(self)->Option<f32> {
        match self {
            Self::Window(action)=>Some(action.metabolic_target()),
            // ISPickupBrokenGlass.update only calls faceThisObject.
            Self::PickupFloorGlass=>None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct WindowAction {
    span: LowFenceClimb,
    kind: AiState,
    operating: bool,
    outcome: Option<WindowAttempt>,
    stop_after: Option<&'static str>,
    locked: bool,
    permanent: bool,
    exterior: bool,
    target_present: bool,
    smashed_it: bool,
    spawn_floor_glass: bool,
    glass_remaining: bool,
    scratch_rolled: bool,
    scratch_pending: bool,
    aux: Option<AdjacentAction>,
    aux_duration: f32,
    aux_sound_started: bool,
    climb_end: bool,
    // ISOpenCloseWindow duration is one timed-action unit; climb is zero.
    action_started: bool,
    action_progress: f32,
}

impl WindowAction {
    fn new(start: Square, end: Square, kind: AiState) -> Result<Self,String> {
        Ok(Self::with_span(LowFenceClimb::new(start,end)?,kind))
    }
    fn with_span(span:LowFenceClimb,kind:AiState)->Self {
        Self { span, kind, operating: true,
            outcome: None, stop_after: None, locked: false, permanent: false, exterior: false,
            target_present: true, smashed_it: false, spawn_floor_glass: false, glass_remaining: false, scratch_rolled: false,
            scratch_pending: false, aux: None, aux_duration: 0.0, aux_sound_started: false,
            climb_end: false, action_started: false, action_progress: 0.0 }
    }
    fn outcome_name(self) -> Option<&'static str> {
        match self.outcome? {
            WindowAttempt::Struggle => Some("struggle"),
            WindowAttempt::Success => Some("success"),
            WindowAttempt::Fail | WindowAttempt::BreakLock => Some("fail"),
        }
    }
    /// ClimbThroughWindowState.execute: center on the opening before
    /// Started; after Started slide along the traversal axis if necessary.
    fn execute_climb(&self, player: &mut LocalPlayer, multiplier: f32) -> Result<([f32;2],[f32;2]), String> {
        let f = self.span;
        player.base.set_forward_iso_direction(f.dir)?;
        let mut current = [player.base.moving.x, player.base.moving.y];
        let mut next = [player.next_x, player.next_y];
        let along = if matches!(f.dir,IsoDirections::N|IsoDirections::S) {1} else {0};
        let across = 1-along;
        let start = [f.start.0 as f32,f.start.1 as f32];
        let step = 0.05*multiplier;
        let axis_target = if !f.started { Some((across,start[across]+0.5)) } else {
            let target = start[along]+if matches!(f.dir,IsoDirections::N|IsoDirections::W) {-0.1} else {1.0};
            (current[along].floor()!=target.floor()).then_some((along,target))
        };
        if let Some((axis,target)) = axis_target {
            if current[axis]!=target {
                current[axis] += (target-current[axis]).clamp(-step,step);
                next[axis]=current[axis];
            }
        }
        player.base.moving.x=current[0]; player.base.moving.y=current[1];
        player.next_x=next[0]; player.next_y=next[1];
        Ok((current,next))
    }
}

/// IsoGameCharacter.faceThisObject for an ordinary unattached IsoBrokenGlass.
/// DirectionFromVector runs even when the normalized offset is zero;
/// IsoDirections.fromAngle(0,0) is E. Only the second, continuous facing
/// assignment is skipped in that case.
fn face_floor_glass(player:&mut LocalPlayer,square:Square)->Result<(),String>{
    let mut offset=Vector2::default();
    offset.set(square.0 as f32+0.5-player.base.moving.x,
        square.1 as f32+0.5-player.base.moving.y);
    offset.normalize();
    player.base.set_forward_iso_direction(IsoDirections::from_angle_xy(offset.x,offset.y))?;
    if offset.get_length_squared()>0.0 {
        player.base.set_forward_direction(offset.x,offset.y)?;
    }
    Ok(())
}

/// Variables owned by the locomotion/state-machine component, not the save record.
struct AnimState {
    ai: AiState,
    state_run: bool,
    state_sprint: bool,
    state_aim: bool,
    state_aim_floor: bool,
    state_aim_floor_distance: f32,
    state_strafe_aim: bool,
    state_strafe_speed: f32,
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
    fence: Option<LowFenceClimb>,
    window: Option<WindowAction>,
    window_mutation: Option<(Square,Square,WindowMutation)>,
    floor_glass_pickup: Option<(Square,Square)>,
    requires_slow_idle_blend: Option<bool>,
    bump_side:Option<BumpSide>,
    bump_done:bool,
    bump_fall:bool,
    bump_staggered:bool,
    bump_fall_finished:Option<bool>,
    bumped_character:Option<u64>,
    bump_count:i32,
    fall_on_front:bool,
    collision_voice:Option<bool>,
    collide_wall:bool,
    wall_contact:WallContact,
    last_collide_time:f32,
    get_up_walk:Option<bool>,
    get_up_quick:Option<bool>,
}

impl Default for AnimState {
    fn default() -> Self {
        Self {
            ai: AiState::Idle, state_run: false, state_sprint: false,
            state_aim: false, state_aim_floor: false, state_aim_floor_distance: 0.0,
            state_strafe_aim: false, state_strafe_speed: 1.0, momentum: 0.0,
            max_twist: 15.0, target_twist: 0.0, excess_twist: 0.0,
            turning: false, turning90: false, turning_around: false, initial_turning_around_target: 0.0,
            previous_state: String::new(), indoors: false, footsteps: Vec::new(), fence: None,
            window: None, window_mutation: None, floor_glass_pickup: None, requires_slow_idle_blend: None,
            bump_side:None,bump_done:false,bump_fall:false,bump_staggered:false,
            bump_fall_finished:None,bumped_character:None,bump_count:0,fall_on_front:false,
            collision_voice:None,collide_wall:false,wall_contact:WallContact::default(),
            last_collide_time:0.0,get_up_walk:None,get_up_quick:None,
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

    /// IdleState.setParams/enter and PlayerMovementState/PlayerAimState/
    /// PlayerStrafeState.setParams on enter/exit. Java maps
    /// movement, run, sprint to the same singleton AI state, so a gait change alone does
    /// not re-enter it. aim-strafe is the same singleton as strafe, so
    /// StateMachine.ensureSubstateActive skips that AI substate while the
    /// animation layer still plays it. These states' execute/animEvent/
    /// getDeltaModifiers are base no-ops in the local no-combat slice.
    fn change_ai(&mut self, player: &mut LocalPlayer, ai: AiState) {
        if self.ai == ai { return; }
        self.snapshot_ai_params(player, self.ai);
        if self.ai == AiState::ClimbFence {
            self.fence = None;
            player.ignore_movement = false;
        }
        if self.ai.is_window() {
            self.window = None;
            player.ignore_movement = false;
        }
        if self.ai==AiState::Bumped {
            self.bump_side=None;
            self.bump_staggered=false;
            self.bump_fall=false;
            self.bump_fall_finished=None;
            self.bumped_character=None;
            self.collision_voice=None;
            player.on_floor=false;
            player.block_movement=false;
        }
        if self.ai==AiState::CollideWall {
            self.collide_wall=false;
            self.collision_voice=None;
            player.ignore_movement=false;
        }
        if self.ai==AiState::GetUp {
            self.get_up_walk=None;
            self.fall_on_front=false;
            player.on_floor=false;
            player.ignore_movement=false;
            player.block_movement=false;
        }
        self.ai = ai;
        if ai == AiState::Idle {
            player.aiming = false;
            player.on_floor = false;
        } else if ai.ignores_movement() {
            // Enter only via a validated request. All unsupported outcome
            // branches are excluded at initiation, not rolled and overridden.
            player.ignore_movement = true;
            if matches!(ai,AiState::ClimbFence|AiState::ClimbWindow) { player.dirty_recalc_grid_stack_time = 20.0; }
            if let Some(w) = self.window {
                // Valid cardinal direction already checked by request.
                let _ = player.base.set_forward_iso_direction(w.span.dir);
            }
        } else {
            self.snapshot_ai_params(player, ai);
        }
        match ai {
            AiState::Bumped=>{
                self.bump_done=false;
                self.bump_fall_finished=Some(false);
                player.block_movement=true;
            }
            AiState::CollideWall=>{
                player.aiming=false;
                self.collide_wall=true;
            }
            AiState::GetUp=>{
                player.block_movement=true;
                player.force_run=false;
                player.force_sprint=false;
                self.get_up_quick=Some(player.pressed_run_button.unwrap_or(false)
                    || player.moodles.get_moodle_level(MoodleType::Panic)>1);
                if player.pressed_movement.unwrap_or(false){self.get_up_walk=Some(true);}
            }
            _=>{}
        }
    }

    fn snapshot_ai_params(&mut self, player: &LocalPlayer, ai: AiState) {
        match ai {
            AiState::Idle | AiState::ClimbFence | AiState::OpenWindow | AiState::CloseWindow | AiState::ClimbWindow | AiState::SmashWindow | AiState::WindowAux | AiState::SlowIdleBlend | AiState::Bumped | AiState::CollideWall | AiState::GetUp => {}
            AiState::Movement => {
                self.state_run = player.is_running();
                self.state_sprint = player.is_sprinting();
            }
            AiState::Aim => {
                self.state_aim = player.aiming;
                self.state_aim_floor = false;
                self.state_aim_floor_distance = 0.0;
            }
            AiState::Strafe => {
                self.state_strafe_aim = player.aiming;
                self.state_strafe_speed = if player.strafe_speed_set { player.strafe_speed } else { 1.0 };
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
            "canclimbdownrope" => (SlotValue::Bool(false), true),
            "fallonfront" => (SlotValue::Bool(self.fall_on_front),false),
            "bumped" => (SlotValue::Bool(self.bump_side.is_some()),true),
            "bumptype" => (SlotValue::String(Some(self.bump_side.map_or("",BumpSide::as_str).into())),false),
            "bumpdone" => (SlotValue::Bool(self.bump_done),false),
            "bumpfall" => (SlotValue::Bool(self.bump_fall),false),
            "bumpfalltype" => (SlotValue::String(Some(String::new())),false),
            "bumpstaggered" => (SlotValue::Bool(self.bump_staggered),false),
            "bumpfallanimfinished" => (SlotValue::Bool(self.bump_fall_finished?),false),
            "collidetype" => (SlotValue::String(self.collide_wall.then(||"wall".into())),false),
            "playervoicesound" if self.ai.is_collision_reaction() => (SlotValue::Bool(self.collision_voice?),false),
            "getupwalk" => (SlotValue::Bool(self.get_up_walk?),false),
            "getupquick" => (SlotValue::Bool(self.get_up_quick?),false),
            "onbed" | "sittingonfurniture" | "sitonground" => (SlotValue::Bool(false),true),
            "climbingfence" if self.ai == AiState::ClimbFence => (SlotValue::Bool(true), false),
            "climbfencestarted" if self.ai == AiState::ClimbFence => (SlotValue::Bool(self.fence?.started), false),
            "climbfencefinished" if self.ai == AiState::ClimbFence => (SlotValue::Bool(self.fence?.finished), false),
            "climbfenceoutcome" if self.ai == AiState::ClimbFence => (SlotValue::String(Some("success".into())), false),
            "fencelungex" | "fencelungey" if self.ai == AiState::ClimbFence => (SlotValue::Float(0.0), false),
            "playervoicesound" if self.ai == AiState::ClimbFence => (SlotValue::Bool(self.fence?.voice_played), false),
            "bopenwindow" if self.ai == AiState::OpenWindow => (SlotValue::Bool(self.window?.operating),false),
            "bclosewindow" if self.ai == AiState::CloseWindow => (SlotValue::Bool(self.window?.operating),false),
            "bsmashwindow" if self.ai == AiState::SmashWindow => (SlotValue::Bool(self.window?.operating),false),
            "ownersmashedit" if self.ai == AiState::SmashWindow => (SlotValue::Bool(self.window?.smashed_it),false),
            "openwindowoutcome" if self.ai == AiState::OpenWindow => (SlotValue::String(Some(self.window?.outcome_name()?.into())),false),
            "closewindowoutcome" if self.ai == AiState::CloseWindow => (SlotValue::String(Some(self.window?.outcome_name()?.into())),false),
            "stopafteranimlooped" if self.ai.is_window() => (SlotValue::String(Some(self.window?.stop_after?.into())),false),
            "climbwindowstarted" if self.ai == AiState::ClimbWindow => (SlotValue::Bool(self.window?.span.started),false),
            "climbwindowend" if self.ai == AiState::ClimbWindow => (SlotValue::Bool(self.window?.climb_end),false),
            "climbwindowfinished" if self.ai == AiState::ClimbWindow => (SlotValue::Bool(self.window?.span.finished),false),
            "climbwindowoutcome" if self.ai == AiState::ClimbWindow => (SlotValue::String(Some("success".into())),false),
            "playervoicesound" if self.ai == AiState::ClimbWindow => (SlotValue::Bool(self.window?.span.voice_played),false),
            "isperforminganaction" => (SlotValue::Bool(self.window.is_some_and(|w| w.aux.is_some() && w.action_started)),true),
            "performingaction" if self.window.is_some_and(|w| w.action_started) => (SlotValue::String(Some(self.window?.aux?.animation().into())),false),
            "lootposition" if self.window.is_some_and(|w| w.action_started) => {
                let position = match self.window?.aux? {
                    AdjacentAction::Window(WindowAuxAction::RemoveGlass) => "Mid",
                    AdjacentAction::Window(WindowAuxAction::AddSheet) => "High",
                    AdjacentAction::PickupFloorGlass => "Low",
                    _ => return None,
                };
                (SlotValue::String(Some(position.into())),false)
            }
            "removebarricade" if self.window.is_some_and(|w| w.action_started) => {
                let position = match self.window?.aux? {
                    AdjacentAction::Window(WindowAuxAction::Unbarricade {crowbar:true,high:true}) => "CrowbarHigh",
                    AdjacentAction::Window(WindowAuxAction::Unbarricade {crowbar:true,high:false}) => "CrowbarMid",
                    _ => return None,
                };
                (SlotValue::String(Some(position.into())),false)
            }
            "requiresslowidleblend" => (SlotValue::Bool(self.requires_slow_idle_blend?),false),
            // These registered callbacks are false in the checked naked, standing, no-combat,
            // no-trees/no-timed-action slice. Unregistered variables remain absent, not false slots.
            "bknockeddown" | "hashitreaction" | "bdoshove" | "bdostomp"
            | "bisgrappling" | "bdograpple" | "bshoveaiming"
            | "initiateattack" | "isoverencumbered"
            | "attackanim" => (SlotValue::Bool(false), true),
            "intrees" if self.ai==AiState::Bumped => (SlotValue::Bool(false),true),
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
    injury_severity: i32,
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
            "strafe" => if self.player.sneaking { 0.2 } else { 0.3 },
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
        // Global SetVariable handler, then state animation event. Only the
        // two original success-clip writes are admitted here.
        if let AnimEventKind::SetVariable { variable_reference, set_variable_value } = &event.kind {
            // IsoGameCharacter.OnAnimEvent_SetVariable is a global handler:
            // the callback writes the bool even on an outgoing track.
            // BumpStaggered does not itself clear BumpType or movement block;
            // BumpedState.execute reads the updated bool on the next tick.
            let key=variable_reference.name.to_ascii_lowercase();
            if matches!(key.as_str(),"bumpdone"|"bumpstaggered"|"bumpfallanimfinished") {
                let value=set_variable_value.eq_ignore_ascii_case("true");
                if !value&&!set_variable_value.eq_ignore_ascii_case("false"){
                    return Err(not_ported(&format!("non-boolean bump event {}",variable_reference.name)));
                }
                match key.as_str(){
                    "bumpdone"=>self.state.bump_done=value,
                    "bumpstaggered"=>self.state.bump_staggered=value,
                    _=>self.state.bump_fall_finished=Some(value),
                }
                self.ctx.report_event_for_state(layer_state_name,name);
                return Ok(());
            }
            if variable_reference.name.eq_ignore_ascii_case("requiresSlowIdleBlend")
                && matches!(set_variable_value.as_str(),"true"|"false") {
                self.state.requires_slow_idle_blend=Some(set_variable_value=="true");
                self.ctx.report_event_for_state(layer_state_name,name);
                return Ok(());
            }
            if self.state.ai == AiState::ClimbFence && set_variable_value == "true" {
                let fence = self.state.fence.as_mut().ok_or("missing active fence params")?;
                match variable_reference.name.to_ascii_lowercase().as_str() {
                    "climbfencestarted" => fence.started = true,
                    "climbfencefinished" => fence.finished = true,
                    _ => return Err(not_ported(&format!("fence animation variable {}", variable_reference.name))),
                }
                self.ctx.report_event_for_state(layer_state_name, name);
                return Ok(());
            }
            if self.state.ai == AiState::ClimbWindow && set_variable_value == "true" {
                let w = self.state.window.as_mut().ok_or("missing active window params")?;
                match variable_reference.name.to_ascii_lowercase().as_str() {
                    "climbwindowstarted" => w.span.started = true,
                    "climbwindowend" => w.climb_end = true,
                    "climbwindowfinished" => w.span.finished = true,
                    _ => return Err(not_ported(&format!("window animation variable {}",variable_reference.name))),
                }
                self.ctx.report_event_for_state(layer_state_name,name);
                return Ok(());
            }
        }
        // IsoGameCharacter.OnAnimEvent: handler, ActionContext.reportEvent, then AI state's event.
        // Idle and PlayerMovementState have no additional gameplay event in this asset subset.
        match name.to_ascii_lowercase().as_str() {
            "footstep" => self.footstep(event.parameter_value.as_deref().unwrap_or(""), rand)?,
            "damagewhileintrees"=>{
                super::player_collision::damage_while_in_trees(self.player,rand,self.injury_severity)?;
            }
            "fallonfront" | "fallonback" if self.state.ai==AiState::Bumped=>{
                let value=event.parameter_value.as_deref().is_some_and(|s|s.eq_ignore_ascii_case("true"));
                if name.eq_ignore_ascii_case("FallOnFront"){self.state.fall_on_front=value;}
                self.player.on_floor=value;
            }
            "playcollidesound" if layer_state_name.is_some_and(|s|s.eq_ignore_ascii_case("collide"))=>{
                let _=rand.next_long(i64::MAX);
            }
            "playervoicesound" if matches!(event.parameter_value.as_deref(),Some("PainFromFallLow"|"PainFromRunIntoWall"))=>{
                if self.state.ai.is_collision_reaction(){self.state.collision_voice=Some(true);}
            }
            "playsound" if matches!(event.parameter_value.as_deref(),Some("FallLight"|"FallHeavy"|"BodyHitGround"))=>{
                let _=rand.next_long(i64::MAX);
            }
            "activeanimfinishing" if self.state.ai == AiState::SmashWindow
                && layer_state_name.is_some_and(|s| s.eq_ignore_ascii_case("smashwindow")) => {
                self.state.window.as_mut().ok_or("missing smash window params")?.operating=false;
            }
            "attackcollisioncheck" if self.state.ai == AiState::SmashWindow => {
                let w=self.state.window.as_mut().ok_or("missing smash window params")?;
                // SmashWindowState.animEvent acts on the actual collision event, before finishing.
                if !w.smashed_it && w.target_present && w.operating {
                    w.smashed_it=true;
                    // IsoWindow.addBrokenGlass -> IsoBrokenGlass constructor runs
                    // before the hand injury, using the same original Rand.
                    let floor_glass=w.spawn_floor_glass.then(||rand.next(4) as u8);
                    self.state.window_mutation=Some((w.span.start,w.span.end,WindowMutation::Smash{floor_glass}));
                    let fast=self.player.has_trait("FastHealer");
                    let slow=self.player.has_trait("SlowHealer");
                    self.player.body_damage.set_scratched_window(rand,fast,slow,self.injury_severity)?;
                    // DummyCharacterSoundEmitter.playVocals has no RNG draw.
                }
            }
            "attackcollisioncheck" if _track.is_some_and(|t| t.name=="Bob_WindowSmash") => {
                // Outgoing smash animation after the operation was cancelled.
            }
            "activeanimlooped" | "activeanimfinished" | "activeanimfinishing"
            | "nonloopedanimfadeout" | "noanimconditionspass" => {},
            "windowanimlooped" | "windowopenattempt" | "windowstrugglesound" | "windowopensuccess" | "windowclosesuccess" => {
                // State animEvent ignores callbacks from outgoing layers
                // once the active operation has ended/cancelled.
                if matches!(self.state.ai,AiState::OpenWindow|AiState::CloseWindow) {
                    let w = self.state.window.as_mut().ok_or("missing window params")?;
                    if w.operating && !w.target_present {
                        w.operating = false;
                    } else if w.operating {
                        let parameter = event.parameter_value.as_deref().unwrap_or("");
                        match name.to_ascii_lowercase().as_str() {
                            "windowanimlooped" if parameter.eq_ignore_ascii_case("start") => {
                                w.outcome = Some(if w.kind == AiState::OpenWindow {
                                    open_window_start(w.locked, w.permanent, w.exterior)
                                } else { WindowAttempt::Success });
                            }
                            "windowanimlooped" => {
                                if w.stop_after.is_some_and(|stop| parameter.eq_ignore_ascii_case(stop)) {
                                    w.operating = false;
                                }
                            }
                            "windowopenattempt" if w.kind == AiState::OpenWindow => {
                                // IsoGameCharacter.exert applies the Jogger trait before Stats.remove.
                                let mut exertion = open_window_exertion(self.player.perk_level("Fitness"));
                                if self.player.has_trait("Jogger") { exertion *= 0.9; }
                                self.player.stats.remove(CharacterStat::Endurance, exertion);
                                let result = open_window_attempt(self.player.perk_level("Strength"),
                                    self.player.has_trait("Burglar"), w.locked, w.permanent, w.exterior,
                                    |bound| rand.next(bound));
                                match result {
                                    WindowAttempt::Struggle => {}, // Original leaves the existing outcome unchanged.
                                    WindowAttempt::Success => w.outcome = Some(result),
                                    WindowAttempt::Fail => {
                                        w.outcome = Some(result);
                                        w.stop_after = Some("fail");
                                    }
                                    WindowAttempt::BreakLock => {
                                        // DummyCharacterSoundEmitter.playSound(String, IsoObject).
                                        let _ = rand.next(i32::MAX);
                                        w.permanent = true;
                                        w.target_present = false;
                                        w.outcome = Some(WindowAttempt::Fail);
                                        w.stop_after = Some("fail");
                                        self.state.window_mutation = Some((w.span.start, w.span.end, WindowMutation::BreakLock));
                                    }
                                }
                            }
                            "windowstrugglesound" if w.kind == AiState::OpenWindow => {
                                if w.outcome == Some(WindowAttempt::Struggle) {
                                    // IsoGameCharacter.playSound uses the Dummy emitter's int draw.
                                    let _ = rand.next(i32::MAX);
                                }
                            }
                            "windowopensuccess" if w.kind == AiState::OpenWindow => {
                                if w.stop_after != Some("success") {
                                    self.state.window_mutation = Some((w.span.start,w.span.end,WindowMutation::Toggle {open:true}));
                                    w.locked = false;
                                }
                                w.stop_after = Some("success");
                            }
                            "windowclosesuccess" if w.kind == AiState::CloseWindow => {
                                if w.stop_after != Some("success") {
                                    self.state.window_mutation = Some((w.span.start,w.span.end,WindowMutation::Toggle {open:false}));
                                    w.locked = false;
                                }
                                w.stop_after = Some("success");
                            }
                            _ => {} // Other window-state callbacks are ignored by the original.
                        }
                    }
                }
            }
            "playervoicesound" if event.parameter_value.as_deref()==Some("ClimbWindow") => {
                if self.state.ai == AiState::ClimbWindow {
                    self.state.window.as_mut().ok_or("missing window params")?.span.voice_played=true;
                }
            }
            "playsound" if matches!(event.parameter_value.as_deref(),Some("OpenWindow"|"CloseWindow"|"ClimbThroughWindow"|"Hammering")) => {
                let _=rand.next_long(i64::MAX);
            }
            "playfencesound" if self.state.ai == AiState::ClimbFence && event.parameter_value.as_deref() == Some("ClimbOverFenceLow") => {
                // DummySoundManager.isListenerInRange returns false.
            }
            "playervoicesound" if self.state.ai == AiState::ClimbFence && matches!(event.parameter_value.as_deref(), Some("JumpLow" | "JumpHigh")) => {
                // Original sets a latch, then DummyCharacterSoundEmitter.playVocals returns 0.
                self.state.fence.as_mut().ok_or("missing active fence params")?.voice_played = true;
            }
            "playsound" if event.parameter_value.as_deref() == Some("LandLight")
                && (matches!(self.state.ai,AiState::ClimbFence|AiState::ClimbWindow) || layer_state_name.is_some_and(|s| s.eq_ignore_ascii_case("climbFence")||s.eq_ignore_ascii_case("climbwindow"))) => {
                // Global PlaySound uses DummyCharacterSoundEmitter.playSoundImpl.
                // Unlike playVocals this allocates a random long sound handle.
                let _ = rand.next_long(i64::MAX);
            }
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
    climb_correction: Option<([f32;2],[f32;2])>,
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
            globals: assets.globals.clone(), end_regen: assets.end_regen, sandbox: assets.sandbox.clone(), climb_correction: None })
    }

    /// Consume the root calculated by the previous postupdate; no dt multiplication.
    /// Scene mover should resolve the returned displacement exactly once and update
    /// player.current_square/position before finish_frame. Source input rates are sampled
    /// at the old square, before collision is committed.
    pub fn begin_frame(&mut self, time: PlayerFrameTime) -> Result<Vector2, String> {
        time.validate()?;
        if self.frame_time.is_some() { return Err("previous player frame has not finished".into()); }
        if self.player.current_square.is_none() { return Err("player locomotion requires a resolved square".into()); }
        self.climb_correction = None;
        self.player.preupdate();
        self.player.update_running_time(&mut self.animation_player, time.thirty_fps_multiplier);
        if self.state.last_collide_time>0.0 {
            self.state.last_collide_time-=time.thirty_fps_multiplier;
        }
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
        if input.gamepad
            || rates.foot_injury_update_required
            || !rates.bag_speed_modifiers.is_empty() || rates.equipped_no_sprint || rates.tutorial
            || (self.player.on_floor&&!self.state.ai.is_collision_reaction()) || self.player.is_dead() || self.player.asleep
            || (self.player.ignore_movement && !self.state.ai.ignores_movement()) || (self.player.block_movement&&!self.state.ai.is_collision_reaction()) || self.player.has_path
            || self.player.in_vehicle || self.player.timed_action_active || self.player.grappling
            || self.player.auto_walk || self.player.animating_backwards || self.player.falling
            || self.player.fall_time > 2.0 || input.attack_pressed || input.interact_pressed
        {
            return Err(not_ported("player controller outside unarmed standing keyboard/mouse locomotion"));
        }
        if rates.in_trees_no_bush&&!rates.in_trees
            || rates.tree_slow_factor.is_some_and(|v|!v.is_finite()||v<=0.0||!rates.in_trees_no_bush){
            return Err("invalid original tree terrain facts".into());
        }
        self.player.inventory.current_carry_weight()?;
        if !input.move_vector.x.is_finite() || !input.move_vector.y.is_finite()
            || !input.aim_vector.x.is_finite() || !input.aim_vector.y.is_finite() {
            return Err("invalid player input vector".into());
        }
        Ok(())
    }

    fn prepare_input(&mut self, mut input: LocalPlayerInput, rates: &MovementRateInputs, time: PlayerFrameTime,
        mut rand: Option<&mut RandAbstract<Random>>,
        auto_drink: impl FnOnce(&mut LocalPlayer) -> Result<(), String>,
        separate: impl FnOnce(&mut LocalPlayer,&mut AnimState,Option<&mut RandAbstract<Random>>)->Result<(),String>,
    ) -> Result<(), String> {
        self.validate_input(&input, rates)?;
        // IsoGameCharacter.isInTrees2 explicitly excludes BumpedState.
        let mut suppressed_trees;
        let rates=if self.state.ai==AiState::Bumped {
            suppressed_trees=rates.clone();
            suppressed_trees.in_trees=false;
            suppressed_trees.in_trees_no_bush=false;
            suppressed_trees.tree_slow_factor=None;
            &suppressed_trees
        } else {rates};
        self.player.in_trees_no_bush=rates.in_trees_no_bush;
        self.player.tree_trip_pending=false;
        let active_climb = self.state.ai == AiState::ClimbFence;
        let pending_climb = self.state.fence.is_some() && !active_climb;
        let active_window = self.state.ai.is_window();
        // ISBaseTimedAction defaults stopOnWalk/Run/Aim to true for these
        // window actions. Before entering the AI state, honour cancellation.
        if !active_window && self.state.window.is_some() && self.state.window.is_some_and(|w|!w.span.event_reported || w.aux.is_some())
            && (input.move_vector.get_length_squared()!=0.0 || input.aim_button) {
            self.state.window=None;
        }
        let pending_window = self.state.window.is_some() && !active_window;
        if active_climb || active_window || self.state.ai.ignores_movement() {
            // IsoPlayer.updateInternal2: sneak/near-wall precede the
            // ignoreMovement early return. Ordinary movement and player
            // endurance update do not run; the base stats stage still does.
            self.player.pressed_movement = Some(input.move_vector.get_length_squared() != 0.0);
            self.player.update_sneak_key(input.crouch_button);
            self.player.near_wall_crouching = self.player.sneaking && rates.near_wall_crouching;
            if active_window||self.state.ai.is_collision_reaction() { self.player.pressed_run_button=Some(input.run_button); }
        } else {
        if pending_climb || pending_window {
            // This bounded adjacent zero-time action is stationary; no
            // pathfind or concurrent action is accepted by the request.
            input.move_vector = Vector2::default();
            input.aim_vector = Vector2::default();
            input.aim_button = false;
            input.run_button = false;
            input.sprint_button = false;
        }
        input.animation_ready = true;
        input.rendered_angle = Some(self.animation_player.get_rendered_angle());
        // IsoPlayer.getAimVector returns zero unless isAnyAimKeyDown,
        // even if forceAim independently makes isAiming true.
        if input.aim_button {
            input.aim_vector.normalize();
        } else {
            input.aim_vector.set(0.0, 0.0);
        }
        let globals = &self.globals;
        let end_regen = self.end_regen;
        let severity=self.sandbox.get_int("InjurySeverity").ok_or("missing InjurySeverity sandbox option")?;
        let state=&mut self.state;
        let mut separate=Some(separate);
        self.player.update_movement_input_with_hooks(input, rates, time.multiplier, time.thirty_fps_multiplier, time.real_seconds,
            state.ai==AiState::Bumped, |player,stage| {
            if stage==MovementStage::Separate {
                if !pending_climb&&!pending_window {
                    if let Some(separate)=separate.take(){separate(player,state,rand.as_deref_mut())?;}
                }
                return Ok(());
            }
            if let Some(facts)=rates.foot_injury {
                if let Some(rand)=rand.as_deref_mut() {
                    player.update_foot_injuries(facts,time.thirty_fps_multiplier,severity,rand)?;
                } else if facts.barefoot && (facts.broken_glass || facts.terrain_modifier!=0) {
                    return Err(not_ported("IsoPlayer.updateFootInjuries requires explicit RNG"));
                }
            }
            Ok(())
        }, |player| {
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
        if self.player.tree_trip_pending {
            self.request_tree_trip()?;
        }
        if let Some(fence) = self.state.fence.as_mut() {
            if self.player.current_square != Some(fence.start) {
                return Err("low fence start square changed during facing wait".into());
            }
            self.player.base.set_forward_iso_direction(fence.dir)?;
            let dir = self.player.base.forward_direction;
            self.animation_player.set_target_direction(dir.x, dir.y);
            // ISClimbOverFence.waitToStart: faceDirection then shouldBeTurning.
            let twisting = pz_math::rad_to_deg(self.animation_player.target_twist_angle).abs() > 1.0;
            let turning = pz_math::rad_to_deg(self.animation_player.excess_twist).abs() > 1.0
                || (self.state.turning && twisting);
            if !turning && !fence.event_reported {
                if let Some(thermo) = self.player.body_damage.thermoregulator.as_mut() {
                    thermo.set_metabolic_target(4.0); // Metabolics.JumpFence
                }
                self.player.action_context.report_event("EventClimbFence");
                fence.event_reported = true;
            }
        }
        if let Some(w) = self.state.window.as_mut() {
            if self.player.current_square!=Some(w.span.start) { return Err("window start square changed during facing wait".into()); }
            // faceThisObject's BarricadeAble branch faces N/W from the
            // object's square and S/E from its opposite; climb's Lua
            // faceDirection yields the same cardinal direction.
            if w.aux==Some(AdjacentAction::PickupFloorGlass) {
                // IsoObject.getFacingPosition for unattached floor debris:
                // actual square center, not the cardinal window-edge normal.
                face_floor_glass(&mut self.player,w.span.end)?;
            } else {
                self.player.base.set_forward_iso_direction(w.span.dir)?;
            }
            let dir=self.player.base.forward_direction;
            self.animation_player.set_target_direction(dir.x,dir.y);
            let twisting=pz_math::rad_to_deg(self.animation_player.target_twist_angle).abs()>1.0;
            let turning=pz_math::rad_to_deg(self.animation_player.excess_twist).abs()>1.0 || (self.state.turning&&twisting);
            if let Some(aux)=w.aux {
                if w.action_started || !turning {
                    if w.action_started { w.action_progress+=time.multiplier; }
                    else if matches!(aux,AdjacentAction::PickupFloorGlass|AdjacentAction::Window(WindowAuxAction::RemoveGlass)) {
                        self.player.action_context.report_event("EventLootItem");
                    }
                    w.action_started=true;
                    w.span.event_reported=true;
                    if let (Some(t),Some(target))=(self.player.body_damage.thermoregulator.as_mut(),aux.metabolic_target()){t.set_metabolic_target(target);}
                    if w.action_progress>=w.aux_duration {
                        w.operating=false;
                    }
                }
            } else if !w.span.event_reported && (w.action_started || !turning) {
                if w.action_started { w.action_progress+=time.multiplier; }
                w.action_started=true;
                if w.kind==AiState::ClimbWindow {
                    if let Some(t)=self.player.body_damage.thermoregulator.as_mut(){t.set_metabolic_target(4.0);}
                }
                if w.kind==AiState::ClimbWindow || w.kind==AiState::SmashWindow || w.action_progress>=1.0 {
                    self.player.action_context.report_event(match w.kind {
                        AiState::OpenWindow=>"EventOpenWindow",
                        AiState::CloseWindow=>"EventCloseWindow",
                        AiState::SmashWindow=>"EventSmashWindow",
                        _=>"EventClimbWindow",
                    });
                    w.span.event_reported=true;
                }
            }
        }
        }
        // IsoPlayer.updateInternal1:2075 -> IsoGameCharacter.update:8952 ->
        // calculateStats:9059. Moodles read the stats before calculateStats.
        let dead = self.player.is_dead();
        self.player.moodles.update_endurance(&self.player.stats, &self.player.body_damage, dead)?;
        let carried = self.player.inventory.current_carry_weight()?;
        self.player.moodles.update_heavy_load(carried, self.player.max_weight, &self.player.body_damage, dead)?;
        self.player.moodles.update_awake_needs(&self.player.stats, &self.player.body_damage, dead)?;
        self.player.moodles.update_food_eaten(&self.player.body_damage, dead);
        self.player.moodles.update_injuries(&self.player.stats,&self.player.body_damage,dead)?;
        self.player.update_carry_strength();
        // BodyDamage.Update occurs after Moodles.Update and before calculateStats.
        // Standing healthy slice: food healing is handled by the full body tick
        // once injuries/health updates are live.
        self.player.body_damage.advance_food_timer(time.multiplier);
        // The initial glass injury is live. Project its stored damage and pain
        // without claiming the still-unconnected BodyPart.DamageUpdate lifecycle.
        if self.player.body_damage.body_parts.iter().any(|p|
            p.health<100.0 || p.deep_wound_time>0.0 || p.scratch_time>0.0 || p.cut_time>0.0) {
            let severity=self.sandbox.get_int("InjurySeverity").ok_or("missing InjurySeverity sandbox option")?;
            self.player.body_damage.refresh_local_injury_pain(&mut self.player.stats,severity,time.multiplier);
            self.player.body_damage.refresh_local_injury_health();
        }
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
        // OpenWindowState/CloseWindowState.execute is in StateMachine.update,
        // after the base stats stage. Raw movement cancels, not a synthetic
        // completion or a scene toggle.
        if active_window && self.state.ai != AiState::ClimbWindow {
            let w=self.state.window.as_mut().ok_or("missing window params")?;
            if input.move_vector.get_length_squared()!=0.0 || !w.target_present {w.operating=false;}
            if w.operating { self.player.base.set_forward_iso_direction(w.span.dir)?; }
            if w.kind==AiState::SmashWindow {
                if let Some(t)=self.player.body_damage.thermoregulator.as_mut(){t.set_metabolic_target(2.5);}
            }
        }
        if active_climb {
            self.climb_correction = Some(self.state.fence.ok_or("missing active fence params")?
                .execute(&mut self.player, time.thirty_fps_multiplier)?);
        }
        if self.state.ai==AiState::Bumped {
            self.player.block_movement=self.state.bump_fall||self.state.bump_staggered;
        }
        if self.state.ai==AiState::CollideWall {self.state.last_collide_time=70.0;}
        if self.state.ai==AiState::ClimbWindow {
            self.climb_correction=Some(self.state.window.ok_or("missing climb window params")?.execute_climb(&mut self.player,time.thirty_fps_multiplier)?);
        }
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
        self.prepare_input(input, rates, time, None, auto_drink, |_,_,_|Ok(()))?;
        Ok(root)
    }

    /// The live local input path: original foot injuries use the same RNG as
    /// postupdate animation, at updateMovementRates before scene collision.
    pub fn begin_tick_with_rng_and_auto_drink(&mut self,input:LocalPlayerInput,rates:&MovementRateInputs,time:PlayerFrameTime,
        rand:&mut RandAbstract<Random>,auto_drink:impl FnOnce(&mut LocalPlayer)->Result<(),String>)->Result<Vector2,String>{
        self.validate_input(&input,rates)?;
        let root=self.begin_frame(time)?;
        self.prepare_input(input,rates,time,Some(rand),auto_drink, |_,_,_|Ok(()))?;
        Ok(root)
    }

    /// Live local movement with the scene's actual ordered character
    /// separation at IsoPlayer.updateInternal2's separate() call site.
    /// The callback returns the corrected root and only admitted overlaps.
    /// No callback during ignoreMovement or pending portal actions.
    /// The returned root already includes separation; do not separate again.
    pub fn begin_tick_with_contacts(&mut self,input:LocalPlayerInput,rates:&MovementRateInputs,time:PlayerFrameTime,
        rand:&mut RandAbstract<Random>,auto_drink:impl FnOnce(&mut LocalPlayer)->Result<(),String>,
        separate:impl FnOnce(&LocalPlayer,Vector2)->Result<(Vector2,Vec<CharacterContact>),String>,
    )->Result<(Vector2,Vec<CharacterBump>),String>{
        self.validate_input(&input,rates)?;
        let mut root=self.begin_frame(time)?;
        let mut bumps=Vec::new();
        self.prepare_input(input,rates,time,Some(rand),auto_drink,|player,state,rand|{
            let (corrected,contacts)=separate(player,root)?;
            if !corrected.x.is_finite()||!corrected.y.is_finite(){return Err("non-finite separated root".into());}
            root=corrected;
            player.next_x=player.base.moving.x+root.x;
            player.next_y=player.base.moving.y+root.y;
            let rand=rand.ok_or("separate requires explicit RNG")?;
            for mut contact in contacts {
                // Subsequent contacts of the same separate() call observe
                // the lastBump timestamp assigned by an earlier contact.
                contact.recent_bump|=!bumps.is_empty();
                if let Some(bump)=Self::apply_character_contact_at_stage(state,player,contact,rand)?{
                    bumps.push(bump);
                }
            }
            Ok(())
        })?;
        Ok((root,bumps))
    }

    /// Postupdate after the scene has resolved collision. in_room is getRoom()!=null on
    /// the *resolved* square, not the pre-move terrain or a negated outside flag.
    pub fn finish_tick(&mut self, time: PlayerFrameTime, in_room: bool, rand: &mut RandAbstract<Random>) -> Result<(), String> {
        let severity=self.sandbox.get_int("InjurySeverity").ok_or("missing InjurySeverity sandbox option")?;
        self.finish_tick_with_fall_effect(time,in_room,rand,|p,r|super::player_collision::fallen_on_knees(p,r,severity))
    }

    /// BumpedState.exit calls fallenOnKnees synchronously before clearing the
    /// reaction and entering getup. The live body's owner supplies the actual
    /// injury/visual implementation and uses the shared original RNG.
    pub fn finish_tick_with_fall_effect(&mut self,time:PlayerFrameTime,in_room:bool,
        rand:&mut RandAbstract<Random>,mut fallen_on_knees:impl FnMut(&mut LocalPlayer,&mut RandAbstract<Random>)->Result<(),String>)->Result<(),String>{
        if self.frame_time != Some(time) || !self.input_prepared {
            return Err("player finish_tick requires the matching prepared frame".into());
        }
        if self.player.current_square.is_none() { return Err("player postupdate has no resolved square".into()); }
        self.state.indoors = in_room;
        let severity=self.sandbox.get_int("InjurySeverity").ok_or("missing InjurySeverity sandbox option")?;
        if let Some(w)=self.state.window.as_mut() {
            if w.kind==AiState::ClimbWindow && w.span.event_reported && !w.scratch_rolled {
                w.scratch_rolled=true;
                w.scratch_pending=climb_window_scratches(w.glass_remaining,|bound|rand.next(bound));
            }
            if self.state.ai==AiState::ClimbWindow && w.span.started && w.scratch_pending {
                w.scratch_pending=false;
                let fast=self.player.has_trait("FastHealer");
                let slow=self.player.has_trait("SlowHealer");
                self.player.body_damage.set_scratched_window(rand,fast,slow,severity)?;
            }
            if let Some(aux)=w.aux {
                if w.action_started && !w.aux_sound_started {
                    w.aux_sound_started=true;
                    if matches!(aux,AdjacentAction::Window(WindowAuxAction::AddSheet|WindowAuxAction::RemoveSheet|WindowAuxAction::Unbarricade{..})) {
                        // Lua starts these through IsoGameCharacter.playSound / DummyCharacterSoundEmitter.
                        let _=rand.next(i32::MAX);
                    }
                }
                if !w.operating {
                    match aux {
                        AdjacentAction::Window(action)=>{
                            if matches!(action,WindowAuxAction::Unbarricade{..}) {let _=rand.next(i32::MAX);}
                            self.state.window_mutation=Some((w.span.start,w.span.end,action.mutation()));
                        }
                        AdjacentAction::PickupFloorGlass=>{
                            self.state.floor_glass_pickup=Some((w.span.start,w.span.end));
                        }
                    }
                    self.state.window=None;
                }
            }
        }
        if let Err(error) = self.post_update_animation(time.animation_delta, rand,&mut fallen_on_knees) {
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
        if self.state.fence.is_some() || self.state.window.is_some() {
            return Err("portal action requires begin_tick before scene collision".into());
        }
        if self.frame_time != Some(time) || self.input_prepared {
            return Err("player finish_frame requires the matching begin_frame".into());
        }
        self.prepare_input(input, rates, time, Some(rand), |_| Ok(()), |_,_,_|Ok(()))?;
        self.finish_tick(time, rates.in_room, rand)
    }

    /// IsoGameCharacter.postUpdateAnimating, the visual AnimationPlayer.Update branch.
    fn post_update_animation(&mut self, dt: f32, rand: &mut RandAbstract<Random>,
        fallen_on_knees:&mut impl FnMut(&mut LocalPlayer,&mut RandAbstract<Random>)->Result<(),String>) -> Result<(), String> {
        let mut ctx = std::mem::take(&mut self.player.action_context);
        let result = self.post_update_animation_inner(dt, rand, &mut ctx,fallen_on_knees);
        self.player.action_context = ctx;
        result
    }

    fn post_update_animation_inner(
        &mut self, dt: f32, rand: &mut RandAbstract<Random>, ctx: &mut ActionContext,
        fallen_on_knees:&mut impl FnMut(&mut LocalPlayer,&mut RandAbstract<Random>)->Result<(),String>,
    ) -> Result<(), String> {
        let dir = self.player.base.forward_direction;
        // IsoPlayer.allowsTwist and getShoulderTwistWeight: aim takes
        // precedence over sneak; even stationary aiming allows twist.
        self.animation_player.set_target_direction(dir.x, dir.y);
        let twisting = pz_math::rad_to_deg(self.animation_player.target_twist_angle).abs() > 1.0;
        let shoulder_weight = if self.player.aiming { 1.0 } else if self.player.sneaking { 0.6 } else { 0.75 };
        self.animation_player.update_forward_direction(dir, self.player.aiming || (twisting && !self.player.sneaking), shoulder_weight);
        self.state.update_turning(&self.player, &self.animation_player, ctx);
        if ctx.update(&View { player: &self.player, state: &self.state }) {
            let root = ctx.get_current_state_name();
            let children = ctx.get_child_state_names();
            let ai = ai_state_for(&root)?;
            if ai == AiState::ClimbFence && !self.state.fence.is_some_and(|f| f.event_reported) {
                return Err("climbFence entered without a validated low-fence request".into());
            }
            if ai.is_window()&&!self.state.window.is_some_and(|w|w.kind==ai&&w.span.event_reported) {
                return Err("window state entered without validated request".into());
            }
            if ai==AiState::Bumped&&self.state.bump_side.is_none(){return Err("bumped entered without character/obstacle contact".into());}
            if ai==AiState::CollideWall&&!self.state.collide_wall{return Err("collide entered without validated wall contact".into());}
            if ai==AiState::GetUp&&!matches!(self.state.ai,AiState::Bumped|AiState::CollideWall|AiState::GetUp){
                return Err(not_ported("getup outside collision reaction"));
            }
            // IsoPlayer.initializeStates registers no AI state for these turning child states;
            // the original StateMachine receives null child slots. The AnimLayer itself owns
            // their timing/masks/deferred rotation. aim-strafe maps to the
            // root Strafe singleton and does not enter a second AI state.
            if children.iter().any(|s| !matches!(s.to_ascii_lowercase().as_str(),
                "turning" | "turning180" | "turningidle180" | "turningmovement180" | "turningaim180" | "aim-strafe" | "actions")) {
                return Err(not_ported(&format!("player animation sublayers {children:?}")));
            }
            self.state.previous_state = ctx.peek_previous_state_name();
            // StateMachineComponent.actionStateChanged updates the animator before entering the AI state.
            self.animator.set_state_names(&root, &children)?;
            let old=self.state.ai;
            if old==AiState::Bumped&&ai!=old&&self.state.bump_fall{
                fallen_on_knees(&mut self.player,rand)?;
            }
            self.state.change_ai(&mut self.player, ai);
            if old!=ai {
                match ai {
                    AiState::Bumped=>{
                        // BumpedState.enter: lock the target to the body angle
                        // and restore facing via setDirectionAngle(getAnimAngle()).
                        let angle=self.animation_player.angle;
                        self.animation_player.target_angle=angle;
                        let degrees=(180.0f32/std::f32::consts::PI)*angle;
                        let radians=(std::f64::consts::PI/180.0) as f32*degrees;
                        self.player.base.set_forward_direction(
                            f64::from(radians).cos() as f32,f64::from(radians).sin() as f32)?;
                        if self.state.bump_fall{let _=rand.next_long(i64::MAX);}
                    }
                    AiState::CollideWall=>{
                        if let Some(dir)=self.state.wall_contact.enter_direction(){
                            self.player.base.set_forward_iso_direction(dir)?;
                        }
                    }
                    AiState::GetUp=>{let _=rand.next_long(i64::MAX);}
                    _=>{}
                }
            }
        }
        {
            let mut owner = Owner { player: &mut self.player, state: &mut self.state, ctx,
                injury_severity: self.sandbox.get_int("InjurySeverity").ok_or("missing InjurySeverity sandbox option")? };
            let mut env = Env { owner: &mut owner, rand };
            self.animator.update(dt, &mut env)?;
        }
        for event in ["ActiveAnimFinished", "ActiveAnimFinishing", "ActiveAnimLooped"] {
            ctx.clear_event(event);
        }
        // applyDeltas: default moveDelta=1, no timed actions, local base AI states do not override deltas.
        let mut turn = if self.player.is_sprinting() { 0.75 } else if self.player.is_running() { 0.8 }
            else { self.player.base.turn_delta_normal };
        if (self.state.fence.is_some() && self.state.ai != AiState::ClimbFence)
            || self.state.window.is_some_and(|w|w.kind==AiState::ClimbWindow&&self.state.ai!=AiState::ClimbWindow)
            || (self.state.ai==AiState::ClimbWindow&&self.state.turning) {
            // ISClimbOverFence:getDeltaModifiers while waiting to start.
            turn = turn.max(2.0);
        }
        let twist = turn * 1.8;
        if !self.state.turning { turn = 0.0; }
        let movement_turn = 0.5;
        self.animation_player.angle_step_delta = movement_turn * turn;
        self.animation_player.angle_twist_delta = movement_turn * twist;
        self.animation_player.max_twist_angle = (std::f64::consts::PI / 180.0) as f32 * self.state.max_twist;
        let twisting = pz_math::rad_to_deg(self.animation_player.target_twist_angle).abs() > 1.0;
        let shoulder_weight = if self.player.aiming { 1.0 } else if self.player.sneaking { 0.6 } else { 0.75 };
        self.animation_player.update_forward_direction(self.player.base.forward_direction, self.player.aiming || (twisting && !self.player.sneaking), shoulder_weight);
        {
            let mut owner = Owner { player: &mut self.player, state: &mut self.state, ctx,
                injury_severity: self.sandbox.get_int("InjurySeverity").ok_or("missing InjurySeverity sandbox option")? };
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
    /// Caller has already validated an actual low hoppable object and both
    /// resident, unobstructed same-level floor squares. Only ordinary
    /// stationary, unarmed, non-sneaking initiation is currently supported.
    pub fn request_low_fence_climb(&mut self, start: Square, end: Square) -> Result<(), String> {
        self.validate_stationary_adjacent_action(start)?;
        self.state.fence = Some(LowFenceClimb::new(start, end)?);
        Ok(())
    }

    fn validate_stationary_adjacent_action(&self,start:Square)->Result<(),String>{
        if self.frame_time.is_some() || self.state.fence.is_some() || self.state.window.is_some() || self.state.ai != AiState::Idle
            || self.player.current_square != Some(start) || self.player.player_moving
            || self.player.aiming || self.player.sneaking || self.player.is_running() || self.player.is_sprinting()
            || self.player.force_aim || self.player.force_run || self.player.force_sprint
            || self.player.ignore_movement || self.player.block_movement || self.player.has_path
            || self.player.on_floor || self.player.falling || self.player.asleep || self.player.is_dead()
            || self.player.in_vehicle || self.player.grappling || self.player.timed_action_active
        {
            return Err(not_ported("low fence requires a stationary ordinary standing local player"));
        }
        Ok(())
    }

    /// Only the exact two-square state-owned collision span, never global noclip.
    pub fn collision_ignore_span(&self) -> Option<(Square, Square)> {
        if self.state.ai==AiState::ClimbWindow { return self.state.window.map(|w|(w.span.start,w.span.end)); }
        if self.state.ai != AiState::ClimbFence { return None; }
        self.state.fence.map(|f| (f.start, f.end))
    }

    pub fn fence_climb_pending_or_active(&self) -> bool { self.state.fence.is_some() }

    /// IsoMovingObject.checkHitWall, after the actual axis collision resolution
    /// and before the action-context/animation stage. Scene supplies original
    /// current square wall mask, collided door identity and auto-vault result.
    pub fn apply_wall_contact(&mut self,contact:WallContact)->Result<bool,String>{
        if self.frame_time.is_none()||!self.input_prepared {
            return Err("wall contact outside prepared movement frame".into());
        }
        self.state.wall_contact=contact;
        if !contact.any(){
            if self.state.ai!=AiState::CollideWall{self.state.collide_wall=false;}
            return Ok(false);
        }
        if self.state.collide_wall||!self.player.is_sprinting()
            || !contact.valid(self.player.base.forward_iso_direction()) {return Ok(false);}
        if self.state.ai.is_collision_reaction()||self.state.ai.is_window()||self.state.fence.is_some()
            ||self.state.window.is_some(){return Err(not_ported("sprint wall impact concurrent with active reaction/traversal"));}
        self.state.collide_wall=true;
        self.state.last_collide_time=70.0;
        self.player.action_context.report_event("collideWithWall");
        Ok(true)
    }

    /// IsoMovingObject.separate's ordinary local unarmed character bump.
    /// Actual contact and relative facing are scene-owned. The returned
    /// target-side reaction must be applied to that actor, not synthesized
    /// from merely being near a zombie.
    pub fn apply_character_contact(&mut self,facts:CharacterContact,rand:&mut RandAbstract<Random>)
        ->Result<Option<CharacterBump>,String>{
        if self.frame_time.is_none()||!self.input_prepared{
            return Err("character contact outside prepared movement frame".into());
        }
        Self::apply_character_contact_at_stage(&mut self.state,&mut self.player,facts,rand)
    }

    fn apply_character_contact_at_stage(state:&mut AnimState,player:&mut LocalPlayer,
        facts:CharacterContact,rand:&mut RandAbstract<Random>)->Result<Option<CharacterBump>,String>{
        if !facts.x.is_finite()||!facts.y.is_finite(){return Err("non-finite character contact".into());}
        if facts.reanimated_grapple_only||player.walk_speed<=0.2
            ||player.running_time<=0.5||state.bumped_character==Some(facts.id){return Ok(None);}
        if state.ai.is_window()||state.window.is_some()||state.fence.is_some()
            ||matches!(state.ai,AiState::CollideWall|AiState::GetUp){
            return Err(not_ported("character bump concurrent with active traversal or other collision reaction"));
        }
        let was_bumped=!player.on_floor
            &&(state.bumped_character.is_some()||facts.recent_bump||player.is_sprinting())
            &&!facts.npc_player;
        let mut fall=false;
        if was_bumped {
            state.bump_count+=1;
            let p=&*player;
            let chance=bump_fall_bound(BumpChance{
                count:state.bump_count,fitness:p.perk_level("Fitness"),strength:p.perk_level("Strength"),
                drunk:p.moodles.get_moodle_level(MoodleType::Drunk),clumsy:p.has_trait("Clumsy"),
                graceful:p.has_trait("Graceful"),very_underweight:p.has_trait("Very Underweight"),
                underweight:p.has_trait("Underweight"),obese:p.has_trait("Obese"),overweight:p.has_trait("Overweight"),
                torso_pain:p.body_damage.body_parts[7].get_additional_pain(true),
            });
            // Java evaluates Rand.Next before the unconditional sprint fall.
            fall=rand.next(chance)==0||p.is_sprinting();
            if fall {state.bump_done=false;state.bump_fall=true;}
        }else{state.bump_count=0;}
        state.bumped_character=Some(facts.id);
        let side=bump_side(player.base.forward_iso_direction(),player.base.moving.x-facts.x,player.base.moving.y-facts.y);
        if state.bump_side.is_none(){state.bump_staggered=true;}
        state.bump_side=Some(side);
        if was_bumped {player.action_context.report_event("wasBumped");}
        Ok(Some(CharacterBump{target_id:facts.id,player_side:side,
            target_side:if facts.from_behind{side.opposite()}else{side},
            target_hit_from_behind:facts.from_behind,report_was_bumped:was_bumped,fall}))
    }

    /// IsoPlayer.updateInternal2 tree/collapsed-fence sprint trip. Caller
    /// invokes this only after the real original sprint downgrade predicate.
    /// There is no random chance in this branch.
    pub fn request_tree_trip(&mut self)->Result<(),String>{
        if self.frame_time.is_none(){return Err("tree trip outside movement frame".into());}
        if self.state.ai.is_collision_reaction()||self.state.ai.is_window()
            ||self.state.window.is_some()||self.state.fence.is_some(){
            return Err(not_ported("tree trip concurrent with active reaction/traversal"));
        }
        self.player.force_sprint=false;
        if self.state.bump_side.is_none(){self.state.bump_staggered=true;}
        self.state.bump_side=Some(BumpSide::Left);
        self.state.bump_done=false;
        self.state.bump_fall=true;
        self.player.action_context.report_event("wasBumped");
        Ok(())
    }
    /// Request the original adjacent window timed action, with scene-owned
    /// object validation (unlocked, unbarricaded, no occupants/alarm branch).
    pub fn request_window_toggle(&mut self,start:Square,end:Square,open:bool)->Result<(),String>{
        self.request_window_toggle_with_lock(start,end,open,false,false,false)
    }
    /// OpenWindowState uses the current square's exterior flag (not the absence of a room).
    /// The scene supplies the selected object's lock flags and excludes other unsafe branches.
    pub fn request_window_toggle_with_lock(&mut self,start:Square,end:Square,open:bool,
        locked:bool,permanent:bool,exterior:bool)->Result<(),String>{
        if !open && permanent {
            return Err(not_ported("permanently locked open window close"));
        }
        self.request_window_action(start,end,if open {AiState::OpenWindow}else{AiState::CloseWindow})?;
        let w=self.state.window.as_mut().ok_or("missing requested window")?;
        w.locked=locked;
        w.permanent=permanent;
        w.exterior=exterior;
        Ok(())
    }
    /// Scene must validate an open, intact, safe same-level window, no
    /// occupants, glass, obstacles, ropes or heavy equipped items.
    pub fn request_open_window_climb(&mut self,start:Square,end:Square)->Result<(),String>{
        self.request_window_climb_with_glass(start,end,false)
    }
    pub fn request_window_climb_with_glass(&mut self,start:Square,end:Square,glass_remaining:bool)->Result<(),String>{
        self.request_window_action(start,end,AiState::ClimbWindow)?;
        self.state.window.as_mut().ok_or("missing requested window")?.glass_remaining=glass_remaining;
        Ok(())
    }
    pub fn request_window_smash(&mut self,start:Square,end:Square)->Result<(),String>{
        self.request_window_smash_with_floor_glass(start,end,false)
    }
    pub fn request_window_smash_with_floor_glass(&mut self,start:Square,end:Square,spawn_floor_glass:bool)->Result<(),String>{
        self.request_window_action(start,end,AiState::SmashWindow)?;
        self.state.window.as_mut().ok_or("missing requested window")?.spawn_floor_glass=spawn_floor_glass;
        Ok(())
    }
    pub fn request_window_remove_glass(&mut self,start:Square,end:Square)->Result<(),String>{
        self.request_window_aux(start,end,WindowAuxAction::RemoveGlass)
    }
    pub fn request_window_aux(&mut self,start:Square,end:Square,action:WindowAuxAction)->Result<(),String>{
        self.request_window_action(start,end,AiState::WindowAux)?;
        let w=self.state.window.as_mut().ok_or("missing requested window")?;
        w.aux=Some(AdjacentAction::Window(action));
        w.aux_duration=action.duration(self.player.perk_level("Woodwork"),self.player.has_trait("Handy"));
        Ok(())
    }
    /// Original ISPickupBrokenGlass, bounded to a stationary same-square
    /// or cardinal adjacent floor object validated as reachable by the caller.
    /// This action never owns a collision traversal span.
    pub fn request_floor_glass_pickup(&mut self,start:Square,end:Square)->Result<(),String>{
        if start==end {
            if self.state.window_mutation.is_some()||self.state.floor_glass_pickup.is_some(){
                return Err("previous adjacent action mutation not consumed".into());
            }
            self.validate_stationary_adjacent_action(start)?;
            // The common timed-action storage retains the two square
            // identities, but never uses this as traversal geometry.
            let span=LowFenceClimb{start,end,dir:self.player.base.forward_iso_direction(),
                event_reported:false,started:false,finished:false,voice_played:false};
            self.state.window=Some(WindowAction::with_span(span,AiState::WindowAux));
        } else {
            self.request_window_action(start,end,AiState::WindowAux)?;
        }
        let w=self.state.window.as_mut().ok_or("missing floor glass pickup action")?;
        w.aux=Some(AdjacentAction::PickupFloorGlass);
        w.aux_duration=100.0;
        Ok(())
    }

    /// Complete only after the timed action; the scene/inventory owner
    /// validates the debris object and creates the actual moveable item.
    pub fn take_floor_glass_pickup(&mut self)->Option<(Square,Square)>{
        self.state.floor_glass_pickup.take()
    }
    fn request_window_action(&mut self,start:Square,end:Square,kind:AiState)->Result<(),String>{
        if self.state.window_mutation.is_some()||self.state.floor_glass_pickup.is_some(){return Err("previous adjacent action mutation not consumed".into());}
        if kind==AiState::ClimbWindow && self.player.stats.get(CharacterStat::Intoxication)>0.0 {
            return Err(not_ported("intoxicated window traversal"));
        }
        // Same stationary admission as the bounded fence path, without
        // installing a fence or changing its state machine.
        self.request_low_fence_climb(start,end)?;
        self.state.fence=None;
        self.state.window=Some(WindowAction::new(start,end,kind)?);
        Ok(())
    }
    pub fn window_action_pending_or_active(&self)->bool{self.state.window.is_some()}
    /// Scene consumes exactly once after the actual success or lock-break animation event.
    pub fn take_window_mutation(&mut self)->Option<(Square,Square,WindowMutation)>{self.state.window_mutation.take()}
    /// Cancels opening/closing or a pending traversal; active traversal
    /// requires a valid scene span and cannot be safely cancelled midair.
    pub fn cancel_window_action(&mut self){
        if self.state.ai==AiState::ClimbWindow{return;}
        if self.state.ai.is_window(){if let Some(w)=self.state.window.as_mut(){w.operating=false;}}
        else if self.state.window.is_some_and(|w|!w.span.event_reported || w.aux.is_some()) {self.state.window=None;}
    }

    /// Absolute current and next XY after state execute. Do not add the
    /// previous root delta again when this correction is present.
    pub fn climb_movement_correction(&self) -> Option<([f32;2],[f32;2])> { self.climb_correction }
    /// Actual selected LiveAnimNode.getAnimName values in the root layer.
    /// Excludes inactive nodes retained only for transition blend-out.
    pub fn active_root_animations(&self) -> Vec<String> {
        self.animator.root_layer().get_live_anim_nodes().iter()
            .filter(|node| node.is_active())
            .map(|node| self.animator.node_anim_name(node))
            .collect()
    }
    /// Original timed-action animations are a child layer of the idle graph.
    pub fn active_window_aux_animations(&self) -> Vec<String> {
        self.animator.sub_layer_ids().into_iter()
            .filter(|&id|self.animator.state_name_of_layer(id).is_some_and(|s|s.eq_ignore_ascii_case("actions")))
            .filter_map(|id|self.animator.layer(id))
            .flat_map(|layer|layer.get_live_anim_nodes().iter())
            .filter(|node|node.is_active())
            .map(|node|self.animator.node_anim_name(node))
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

    #[test]
    fn window_climb_centers_before_started_and_slides_after() {
        let mut p=test_player(&mut RandAbstract::new(Random::new(42)));
        let mut w=WindowAction::new((10,20,0),(10,19,0),AiState::ClimbWindow).unwrap();
        p.set_resolved_position(10.8,20.4,0.0,Some(w.span.start));
        p.next_x=10.9; p.next_y=20.3;
        let (current,next)=w.execute_climb(&mut p,1.0).unwrap();
        assert!((current[0]-10.75).abs()<0.00001);
        assert_eq!(next,[current[0],20.3]);
        w.span.started=true;
        let (current,next)=w.execute_climb(&mut p,1.0).unwrap();
        assert!((current[1]-20.35).abs()<0.00001);
        assert_eq!(current,next);
    }

    #[test]
    #[ignore = "requires original game assets (PZ_ROOT)"]
    fn real_player_asset_window_actions() {
        let root=std::env::var_os("PZ_ROOT").expect("PZ_ROOT");
        let fs=ZomboidFileSystem::init(std::path::Path::new(&root)).unwrap();
        let assets=PlayerLocomotionAssets::load(&fs).unwrap();
        let time=PlayerFrameTime {multiplier:1.6,thirty_fps_multiplier:1.0,
            real_seconds:1.0/30.0,animation_delta:1.0/30.0,delta_minutes_per_day:1.0};
        let rates=MovementRateInputs::default();
        let mut rand=RandAbstract::new(Random::new(42));
        let mut p=test_player(&mut rand);
        let start=(10,20,0); let end=(10,19,0);
        p.set_resolved_position(10.5,20.5,0.0,Some(start));
        p.base.set_forward_direction(0.0,-1.0).unwrap();
        let mut c=PlayerController::new(p,&assets).unwrap();
        let step=|c:&mut PlayerController,input:LocalPlayerInput,rand:&mut RandAbstract<Random>|{
            let delta=c.begin_tick(input,&rates,time).unwrap();
            let p=&c.player.base.moving;
            let (x,y)=if let Some((_,n))=c.climb_movement_correction(){(n[0],n[1])}else{(p.x+delta.x,p.y+delta.y)};
            c.player.set_resolved_position(x,y,0.0,Some((x.floor() as i32,y.floor() as i32,0)));
            c.finish_tick(time,false,rand).unwrap();
        };
        step(&mut c,LocalPlayerInput::default(),&mut rand);
        for (open,start_clip,success_clip) in [
            (true,"Bob_WindowStruggle_Start","Bob_WindowStruggleSuccess"),
            (false,"Bob_WindowCloseStart","Bob_WindowCloseSuccess"),
        ] {
            c.request_window_toggle(start,end,open).unwrap();
            let mut seen_start=false;let mut seen_success=false;let mut mutations=0;
            for _ in 0..300 {
                step(&mut c,LocalPlayerInput::default(),&mut rand);
                assert_eq!(c.collision_ignore_span(),None);
                let active=c.active_root_animations();
                seen_start|=active.iter().any(|n|n==start_clip);
                seen_success|=active.iter().any(|n|n==success_clip);
                if let Some(mutation)=c.take_window_mutation(){
                    assert!(seen_success);
                    assert_eq!(mutation,(start,end,WindowMutation::Toggle {open})); mutations+=1;
                }
                if !c.window_action_pending_or_active(){break;}
            }
            assert!(seen_start&&seen_success);
            assert_eq!(mutations,1);
            assert!(!c.window_action_pending_or_active());
            assert_eq!(c.action_state().to_ascii_lowercase(),"idle");
            assert!(!c.player.ignore_movement);
        }
        // Cancel before the success event by pressing movement.
        c.request_window_toggle(start,end,true).unwrap();
        for _ in 0..60 {
            step(&mut c,LocalPlayerInput::default(),&mut rand);
            if c.action_state().eq_ignore_ascii_case("openwindow"){break;}
        }
        assert!(c.action_state().eq_ignore_ascii_case("openwindow"));
        step(&mut c,LocalPlayerInput{move_vector:Vector2::new(1.0,0.0),..Default::default()},&mut rand);
        assert!(!c.window_action_pending_or_active());
        assert_eq!(c.take_window_mutation(),None);
        // Caller now supplies a validated already-open portal.
        c.request_open_window_climb(start,end).unwrap();
        let mut seen_start=false;let mut seen_end=false;let mut crossed=false;
        for _ in 0..300 {
            step(&mut c,LocalPlayerInput::default(),&mut rand);
            let active=c.active_root_animations();
            seen_start|=active.iter().any(|n|n=="Bob_ClimbWindowStart");
            seen_end|=active.iter().any(|n|n=="Bob_ClimbWindowEnd");
            crossed|=c.player.current_square==Some(end);
            if !c.window_action_pending_or_active(){break;}
        }
        assert!(seen_start&&seen_end&&crossed);
        assert!(!c.window_action_pending_or_active());
        assert_eq!(c.collision_ignore_span(),None);
        assert!(!c.player.ignore_movement);
    }

    #[test]
    #[ignore = "requires original game assets (PZ_ROOT)"]
    fn real_player_asset_locked_window_actions() {
        let root=std::env::var_os("PZ_ROOT").expect("PZ_ROOT");
        let fs=ZomboidFileSystem::init(std::path::Path::new(&root)).unwrap();
        let assets=PlayerLocomotionAssets::load(&fs).unwrap();
        let time=PlayerFrameTime {multiplier:1.6,thirty_fps_multiplier:1.0,
            real_seconds:1.0/30.0,animation_delta:1.0/30.0,delta_minutes_per_day:1.0};
        let rates=MovementRateInputs::default();
        let start=(10,20,0); let end=(10,19,0);
        for (permanent,exterior) in [(false,false),(true,true),(false,true)] {
            let mut rand=RandAbstract::new(Random::new(42));
            let mut p=test_player(&mut rand);
            p.xp.perk_list.retain(|(name,_)| name!="Strength" && name!="Fitness");
            p.xp.perk_list.extend([("Strength".into(),10),("Fitness".into(),5)]);
            p.set_resolved_position(10.5,20.5,0.0,Some(start));
            p.base.set_forward_direction(0.0,-1.0).unwrap();
            let mut c=PlayerController::new(p,&assets).unwrap();
            let step=|c:&mut PlayerController,rand:&mut RandAbstract<Random>|{
                let delta=c.begin_tick(LocalPlayerInput::default(),&rates,time).unwrap();
                let p=&c.player.base.moving;
                let (x,y)=(p.x+delta.x,p.y+delta.y);
                c.player.set_resolved_position(x,y,0.0,Some((x.floor() as i32,y.floor() as i32,0)));
                c.finish_tick(time,false,rand).unwrap();
            };
            step(&mut c,&mut rand);
            c.request_window_toggle_with_lock(start,end,true,true,permanent,exterior).unwrap();
            let mut seen_struggle=false;
            let mut seen_fail=false;
            let mut seen_success=false;
            let mut exertions=0;
            let mut mutation=None;
            for _ in 0..1200 {
                let before=c.player.stats.get(CharacterStat::Endurance);
                let was_opening=c.state.ai==AiState::OpenWindow;
                step(&mut c,&mut rand);
                let after=c.player.stats.get(CharacterStat::Endurance);
                if was_opening && after<before {
                    assert_eq!(after,before-0.006);
                    exertions+=1;
                }
                assert_eq!(c.collision_ignore_span(),None);
                let active=c.active_root_animations();
                seen_struggle|=active.iter().any(|n|n=="Bob_WindowStruggleLoop");
                seen_fail|=active.iter().any(|n|n=="Bob_WindowStruggle_Fail");
                seen_success|=active.iter().any(|n|n=="Bob_WindowStruggleSuccess");
                if let Some((a,b,event))=c.take_window_mutation(){
                    assert_eq!((a,b),(start,end));
                    assert!(mutation.replace(event).is_none(),"duplicate mutation");
                }
                if !c.window_action_pending_or_active(){break;}
            }
            assert!(!c.window_action_pending_or_active(),"locked window never finished");
            assert!(!c.player.ignore_movement);
            if permanent {
                assert!(seen_struggle&&seen_fail);
                assert!(!seen_success);
                assert_eq!(exertions,1);
                assert_eq!(mutation,None);
            } else if exterior {
                assert!(seen_struggle && exertions>=1);
                match mutation {
                    Some(WindowMutation::Toggle {open:true}) => assert!(seen_success),
                    Some(WindowMutation::BreakLock) => assert!(!seen_success),
                    _ => panic!("locked exterior attempt never changed the object"),
                }
            } else {
                assert!(seen_success && !seen_struggle && !seen_fail);
                assert_eq!(exertions,0);
                assert_eq!(mutation,Some(WindowMutation::Toggle {open:true}));
            }
        }
    }

    #[test]
    #[ignore = "requires original game assets (PZ_ROOT)"]
    fn real_player_asset_smash_and_aux_window_actions() {
        let root=std::env::var_os("PZ_ROOT").expect("PZ_ROOT");
        let fs=ZomboidFileSystem::init(std::path::Path::new(&root)).unwrap();
        let assets=PlayerLocomotionAssets::load(&fs).unwrap();
        let time=PlayerFrameTime {multiplier:1.6,thirty_fps_multiplier:1.0,
            real_seconds:1.0/30.0,animation_delta:1.0/30.0,delta_minutes_per_day:1.0};
        let rates=MovementRateInputs::default();
        let start=(10,20,0); let end=(10,19,0);
        let mut rand=RandAbstract::new(Random::new(42));
        let mut p=test_player(&mut rand);
        p.set_resolved_position(10.5,20.5,0.0,Some(start));
        p.base.set_forward_direction(0.0,-1.0).unwrap();
        let mut c=PlayerController::new(p,&assets).unwrap();
        let step=|c:&mut PlayerController,input:LocalPlayerInput,rand:&mut RandAbstract<Random>|{
            let delta=c.begin_tick(input,&rates,time).unwrap();
            let p=&c.player.base.moving;
            let (x,y)=if let Some((_,n))=c.climb_movement_correction(){(n[0],n[1])}else{(p.x+delta.x,p.y+delta.y)};
            c.player.set_resolved_position(x,y,0.0,Some((x.floor() as i32,y.floor() as i32,0)));
            c.finish_tick(time,false,rand).unwrap();
        };
        step(&mut c,LocalPlayerInput::default(),&mut rand);
        c.request_window_smash_with_floor_glass(start,end,true).unwrap();
        let mut saw_smash=false;
        let mut mutations=0;
        for _ in 0..300 {
            step(&mut c,LocalPlayerInput::default(),&mut rand);
            saw_smash|=c.active_root_animations().iter().any(|n|n=="Bob_WindowSmash");
            assert_eq!(c.collision_ignore_span(),None);
            if let Some((a,b,event))=c.take_window_mutation(){
                assert!(saw_smash);
                assert_eq!((a,b),(start,end));
                assert!(matches!(event,WindowMutation::Smash{floor_glass:Some(0..=3)}));
                assert_eq!(c.player.body_damage.body_parts.iter().filter(|p|p.health<100.0).count(),1);
                mutations+=1;
            }
            if !c.window_action_pending_or_active(){break;}
        }
        assert!(saw_smash);
        assert_eq!(mutations,1);
        assert!(!c.window_action_pending_or_active());
        assert!(!c.player.ignore_movement);
        for (action,clip) in [
            (WindowAuxAction::RemoveGlass,"Bob_IdleLooting_Mid"),
            (WindowAuxAction::AddSheet,"Bob_IdleLooting_High"),
            (WindowAuxAction::RemoveSheet,"Bob_IdleLooting_High"),
            (WindowAuxAction::Barricade{plank_health:1000},"Bob_IdleHammering"),
            (WindowAuxAction::Unbarricade{crowbar:true,high:false},"Bob_IdleLeverOpenMid"),
            (WindowAuxAction::Unbarricade{crowbar:true,high:true},"Bob_IdleLeverOpenHigh"),
            (WindowAuxAction::Unbarricade{crowbar:false,high:false},"Bob_IdleLooting_High"),
        ] {
            c.request_window_aux(start,end,action).unwrap();
            let mut saw_clip=false;
            let mut complete=0;
            for _ in 0..350 {
                step(&mut c,LocalPlayerInput::default(),&mut rand);
                saw_clip|=c.active_window_aux_animations().iter().any(|n|n==clip);
                if let Some((a,b,mutation))=c.take_window_mutation(){
                    assert_eq!((a,b),(start,end));
                    assert_eq!(mutation,action.mutation());
                    complete+=1;
                }
                if !c.window_action_pending_or_active(){break;}
            }
            assert!(saw_clip,"missing original auxiliary clip {clip}");
            assert_eq!(complete,1);
            assert!(!c.window_action_pending_or_active());
        }
        c.request_window_remove_glass(start,end).unwrap();
        for _ in 0..10 {step(&mut c,LocalPlayerInput::default(),&mut rand);}
        assert!(c.window_action_pending_or_active());
        c.cancel_window_action();
        step(&mut c,LocalPlayerInput::default(),&mut rand);
        assert_eq!(c.take_window_mutation(),None);
        assert!(!c.window_action_pending_or_active());

        // Recreate the clean actor for each traversal. The dirty branch's
        // first decision is an explicit seeded Rand.Next(2)==0.
        for glass in [false,true] {
            let mut rand=RandAbstract::new(Random::new(42));
            let mut p=test_player(&mut rand);
            p.set_resolved_position(10.5,20.5,0.0,Some(start));
            p.base.set_forward_direction(0.0,-1.0).unwrap();
            let mut c=PlayerController::new(p,&assets).unwrap();
            step(&mut c,LocalPlayerInput::default(),&mut rand);
            let seed=(0..10000).find(|&s|RandAbstract::new(Random::new(s)).next(2)==0).expect("scratch seed");
            rand=RandAbstract::new(Random::new(seed));
            c.request_window_climb_with_glass(start,end,glass).unwrap();
            let mut saw_started=false;
            let mut crossed=false;
            for _ in 0..300 {
                step(&mut c,LocalPlayerInput::default(),&mut rand);
                saw_started|=c.state.window.is_some_and(|w|w.span.started);
                let damaged=c.player.body_damage.body_parts.iter().any(|p|p.health<100.0);
                if !saw_started {assert!(!damaged);}
                crossed|=c.player.current_square==Some(end);
                if !c.window_action_pending_or_active(){break;}
            }
            assert!(crossed&&saw_started);
            assert_eq!(c.player.body_damage.body_parts.iter().any(|p|p.health<100.0),glass);
        }
    }

    #[test]
    fn floor_glass_same_square_facing() {
        let mut p=test_player(&mut RandAbstract::new(Random::new(42)));
        let square=(10,20,0);
        p.set_resolved_position(10.5,20.5,0.0,Some(square));
        p.base.set_forward_iso_direction(IsoDirections::N).unwrap();
        face_floor_glass(&mut p,square).unwrap();
        assert_eq!(p.base.forward_iso_direction(),IsoDirections::E);
        assert_eq!(p.base.forward_direction.x,1.0);
        assert_eq!(p.base.forward_direction.y,0.0);
        p.set_resolved_position(10.25,20.0,0.0,Some(square));
        face_floor_glass(&mut p,square).unwrap();
        assert_eq!(p.base.forward_iso_direction(),IsoDirections::SE);
        assert!((p.base.forward_direction.x-0.4472136).abs()<1e-6);
        assert!((p.base.forward_direction.y-0.8944272).abs()<1e-6);
        assert!(LowFenceClimb::new(square,square).is_err());
        assert!(WindowAction::new(square,square,AiState::OpenWindow).is_err());
    }

    #[test]
    #[ignore = "requires original game assets (PZ_ROOT)"]
    fn real_player_asset_same_square_floor_glass_pickup() {
        let root=std::env::var_os("PZ_ROOT").expect("PZ_ROOT");
        let fs=ZomboidFileSystem::init(std::path::Path::new(&root)).unwrap();
        let assets=PlayerLocomotionAssets::load(&fs).unwrap();
        let time=PlayerFrameTime{multiplier:1.6,thirty_fps_multiplier:1.0,
            real_seconds:1.0/30.0,animation_delta:1.0/30.0,delta_minutes_per_day:1.0};
        let rates=MovementRateInputs::default();
        let square=(10,20,0);
        for (x,y) in [(10.5,20.5),(10.25,20.25)] {
            let mut rand=RandAbstract::new(Random::new(42));
            let mut p=test_player(&mut rand);
            p.set_resolved_position(x,y,0.0,Some(square));
            p.base.set_forward_iso_direction(IsoDirections::N).unwrap();
            let mut c=PlayerController::new(p,&assets).unwrap();
            let step=|c:&mut PlayerController,rand:&mut RandAbstract<Random>|{
                let delta=c.begin_tick(LocalPlayerInput::default(),&rates,time).unwrap();
                assert_eq!(c.collision_ignore_span(),None);
                assert_eq!(c.climb_movement_correction(),None);
                let p=&c.player.base.moving;
                let (x,y)=(p.x+delta.x,p.y+delta.y);
                assert_eq!((x.floor() as i32,y.floor() as i32,0),square);
                c.player.set_resolved_position(x,y,0.0,Some(square));
                c.finish_tick(time,false,rand).unwrap();
            };
            step(&mut c,&mut rand);
            assert!(c.request_low_fence_climb(square,square).is_err());
            assert!(c.request_window_toggle(square,square,true).is_err());
            c.request_floor_glass_pickup(square,square).unwrap();
            let mut saw_clip=false;
            let mut completed=0;
            for _ in 0..350 {
                step(&mut c,&mut rand);
                saw_clip|=c.active_window_aux_animations().iter().any(|n|n=="Bob_IdleLooting_Low");
                if let Some(pair)=c.take_floor_glass_pickup(){
                    assert_eq!(pair,(square,square));
                    assert!(saw_clip);
                    completed+=1;
                }
                assert_eq!(c.take_window_mutation(),None);
                if !c.window_action_pending_or_active(){break;}
            }
            assert_eq!(completed,1);
            assert!(saw_clip);
            assert!(!c.window_action_pending_or_active());
            assert_eq!(c.take_floor_glass_pickup(),None);
        }
    }

    #[test]
    fn low_fence_execute_clamps_transverse_and_slides_only_after_start() {
        let mut p = test_player(&mut RandAbstract::new(Random::new(42)));
        let mut f = LowFenceClimb::new((10,20,0),(10,19,0)).unwrap();
        p.set_resolved_position(10.99,20.4,0.0,Some(f.start));
        p.next_x = 11.1;
        p.next_y = 20.3;
        let (current,next) = f.execute(&mut p,1.0).unwrap();
        assert_eq!(current,[10.95,20.4]);
        assert_eq!(next,[10.95,20.3]);
        f.started = true;
        let (current,next) = f.execute(&mut p,1.0).unwrap();
        assert!((current[1]-20.35).abs()<0.00001);
        assert_eq!(current,next);
        p.set_resolved_position(10.5,19.9,0.0,Some(f.end));
        p.next_y = 19.8;
        let (current,next) = f.execute(&mut p,1.0).unwrap();
        assert_eq!(current,[10.5,19.9]);
        assert_eq!(next,[10.5,19.8]);
        assert!(LowFenceClimb::new(f.start,(11,21,0)).is_err());
        assert!(LowFenceClimb::new(f.start,(10,21,1)).is_err());
    }

    /// Real original clips with a two-square clear test scene. The live
    /// scene bridge has independent collision/geometry tests.
    #[test]
    #[ignore = "requires original game assets (PZ_ROOT)"]
    fn real_player_asset_low_fence_climb() {
        let root = std::env::var_os("PZ_ROOT").expect("PZ_ROOT");
        let fs = ZomboidFileSystem::init(std::path::Path::new(&root)).unwrap();
        let assets = PlayerLocomotionAssets::load(&fs).unwrap();
        let time = PlayerFrameTime { multiplier:1.6,thirty_fps_multiplier:1.0,
            real_seconds:1.0/30.0,animation_delta:1.0/30.0,delta_minutes_per_day:1.0 };
        let rates = MovementRateInputs::default();
        for (dx,dy) in [(0,-1),(1,0),(0,1),(-1,0)] {
            let mut rand = RandAbstract::new(Random::new(42));
            let mut p = test_player(&mut rand);
            let start = (10,20,0);
            let end = (start.0+dx,start.1+dy,0);
            p.set_resolved_position(10.5,20.5,0.0,Some(start));
            // Force a real right-angle facing wait before the zero-time action.
            p.base.set_forward_direction(-dy as f32,dx as f32).unwrap();
            let mut c = PlayerController::new(p,&assets).unwrap();
            // As in DesktopPlayer::new, evaluate the initial idle pose before
            // a request can add a turning sublayer on the first animation frame.
            let root = c.begin_tick(LocalPlayerInput::default(),&rates,time).unwrap();
            c.player.set_resolved_position(10.5+root.x,20.5+root.y,0.0,Some(start));
            c.finish_tick(time,false,&mut rand).unwrap();
            assert!(!c.active_root_animations().is_empty());
            c.request_low_fence_climb(start,end).unwrap();
            assert_eq!(c.collision_ignore_span(),None);
            let mut saw_wait = false;
            let mut saw_start = false;
            let mut saw_end = false;
            let mut saw_correction = false;
            let mut reached_end = false;
            for tick in 0..300 {
                let active = c.collision_ignore_span().is_some();
                let input = LocalPlayerInput {
                    // An active state ignores normal locomotion input.
                    move_vector: if active { Vector2::new(1.0,1.0) } else { Vector2::default() },
                    ..Default::default()
                };
                let root = c.begin_tick(input,&rates,time).unwrap();
                let p = &c.player.base.moving;
                let (x,y) = if let Some((_current,next)) = c.climb_movement_correction() {
                    saw_correction = true;
                    assert_eq!(c.collision_ignore_span(),Some((start,end)));
                    (next[0],next[1])
                } else { (p.x+root.x,p.y+root.y) };
                let square = (x.floor() as i32,y.floor() as i32,0);
                c.player.set_resolved_position(x,y,0.0,Some(square));
                reached_end |= square == end;
                c.finish_tick(time,false,&mut rand).unwrap_or_else(|e| panic!("fence {dx},{dy} tick={tick}: {e}"));
                let names = c.active_root_animations();
                saw_start |= names.iter().any(|n| n == "Bob_VaultOver_Start");
                saw_end |= names.iter().any(|n| n == "Bob_VaultOver_End");
                saw_wait |= !saw_start && c.fence_climb_pending_or_active() && c.collision_ignore_span().is_none();
                if !c.fence_climb_pending_or_active() { break; }
            }
            assert!(saw_wait && saw_start && saw_end && saw_correction && reached_end,
                "incomplete fence {dx},{dy}: wait={saw_wait} start={saw_start} end={saw_end} corrected={saw_correction} reached={reached_end}");
            assert!(!c.fence_climb_pending_or_active());
            assert!(!c.player.ignore_movement);
            assert_eq!(c.collision_ignore_span(),None);
            assert_eq!(c.action_state().to_ascii_lowercase(),"idle");
        }
    }

    #[test]
    #[ignore = "requires original game assets (PZ_ROOT)"]
    fn real_player_asset_collision_reactions() {
        let root=std::env::var_os("PZ_ROOT").expect("PZ_ROOT");
        let fs=ZomboidFileSystem::init(std::path::Path::new(&root)).unwrap();
        let assets=PlayerLocomotionAssets::load(&fs).unwrap();
        let time=PlayerFrameTime{multiplier:1.6,thirty_fps_multiplier:1.0,
            real_seconds:1.0/30.0,animation_delta:1.0/30.0,delta_minutes_per_day:1.0};
        let rates=MovementRateInputs::default();
        let sprint=LocalPlayerInput{move_vector:LocalPlayerInput::keyboard_move_vector(
            true,false,true,false,true,true),run_button:true,sprint_button:true,..Default::default()};
        let run=LocalPlayerInput{sprint_button:false,..sprint};
        // Modes: wall, ordinary running bump, tree trip, sprint character
        // fall, and sprint character fall on a bush square (ordering).
        for mode in 0..5 {
            let mut rand=RandAbstract::new(Random::new(42));
            let mut p=test_player(&mut rand);
            p.set_resolved_position(10.5,20.5,0.0,Some((10,20,0)));
            p.base.set_forward_iso_direction(IsoDirections::W).unwrap();
            let mut c=PlayerController::new(p,&assets).unwrap();
            let gait=if mode==1{run}else{sprint};
            let advance=|c:&mut PlayerController,delta:Vector2,rand:&mut RandAbstract<Random>|{
                let p=&c.player.base.moving;
                let (x,y)=(p.x+delta.x,p.y+delta.y);
                c.player.set_resolved_position(x,y,p.z,Some((x.floor() as i32,y.floor() as i32,0)));
                c.finish_tick(time,false,rand).unwrap();
            };
            for _ in 0..30{
                let d=c.begin_tick(gait,&rates,time).unwrap();
                advance(&mut c,d,&mut rand);
            }
            assert_eq!(c.action_state().to_ascii_lowercase(),if mode==1{"run"}else{"sprint"});
            let terrain=if mode==2{
                MovementRateInputs{in_trees:true,in_trees_no_bush:true,tree_slow_factor:Some(0.5),..rates.clone()}
            }else if mode==4{
                // A bush downgrades sprint without itself causing a trip.
                MovementRateInputs{in_trees:true,..rates.clone()}
            }else{rates.clone()};
            let d=if mode>=3{
                let before=rand.id();
                let mut corrected=Vector2::default();
                let (root,bumps)=c.begin_tick_with_contacts(gait,&terrain,time,&mut rand,|_|Ok(()),|player,root|{
                    assert!(player.is_sprinting(),"separate must precede the bush sprint downgrade");
                    assert_eq!(player.base.moving.weight,0.3);
                    let p=&player.base.moving;
                    let facts=CharacterContact{id:7,x:p.x-0.2,y:p.y+0.1,from_behind:true,
                        npc_player:false,reanimated_grapple_only:false,recent_bump:false};
                    corrected=Vector2::new(root.x+0.01,root.y);
                    Ok((corrected,vec![facts,facts]))
                }).unwrap();
                assert_eq!(root,corrected);
                assert_eq!(bumps.len(),1,"same actor must not bump twice");
                let bump=bumps[0];
                assert_eq!(bump.player_side,BumpSide::Left);
                assert_eq!(bump.target_side,BumpSide::Right);
                assert!(bump.fall&&bump.report_was_bumped&&bump.target_hit_from_behind);
                // Even the unconditional sprint fall evaluates Rand.Next
                // once before the sprint condition. No draw for duplicate.
                assert_eq!(rand.id(),(before+1)%10000);
                if mode==4{assert!(!c.player.is_sprinting());}
                root
            }else{c.begin_tick(gait,&terrain,time).unwrap()};
            let before=rand.id();
            let p=&c.player.base.moving;
            match mode{
                0=>{
                    assert_eq!(c.player.base.forward_iso_direction(),IsoDirections::W);
                    assert!(c.apply_wall_contact(WallContact{west:true,wall_type:4,..Default::default()}).unwrap());
                    assert_eq!(rand.id(),before);
                }
                1=>{
                    let facts=CharacterContact{id:7,x:p.x-0.2,y:p.y+0.1,from_behind:false,
                        npc_player:false,reanimated_grapple_only:false,recent_bump:false};
                    let result=c.apply_character_contact(facts,&mut rand).unwrap().unwrap();
                    assert_eq!(result.player_side,BumpSide::Left);
                    assert!(!result.fall&&!result.report_was_bumped);
                    assert_eq!(rand.id(),before);
                    assert_eq!(c.apply_character_contact(facts,&mut rand).unwrap(),None);
                }
                _=>assert!(c.state.bump_fall),
            }
            advance(&mut c,if mode==0{Vector2::default()}else{d},&mut rand);
            let mut saw_reaction=false;
            let mut saw_getup=false;
            let mut saw_fall=false;
            let mut saw_stagger_clear=false;
            for _ in 0..600{
                let clips=c.active_root_animations();
                saw_reaction|=clips.iter().any(|n|n==if mode==0{"Bob_SprintIntoWall"}else{"Bob_Run_BumpL"});
                saw_fall|=clips.iter().any(|n|n=="Bob_RunStumble");
                saw_getup|=c.action_state().eq_ignore_ascii_case("getup");
                if c.state.ai==AiState::Bumped&&c.state.bump_done&&!c.state.bump_staggered {
                    saw_stagger_clear=true;
                }
                if c.action_state().eq_ignore_ascii_case("idle"){break;}
                let d=c.begin_tick(LocalPlayerInput::default(),&rates,time).unwrap();
                advance(&mut c,d,&mut rand);
            }
            assert!(saw_reaction);
            assert_eq!(saw_fall,mode>=2);
            assert_eq!(saw_getup,mode!=1);
            if mode!=0 {assert!(saw_stagger_clear,"BumpStaggered=false must come from the actual bump clip");}
            assert_eq!(c.action_state().to_ascii_lowercase(),"idle");
            assert!(!c.player.block_movement&&!c.player.ignore_movement&&!c.player.on_floor);
        }
    }

    #[test]
    #[ignore = "requires original game assets (PZ_ROOT)"]
    fn real_player_asset_tree_damage_event_tracks() {
        let root=std::env::var_os("PZ_ROOT").expect("PZ_ROOT");
        let fs=ZomboidFileSystem::init(std::path::Path::new(&root)).unwrap();
        let assets=PlayerLocomotionAssets::load(&fs).unwrap();
        let time=PlayerFrameTime{multiplier:1.6,thirty_fps_multiplier:1.0,
            real_seconds:1.0/30.0,animation_delta:1.0/30.0,delta_minutes_per_day:1.0};
        let rates=MovementRateInputs{in_trees:true,in_trees_no_bush:true,tree_slow_factor:Some(0.5),..Default::default()};
        for (run,clip) in [(false,"Bob_WalkTrees"),(true,"Bob_RunTrees")] {
            let mut rand=RandAbstract::new(Random::new(42));
            let mut p=test_player(&mut rand);
            p.set_resolved_position(10.5,20.5,0.0,Some((10,20,0)));
            p.base.set_forward_iso_direction(IsoDirections::W).unwrap();
            let mut c=PlayerController::new(p,&assets).unwrap();
            let input=LocalPlayerInput{move_vector:LocalPlayerInput::keyboard_move_vector(
                true,false,true,false,run,true),run_button:run,..Default::default()};
            let mut saw_clip=false;
            let mut saw_damage_event=false;
            for _ in 0..120 {
                let d=c.begin_tick(input,&rates,time).unwrap();
                let p=&c.player.base.moving;
                let (x,y)=(p.x+d.x,p.y+d.y);
                c.player.set_resolved_position(x,y,p.z,Some((x.floor() as i32,y.floor() as i32,0)));
                let before=rand.id();
                c.finish_tick(time,false,&mut rand).unwrap();
                let steps=c.take_footsteps().len() as i32;
                let draws=(rand.id()-before+10000)%10000;
                let active=c.active_root_animations().iter().any(|n|n==clip);
                saw_clip|=active;
                // Original tree nodes emit one RNG-bearing Footstep at
                // 20/65% and DamageWhileInTrees at 50%. The latter draws at
                // least twice (part + chance), even when no injury occurs.
                if active&&draws>=steps+2 {saw_damage_event=true;}
            }
            assert!(saw_clip&&saw_damage_event,"missing real tree event track {clip}");
        }
    }

    /// Run explicitly with the pinned game's install directory; nothing from the game is committed.
    #[test]
    #[ignore = "requires original game assets (PZ_ROOT)"]
    fn real_player_asset_aim_and_strafe() {
        let root = std::env::var_os("PZ_ROOT").expect("PZ_ROOT");
        let fs = ZomboidFileSystem::init(std::path::Path::new(&root)).unwrap();
        let assets = PlayerLocomotionAssets::load(&fs).unwrap();
        let mut rand = RandAbstract::new(Random::new(42));
        let mut p = test_player(&mut rand);
        let aim = Vector2::new(0.0, -1.0);
        p.base.set_forward_direction(aim.x, aim.y).unwrap();
        let mut c = PlayerController::new(p, &assets).unwrap();
        let time = PlayerFrameTime { multiplier: 1.6, thirty_fps_multiplier: 1.0,
            real_seconds: 1.0/30.0, animation_delta: 1.0/30.0, delta_minutes_per_day: 1.0 };
        let rates = MovementRateInputs::default();
        // Mouse faces north throughout while keyboard moves west: the
        // original two-dimensional strafe field, not a forward walk.
        for (moving, aiming, crouch_down, sneaking, root) in [
            (false,true,false,false,"aim"),
            (true,true,false,false,"strafe"),
            (false,true,false,false,"aim"),
            (false,true,true,true,"aim"),
            (true,true,false,true,"strafe"),
            (true,false,false,true,"movement"),
            (false,false,false,true,"idle"),
        ] {
            let mut displacement = Vector2::default();
            let mut strafe_steps = 0;
            for tick in 0..90 {
                let input = LocalPlayerInput {
                    move_vector: LocalPlayerInput::keyboard_move_vector(moving,false,moving,false,false,true),
                    aim_button: aiming, aim_vector: if aiming { aim } else { Vector2::default() },
                    crouch_button: crouch_down, ..Default::default()
                };
                let delta = c.begin_tick(input, &rates, time).unwrap();
                // Exclude outgoing transition displacement from the steady-state direction test.
                if tick >= 60 { displacement.x += delta.x; displacement.y += delta.y; }
                let p = &c.player.base.moving;
                let (x,y,z) = (p.x+delta.x,p.y+delta.y,p.z);
                c.player.set_resolved_position(x,y,z,Some((x.floor() as i32,y.floor() as i32,z.floor() as i32)));
                c.finish_tick(time,false,&mut rand).unwrap_or_else(|e| panic!("{root} sneak={sneaking} tick={tick}: {e}"));
                strafe_steps += c.take_footsteps().iter().filter(|step| step.kind == "strafe").count();
                assert_eq!(c.player.sneaking, sneaking);
                if aiming && tick >= 60 {
                    assert!(c.player.aiming);
                    assert_eq!(c.player.base.forward_direction, aim);
                    assert!(!c.player.is_running() && !c.player.is_sprinting());
                    assert!(c.animation_player.character_allows_twist);
                    assert_eq!(c.animation_player.shoulder_twist_weight, 1.0);
                }
            }
            assert_eq!(c.action_state().to_ascii_lowercase(), root);
            let active = c.active_root_animations();
            if aiming {
                // The original actiongroup has no transition into aim-sneak.
                // Sneaking while aiming keeps that flag but uses the normal
                // aim and strafe AnimSets, not an invented crouched aim clip.
                assert!(active.iter().any(|name| name == "Bob_IdleAim1Hand"), "{active:?}");
            }
            if root == "strafe" {
                assert_eq!(c.state.ai, AiState::Strafe);
                assert!(c.state.state_strafe_aim && c.state.state_strafe_speed > 0.0);
                assert!(c.player.action_context.get_child_state_names().iter()
                    .any(|name| name.eq_ignore_ascii_case("aim-strafe")));
                assert!(c.animator.tracks().iter().any(|track| track.layer_depth == 0
                    && track.get_blend_weight() > 0.01
                    && track.name.to_ascii_lowercase().starts_with("bob_strafe_")),
                    "no weighted lateral strafe track: {:?}", c.animator.tracks().iter().map(|t| (&t.name, t.get_blend_weight())).collect::<Vec<_>>());
                assert!(displacement.x < 0.0, "strafe root did not move west: {displacement:?}");
                assert!(strafe_steps > 0);
            } else if root == "aim" {
                assert_eq!(c.state.ai, AiState::Aim);
                assert!(c.state.state_aim && !c.state.state_aim_floor);
                assert_eq!(c.state.state_aim_floor_distance, 0.0);
            }
            if !aiming {
                assert!(!c.player.aiming);
                let expected = if moving { "Bob_WalkSneak" } else { "Bob_IdleSneak" };
                assert!(active.iter().any(|name| name == expected), "{active:?}");
            }
            assert_eq!(c.skin_palette(assets.skinning()).unwrap().len(), assets.skinning().num_bones());
        }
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

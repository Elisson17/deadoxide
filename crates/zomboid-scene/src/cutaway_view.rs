//! The wall cutaway of the FBO chunk renderer, driven from a `Scene`: which squares next to the player are cut away
//! (`FboRenderCutaways.run_frame`, proven by the `cutaway` oracle case) and, for every wall object of those squares,
//! which part of which cutaway mask draws it (`IsoGridSquare.DoWallLightingNW/N/W` -> `performDrawWallSegmentSingle` ->
//! `DoCutawayShader`, proven by the `cutawaymask` case; the dispatch between them follows
//! `FBORenderCell.renderMinusFloor_DoorOrWall` and is ported from the Java text only).
//!
//! The scene's chunks are copied (`IsoChunk` is `Clone`) into a private `ChunkStatics` window around the player, so the
//! cutaway flags that the engine writes into squares never touch the scene the renderer reads.
//! PLACEHOLDER: the square visibility (`isCouldSee`, `isCanSee`) comes from the unported native lighting; it is all false,
//! as in the oracle, so a door or window never gets its own mask rectangle and the player's room is the only cutaway room.
use std::collections::{BTreeMap, HashMap};

use zomboid_engine::zombie::core::math::pz_math::fastfloor;
use zomboid_engine::zombie::iso::fbo_render_chunk::fbo_render_cutaways::{
    Env, FboRenderCutaways, FrameState, NothingVisible, PlayerState, Sq, Visibility,
};
use zomboid_engine::zombie::iso::fbo_render_chunk::fbo_render_levels::{x_to_screen, y_to_screen};
use zomboid_engine::zombie::iso::iso_cell::IsoCell;
use zomboid_engine::zombie::iso::iso_chunk_map::ChunkStatics;
use zomboid_engine::zombie::iso::iso_directions::IsoDirections;
use zomboid_engine::zombie::iso::iso_grid_square::IsoGridSquare;
use zomboid_engine::zombie::iso::iso_grid_square_cutaway::{
    circle_stencil_corner, circle_stencil_edge, do_cutaway_shader, is_cutaway_n, is_cutaway_nw,
    is_cutaway_w, runs_cutaway_shader, CircleStencilCornerInput, CircleStencilEdgeInput,
    CutawayDoorWindow, CutawayFlags, CutawayGates, CutawayNeighbours, CutawayPass,
    CutawayWallObject,
};
use zomboid_engine::zombie::iso::iso_object::{IsoObject, ObjectKind};
use zomboid_engine::zombie::iso::sprite_details::iso_flag_type::IsoFlagType;
use zomboid_engine::zombie::iso::sprite_details::iso_object_type::IsoObjectType;

use crate::scene::Scene;

/// Chunks around the player's chunk that are copied into the window (the chunks within `ON_SCREEN` of it are "on screen").
const WINDOW_RADIUS: i32 = 4;
const ON_SCREEN_RADIUS: i32 = 2;
/// The frame size FrameState wants (only the chunk-dirty test reads it).
const OFFSCREEN: (i32, i32) = (1920, 1080);
const TILE_SCALE: i32 = 2;

/// The player as the cutaway reads it.
#[derive(Clone, Copy, Debug)]
pub struct CutawayPlayer {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub forward: (f32, f32),
}

/// The passes of one cut wall object (`DoCutawayShader` called for it).
#[derive(Clone, Debug, PartialEq)]
pub struct CutObject {
    pub dir: IsoDirections,
    pub passes: Vec<CutawayPass>,
}

/// What a frame decided.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutawayFrame {
    /// squares whose own cutaway flag is not 0 (bit 1 north wall, bit 2 west wall), `getPlayerCutawayFlag(0, ...)`
    pub flagged: BTreeMap<Sq, i32>,
    /// (x, y, z, object index in the square) -> its passes
    pub objects: BTreeMap<(i32, i32, i32, u32), CutObject>,
}

impl CutawayFrame {
    /// Chunk keys (wx, wy) of the squares that differ between two frames: the chunks to draw again.
    pub fn changed_chunks(&self, other: &CutawayFrame) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        let chunk = |x: i32, y: i32| (x.div_euclid(8), y.div_euclid(8));
        for (k, v) in &self.objects {
            if other.objects.get(k) != Some(v) {
                out.push(chunk(k.0, k.1));
            }
        }
        for k in other.objects.keys() {
            if !self.objects.contains_key(k) {
                out.push(chunk(k.0, k.1));
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

struct Prepared {
    center: (i32, i32),
    stamps: Vec<((i32, i32), u64)>,
    st: ChunkStatics,
    cell: IsoCell,
    cut: FboRenderCutaways,
    handles: HashMap<(i32, i32), usize>,
}

/// Per-player (index 0) cutaway state of a scene.
#[derive(Default)]
pub struct CutawayView {
    prepared: Option<Prepared>,
    last: CutawayFrame,
}

fn window_stamps(scene: &Scene, center: (i32, i32)) -> Vec<((i32, i32), u64)> {
    let mut v = Vec::new();
    for wy in center.1 - WINDOW_RADIUS..=center.1 + WINDOW_RADIUS {
        for wx in center.0 - WINDOW_RADIUS..=center.0 + WINDOW_RADIUS {
            v.push(((wx, wy), scene.fbo_chunk_revision(wx, wy)));
        }
    }
    v
}

/// PLACEHOLDER for `IsoGridSquare.isCouldSee/isCanSee` (player 0): with the player inside a room, the squares of that room and
/// the squares outside every room within `SEE_RADIUS` tiles, on the player's level; with the player outdoors, nothing. No line of sight: a room behind a wall or a closed
/// door is never counted, an open door does not show the next room.
struct ApproxVisible(std::collections::HashSet<Sq>);

const SEE_RADIUS: i32 = 6;

impl Visibility for ApproxVisible {
    fn is_could_see(&self, _: usize, x: i32, y: i32, z: i32) -> bool {
        self.0.contains(&(x, y, z))
    }
    fn is_can_see(&self, _: usize, x: i32, y: i32, z: i32) -> bool {
        self.0.contains(&(x, y, z))
    }
}

fn approx_visible(
    st: &ChunkStatics,
    handles: &HashMap<(i32, i32), usize>,
    player: Sq,
) -> ApproxVisible {
    let mut set = std::collections::HashSet::new();
    let (px, py, pz) = player;
    let mut player_room = -1i64;
    for dy in -SEE_RADIUS..=SEE_RADIUS {
        for dx in -SEE_RADIUS..=SEE_RADIUS {
            let (x, y) = (px + dx, py + dy);
            if let Some(&i) = handles.get(&(x >> 3, y >> 3)) {
                if let Some(q) = st.chunks[i]
                    .get_squares_for_level(pz)
                    .iter()
                    .flatten()
                    .find(|q| q.x == x && q.y == y)
                {
                    if (x, y) == (px, py) {
                        player_room = q.room_id;
                    }
                }
            }
        }
    }
    if player_room == -1 {
        // outdoors: nothing is seen (the oracle's answer, frame nw_behind)
        return ApproxVisible(set);
    }
    for dy in -SEE_RADIUS..=SEE_RADIUS {
        for dx in -SEE_RADIUS..=SEE_RADIUS {
            let (x, y) = (px + dx, py + dy);
            let Some(&i) = handles.get(&(x >> 3, y >> 3)) else {
                continue;
            };
            let Some(q) = st.chunks[i]
                .get_squares_for_level(pz)
                .iter()
                .flatten()
                .find(|q| q.x == x && q.y == y)
            else {
                continue;
            };
            if q.room_id == -1 || q.room_id == player_room {
                set.insert((x, y, pz));
            }
        }
    }
    ApproxVisible(set)
}

impl CutawayView {
    pub fn new() -> Self {
        Self::default()
    }

    /// The frame computed by the last `update`.
    pub fn frame(&self) -> &CutawayFrame {
        &self.last
    }

    /// One frame for player 0. `time_ms` is the frame clock (`System.currentTimeMillis` of the original, passed in so the
    /// simulation core reads no wall clock). Returns the chunks (wx, wy) whose cut walls changed since the last call.
    pub fn update(
        &mut self,
        scene: &Scene,
        player: CutawayPlayer,
        time_ms: i64,
    ) -> Vec<(i32, i32)> {
        let Some(state) = scene.state.as_ref() else {
            return Vec::new();
        };
        let center = (fastfloor(player.x / 8.0), fastfloor(player.y / 8.0));
        let stamps = window_stamps(scene, center);
        if self
            .prepared
            .as_ref()
            .is_none_or(|p| p.center != center || p.stamps != stamps)
        {
            self.prepared = Some(prepare(scene, center, stamps));
        }
        let Some(p) = self.prepared.as_mut() else {
            return Vec::new();
        };
        let meta = &state.world.meta_grid;
        let sm = &state.world.sprites;
        let alias = &state.world.alias;
        let (fx, fy, fz) = (
            fastfloor(player.x),
            fastfloor(player.y),
            fastfloor(player.z),
        );
        // PLACEHOLDER: isCouldSee/isCanSee come from the native lighting thread, which is not ported (the oracle's headless
        // server answers false for everything, so no wall is ever cut for a player standing inside a room)
        let vis = approx_visible(&p.st, &p.handles, (fx, fy, fz));
        let mut on_screen: Vec<usize> = p
            .handles
            .iter()
            .filter(|((wx, wy), _)| {
                (wx - center.0).abs() <= ON_SCREEN_RADIUS
                    && (wy - center.1).abs() <= ON_SCREEN_RADIUS
            })
            .map(|(_, &i)| i)
            .collect();
        on_screen.sort_by_key(|&i| (p.st.chunks[i].wy, p.st.chunks[i].wx));
        for &i in &p.handles.values().copied().collect::<Vec<_>>() {
            let near = on_screen.contains(&i);
            let (zmin, zmax) = (
                p.st.chunks[i].get_min_level(),
                p.st.chunks[i].get_max_level(),
            );
            for z in zmin..=zmax {
                p.cut.render_levels(i, 0).set_on_screen(z, near);
            }
        }
        macro_rules! env {
            ($frame:expr, $players:expr) => {
                Env {
                    st: &mut p.st,
                    cell: &mut p.cell,
                    meta,
                    sm,
                    alias,
                    frame: $frame,
                    players: $players,
                    vis: &vis,
                    current_time_millis: time_ms,
                    fbo_render_chunk: true,
                    tile_scale: TILE_SCALE,
                }
            };
        }
        let sq: Option<Sq> = {
            let e = env!(FrameState::default(), [None; 4]);
            e.sq(fx, fy, fz).map(|s| (s.x, s.y, s.z))
        };
        let frame = FrameState {
            player_index: 0,
            cam_character_x: player.x,
            cam_character_y: player.y,
            cam_character_z: player.z,
            cam_character_square: sq,
            off_x: x_to_screen(player.x, player.y, TILE_SCALE) - OFFSCREEN.0 as f32 / 2.0,
            off_y: y_to_screen(player.x, player.y, player.z, 0, TILE_SCALE)
                - OFFSCREEN.1 as f32 / 2.0,
            offscreen_width: OFFSCREEN.0,
            offscreen_height: OFFSCREEN.1,
            zoom: 1.0,
            ..FrameState::default()
        };
        let pstate = PlayerState {
            x: player.x,
            y: player.y,
            z: player.z,
            forward_x: player.forward.0,
            forward_y: player.forward.1,
            aiming: false,
            joypad_bind: -1,
            current: sq,
            dirty_recalc_grid_stack: false,
        };
        let mut e = env!(frame, [Some(pstate), None, None, None]);
        p.cut.run_frame(&mut e, &on_screen);

        let mut next = CutawayFrame::default();
        let mut flagged_squares: Vec<Sq> = Vec::new();
        for &i in &on_screen {
            let (zmin, zmax) = (
                e.st.chunks[i].get_min_level(),
                e.st.chunks[i].get_max_level(),
            );
            for z in zmin..=zmax {
                for q in e.st.chunks[i].get_squares_for_level(z).iter().flatten() {
                    let f = q.get_player_cutaway_flag(0, time_ms, true);
                    if f != 0 {
                        next.flagged.insert((q.x, q.y, q.z), f);
                        flagged_squares.push((q.x, q.y, q.z));
                    }
                }
            }
        }
        // squares whose wall can be cut: the flagged ones, and for a WallSE corner the square east of a cut north wall and
        // the square south of a cut west wall
        let mut candidates: Vec<Sq> = flagged_squares.clone();
        for (&(x, y, z), &f) in &next.flagged {
            if f & 1 != 0 {
                candidates.push((x + 1, y, z));
            }
            if f & 2 != 0 {
                candidates.push((x, y + 1, z));
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
        for (x, y, z) in candidates {
            let Some(square) = e.sq(x, y, z) else {
                continue;
            };
            wall_cutaways(&e, square, fz, &vis, &mut next);
        }
        let changed = next.changed_chunks(&self.last);
        self.last = next;
        changed
    }
}

fn prepare(scene: &Scene, center: (i32, i32), stamps: Vec<((i32, i32), u64)>) -> Prepared {
    let state = scene.state.as_ref();
    let width = 2 * WINDOW_RADIUS + 1;
    let mut st = ChunkStatics {
        chunk_grid_width: width,
        chunk_width_in_tiles: width * 8,
        world_xa: center.0 * 8,
        world_ya: center.1 * 8,
        ..ChunkStatics::default()
    };
    if let Some(state) = state {
        for &((wx, wy), _) in &stamps {
            if let Some(c) = state.chunk_at(wx, wy) {
                st.chunks.push(c.clone());
            }
        }
    }
    let mut cell = IsoCell::new(0, 0, &st);
    let mut handles = HashMap::new();
    {
        let cm = &mut cell.chunk_map[0];
        cm.ignore = false;
        cm.set_initial_pos(center.0, center.1);
        let mut swap = vec![None; (width * width) as usize];
        cm.chunks_swap_b = vec![None; (width * width) as usize];
        cm.read_buffer_a = true;
        for (i, c) in st.chunks.iter_mut().enumerate() {
            let x = c.wx - center.0 + width / 2;
            let y = c.wy - center.1 + width / 2;
            handles.insert((c.wx, c.wy), i);
            if x < 0 || y < 0 || x >= width || y >= width {
                continue;
            }
            swap[(width * y + x) as usize] = Some(i);
            c.loaded = true;
        }
        cm.chunks_swap_a = swap;
    }
    for p in cell.player_window_peeking_room_id.iter_mut() {
        *p = -1;
    }
    let mut p = Prepared {
        center,
        stamps,
        st,
        cell,
        cut: FboRenderCutaways::new(),
        handles,
    };
    let (Some(state), n) = (state, p.st.chunks.len()) else {
        return p;
    };
    let vis = NothingVisible;
    let meta = &state.world.meta_grid;
    let sm = &state.world.sprites;
    let alias = &state.world.alias;
    macro_rules! env {
        () => {
            Env {
                st: &mut p.st,
                cell: &mut p.cell,
                meta,
                sm,
                alias,
                frame: FrameState::default(),
                players: [None; 4],
                vis: &vis,
                current_time_millis: 0,
                fbo_render_chunk: true,
                tile_scale: TILE_SCALE,
            }
        };
    }
    // IsoChunk.checkAdjacentChunks, per chunk in load order, with every chunk already in the map
    for i in 0..n {
        let (wx, wy) = (p.st.chunks[i].wx, p.st.chunks[i].wy);
        for dy in -1..=1 {
            for dx in -1..=1 {
                if dx != 0 || dy != 0 {
                    let e = env!();
                    if let Some(a) = e.chunk_at(0, wx + dx, wy + dy) {
                        p.st.chunks[a].adjacent_chunk_loaded_counter += 1;
                    }
                }
            }
        }
    }
    // ChunkLevelsData.recreateLevel of every level
    for i in 0..n {
        let (zmin, zmax) = (
            p.st.chunks[i].get_min_level(),
            p.st.chunks[i].get_max_level(),
        );
        for z in zmin..=zmax {
            let mut e = env!();
            p.cut.recreate_level(&mut e, i, z);
        }
    }
    p
}

fn has_flag(e: &Env, o: &IsoObject, f: IsoFlagType) -> bool {
    o.sprite.is_some_and(|s| e.sm.sprite(s).properties.has(f))
}

fn tile_type(e: &Env, o: &IsoObject) -> IsoObjectType {
    o.sprite
        .map_or(IsoObjectType::MAX, |s| e.sm.sprite(s).tile_type)
}

/// zombie.iso.IsoGridSquare.isWindowOrWindowFrame. NOT PORTED: an IsoThumpable that is a window (player-built).
fn is_window_or_window_frame(e: &Env, o: &IsoObject, north: bool) -> bool {
    if o.sprite.is_none() {
        return false;
    }
    if north && has_flag(e, o, IsoFlagType::windowN) {
        return true;
    }
    if !north && has_flag(e, o, IsoFlagType::windowW) {
        return true;
    }
    matches!(o.kind, ObjectKind::IsoWindowFrame { north: n } if n == north)
}

/// FBORenderCell.renderMinusFloor_DoorOrWall for every wall or door object of one square.
fn wall_cutaways(
    e: &Env,
    square: &IsoGridSquare,
    camera_floor: i32,
    vis: &dyn Visibility,
    out: &mut CutawayFrame,
) {
    let flag = |s: Option<&IsoGridSquare>| {
        s.map_or(0, |s| {
            s.get_player_cutaway_flag(0, e.current_time_millis, true)
        })
    };
    let (x, y, z) = (square.x, square.y, square.z);
    let sq_n = e.sq(x, y - 1, z);
    let sq_s = e.sq(x, y + 1, z);
    let sq_w = e.sq(x - 1, y, z);
    let sq_e = e.sq(x + 1, y, z);
    let flags = CutawayFlags {
        self_: flag(Some(square)),
        n: flag(sq_n),
        s: flag(sq_s),
        w: flag(sq_w),
        e: flag(sq_e),
    };
    let Ok(nb) = CutawayNeighbours::from_squares(e.sm, e.alias, square, sq_n, sq_s, sq_w, sq_e)
    else {
        return;
    };
    let could_see = vis.is_could_see(0, x, y, z);
    let (mut lowest_n, mut lowest_w) = (None, None);
    let (mut door_n, mut door_w, mut window_n, mut window_w) = (false, false, false, false);
    for (i, o) in square.objects.iter().enumerate() {
        let t2 = tile_type(e, o);
        if lowest_n.is_none() && is_window_or_window_frame(e, o, true) && flags.self_ & 1 != 0 {
            window_n = could_see || sq_n.is_some_and(|s| vis.is_could_see(0, s.x, s.y, s.z));
            lowest_n = Some(i);
        }
        if lowest_w.is_none() && is_window_or_window_frame(e, o, false) && flags.self_ & 2 != 0 {
            window_w = could_see || sq_w.is_some_and(|s| vis.is_could_see(0, s.x, s.y, s.z));
            lowest_w = Some(i);
        }
        if lowest_n.is_none()
            && o.sprite.is_some()
            && (t2 == IsoObjectType::doorFrN
                || t2 == IsoObjectType::doorN
                || has_flag(e, o, IsoFlagType::DoorWallN))
            && flags.self_ & 1 != 0
        {
            door_n = could_see || sq_n.is_some_and(|s| vis.is_could_see(0, s.x, s.y, s.z));
            lowest_n = Some(i);
        }
        if lowest_w.is_none()
            && o.sprite.is_some()
            && (t2 == IsoObjectType::doorFrW
                || t2 == IsoObjectType::doorW
                || has_flag(e, o, IsoFlagType::DoorWallW))
            && flags.self_ & 2 != 0
        {
            door_w = could_see || sq_w.is_some_and(|s| vis.is_could_see(0, s.x, s.y, s.z));
            lowest_w = Some(i);
        }
    }
    for (i, o) in square.objects.iter().enumerate() {
        let Some(spr) = o.sprite else { continue };
        let sprite = e.sm.sprite(spr);
        let t = sprite.tile_type;
        let west = t == IsoObjectType::doorFrW || t == IsoObjectType::doorW || sprite.cut_w;
        let north = t == IsoObjectType::doorFrN || t == IsoObjectType::doorN || sprite.cut_n;
        if !(west || north) {
            continue;
        }
        let p = &sprite.properties;
        // IsoGridSquare.circleStencil: true, false for a NeverCutaway object, and false off the camera character's floor
        let mut circle_stencil = !p.has(IsoFlagType::NeverCutaway);
        circle_stencil = circle_stencil && z == camera_floor;
        let wall = t == IsoObjectType::wall;
        let garage = p.has_str(e.alias, "GarageDoor");
        let exterior = p.has(IsoFlagType::exterior);
        let tileset_burnt = sprite.tileset_name.as_deref() == Some("walls_burnt_01");
        let is_window = matches!(o.kind, ObjectKind::IsoWindow(_));
        let is_wall_se = o.is_wall_se(e.sm);
        let (cut, dir, dw) = if is_wall_se || (!(sprite.cut_w && sprite.cut_n) && west) {
            // DoWallLightingW
            let (is_cut, dir) = is_cutaway_w(is_wall_se, flags.self_, flags.n, flags.w, true);
            let is_door = t == IsoObjectType::doorFrW || t == IsoObjectType::doorW;
            let stencil = circle_stencil_edge(
                circle_stencil,
                CircleStencilEdgeInput {
                    is_door,
                    is_window,
                    garage_door: garage,
                    tile_is_wall: wall,
                    transparent: p.has(IsoFlagType::transparentW),
                    tileset_walls_burnt_01: tileset_burnt,
                    exterior,
                    transparent_window: p.has(IsoFlagType::WindowW),
                },
            );
            (
                runs_cutaway_shader(stencil, is_cut),
                dir,
                CutawayDoorWindow {
                    door_n: false,
                    door_w,
                    window_n: false,
                    window_w,
                },
            )
        } else if sprite.cut_w && sprite.cut_n {
            // DoWallLightingNW
            let is_door_n = t == IsoObjectType::doorFrN || t == IsoObjectType::doorN;
            let stencil = circle_stencil_corner(
                circle_stencil,
                CircleStencilCornerInput {
                    is_door_n,
                    is_window_n: false,
                    tile_is_wall: wall,
                    transparent_n: p.has(IsoFlagType::transparentN),
                    transparent_w: p.has(IsoFlagType::transparentW),
                    exterior,
                    window_n: p.has(IsoFlagType::WindowN),
                    window_w: p.has(IsoFlagType::WindowW),
                },
            );
            (
                runs_cutaway_shader(stencil, is_cutaway_nw(flags.self_, true)),
                IsoDirections::NW,
                CutawayDoorWindow {
                    door_n,
                    door_w,
                    window_n,
                    window_w,
                },
            )
        } else {
            // DoWallLightingN
            let is_door = t == IsoObjectType::doorFrN || t == IsoObjectType::doorN;
            let stencil = circle_stencil_edge(
                circle_stencil,
                CircleStencilEdgeInput {
                    is_door,
                    is_window,
                    garage_door: garage,
                    tile_is_wall: wall,
                    transparent: p.has(IsoFlagType::transparentN),
                    tileset_walls_burnt_01: tileset_burnt,
                    exterior,
                    transparent_window: p.has(IsoFlagType::WindowN),
                },
            );
            (
                runs_cutaway_shader(stencil, is_cutaway_n(flags.self_, true)),
                IsoDirections::N,
                CutawayDoorWindow {
                    door_n,
                    door_w: false,
                    window_n,
                    window_w: false,
                },
            )
        };
        if !cut {
            continue;
        }
        let gates = CutawayGates {
            fbo_render_chunk: true,
            lowest_cutaway_object_n_is_obj: lowest_n == Some(i),
            lowest_cutaway_object_w_is_obj: lowest_w == Some(i),
            render_window_frame_outline: false,
        };
        let res = do_cutaway_shader(
            CutawayWallObject::from_sprite(e.sm, e.alias, spr),
            dir,
            flags,
            nb,
            dw,
            gates,
            [true; 4],
        );
        if res.cutaway {
            out.objects.insert(
                (x, y, z, i as u32),
                CutObject {
                    dir,
                    passes: res.passes,
                },
            );
        }
    }
}

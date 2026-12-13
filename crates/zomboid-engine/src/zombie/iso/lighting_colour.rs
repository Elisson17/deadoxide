//! The colour half of `Lighting64.dll` (the native library behind `zombie.iso.LightingJNI`), ported from the
//! disassembly of the player's DLL (Steam build 25485521, image base 0x180000000): per square the light colour
//! (`getSquareLighting` ints 1..13), the dark multiplier and the eight corner colours, over the squares fed by
//! `LightingJNI.updateChunk` ([`ColourInputs`](super::lighting_native::ColourInputs)) after the vision pass of
//! [`LightingState::update`] (which supplies the seen flag and the `target` of 0x1800041a0).
//!
//! The DLL runs this in `0x180009c30` after the vision loops: `0x180008650` (sky flood and light flood), then per
//! square `0x180003970`, `0x180004010`, `0x1800090d0`, `0x180009370`, `0x180009950`, each as its own pass over every
//! chunk (row of chunks, then column; levels ascending; squares x-major). This module models the *fully dirty* pass:
//! every list is rebuilt from the lights and the sky, which is what the first two passes after a window change do. The
//! DLL's dirty tracking (`0x18000e9f0`, `0x18000d290`) and the bank swap of `0x18000ea50` are not modelled: a pass here
//! yields the bank the DLL publishes one pass later.
//!
//! Room lights (`0x180001cf0`, called from `0x18000eda0` before the point lights) put one entry of radius 7 and the constant
//! colour 0x01D1D8E5 at distance 0 on every square of their rectangle (the entry's position is the square's own), so each
//! square of the room seeds the flood.
//!
//! NOT PORTED (UNKNOWN, see docs/COMPATIBILITY.md): the torch pass `0x180007c40` (player flashlights), temporary lights
//! `addTempLight`, the per-square room-light mask `0x180002140` (written to a byte array nothing in the colour or vision
//! passes reads), and the partial-dirty paths.
use std::collections::{HashMap, VecDeque};

use super::lighting_native::{Key, LightingState};

/// `Lighting64.dll` global light (0x34 bytes, `addLight` 0x180012c00): id, position (z = level + 32), radius, colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlobalLight {
    pub id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub radius: i32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    /// `+0x30 + player`: the light is active for the player
    pub active: bool,
}

/// `Lighting64.dll` room light (0x38 bytes, `addRoomLight` 0x180012df0): id, the rectangle (x, y, level + 32, width, height)
/// and the active flag. The building and room ids the call also takes are only kept for `getVisibleRooms`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoomLight {
    pub id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub width: i32,
    pub height: i32,
    /// `+0x2c`, copied to the player's flag (`+0x31 + player`) by `stateBeginUpdate`
    pub active: bool,
}

/// The colour of a room light's entries (`0x180001cf0`: the constant 0x01D1D8E5 stored at +0x18 of the entry): the three
/// bytes r, g, b and the flag byte 1.
const ROOM_LIGHT_COLOUR: u32 = 0x01D1_D8E5;
/// The radius byte of a room light's entries.
const ROOM_LIGHT_RADIUS: u8 = 7;

/// One entry of a square's light list (28 bytes: id, x, y, z, radius byte, colour, distance); the list holds 5.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Entry {
    id: i32,
    x: i32,
    y: i32,
    z: i32,
    radius: u8,
    /// r | g << 8 | b << 16 | flag << 24
    colour: u32,
    dist: f32,
}

const F255: f32 = 255.0;

/// 0x180001f90: the index of the entry with the biggest dist / radius (the first one on ties), -1 for an empty list.
fn worst(l: &[Entry]) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, e) in l.iter().enumerate() {
        let v = e.dist / e.radius as f32;
        if best.is_none_or(|(_, b)| b < v) {
            best = Some((i, v));
        }
    }
    best.map(|b| b.0)
}

/// The insertion rule shared by 0x18000c100 and 0x180004800: same id replaces only when the new distance is smaller,
/// else append up to 5, else evict the worst (biggest dist / radius) when the new one is better. True when changed.
fn insert(list: &mut Vec<Entry>, e: Entry) -> bool {
    if let Some(i) = list.iter().position(|o| o.id == e.id) {
        if e.dist < list[i].dist {
            list[i] = e;
            return true;
        }
        return false;
    }
    if list.len() < 5 {
        list.push(e);
        return true;
    }
    if let Some(i) = worst(list) {
        if (e.dist / e.radius as f32) < (list[i].dist / list[i].radius as f32) {
            list[i] = e;
            return true;
        }
    }
    false
}

/// `(int)(min(1.0, v) * 255.0)`
fn to_byte(v: f32) -> u32 {
    ((1.0f32.min(v) * F255) as i32 as u32) & 0xff
}

/// One light-transmission record: tint r, g, b, intensity, mix (the fifth float, always 0 in the feed).
type Filter = [f32; 5];
const NO_FILTER: Filter = [0.0; 5];
/// 0x1800784c0: the filter of an open edge or a stair: no tint, intensity 1.
const PASS: Filter = [0.0, 0.0, 0.0, 1.0, 0.0];

/// The filter step of 0x180004800 / 0x180005240 on a colour in 0..1.
fn filter(f: &Filter, c: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = c;
    if f[3] <= 0.0 {
        return c;
    }
    let m = b.max(g).max(r) * f[3];
    if 0.0 < f[0] || 0.0 < f[1] || 0.0 < f[2] {
        let k = f[4];
        [
            (f[0] * m).max(r * k),
            (m * f[1]).max(g * k),
            (m * f[2]).max(b * k),
        ]
    } else {
        [f[3] * r, f[3] * g, f[3] * b]
    }
}

/// Everything the passes keep per square.
#[derive(Clone, Default)]
struct Node {
    key: Key,
    /// W NW N NE E SE S SW up down: indices of the neighbours inside the window (+0x28.. +0x70)
    nb: [Option<usize>; 10],
    /// +0x20: bit 2 W, 0x40 E, 1 N, 0x10 S "open edge"
    open: u8,
    unbl: u8,
    up: bool,
    down: bool,
    open_air: bool,
    room: i64,
    trans: [Filter; 4],
    flags: u8,
    target: f32,
    la: Vec<Entry>,
    /// +0x18 (three bytes) and the sky flag
    c: [i32; 3],
    dark: f32,
    /// +0x100..102: the final colour; +3..5 and +6..8 of 0x180004010
    col: [i32; 3],
    c35: [i32; 3],
    c68: [i32; 3],
    tmp: [u32; 8],
    corner: [u32; 8],
}

const W: usize = 0;
const NW: usize = 1;
const N: usize = 2;
const NE: usize = 3;
const E: usize = 4;
const SE: usize = 5;
const S: usize = 6;
const SW: usize = 7;
const UP: usize = 8;
const DOWN: usize = 9;

/// The sky colour of `stateEndFrame` (state +0x38) as the three bytes the DLL reads: byte 0, 1, 2.
fn sky_bytes(sky: i32) -> [i32; 3] {
    [sky & 0xff, (sky >> 8) & 0xff, (sky >> 16) & 0xff]
}

struct Pass {
    nodes: Vec<Node>,
    /// the player's level: the torch arrays are not modelled
    sky: [i32; 3],
}

impl Pass {
    /// 0x180009be0: the light step between two squares (3 per level).
    fn step_len(&self, a: usize, b: usize) -> f32 {
        let (ka, kb) = (self.nodes[a].key, self.nodes[b].key);
        let f = |v: i32| ((v as f32) + 0.5) as i32;
        let dz = (kb.2 - ka.2) * 3;
        let dy = f(kb.1) - f(ka.1);
        let dx = f(kb.0) - f(ka.0);
        ((dz * dz + dy * dy + dx * dx) as f32).sqrt()
    }

    /// 0x180004800: carry the light list of `a` into `b` through the filters `p5`, then `p6`. True when `b` changed.
    fn step_light(&mut self, a: usize, b: usize, p5: &Filter, p6: &Filter) -> bool {
        let step = self.step_len(a, b);
        let src = self.nodes[a].la.clone();
        let mut any = false;
        for e in src {
            let dist = step + e.dist;
            if dist <= e.radius as f32 + 0.01 {
                let c = [
                    (e.colour & 0xff) as f32 / F255,
                    ((e.colour >> 8) & 0xff) as f32 / F255,
                    ((e.colour >> 16) & 0xff) as f32 / F255,
                ];
                let c = filter(p6, filter(p5, c));
                let colour = to_byte(c[0])
                    | to_byte(c[1]) << 8
                    | to_byte(c[2]) << 16
                    | (e.colour >> 24) << 24;
                let n = Entry { dist, colour, ..e };
                any |= insert(&mut self.nodes[b].la, n);
            }
        }
        any
    }

    /// The edge filters of 0x180004d50 / 0x1800054e0 for one cardinal direction `d` (0 W, 1 N, 2 E, 3 S): the open edge
    /// bit, else the transmission of my side and the neighbour's opposite side. None = nothing passes.
    fn edge(&self, a: usize, b: usize, d: usize, bit: u8) -> Option<(Filter, Filter)> {
        let me = &self.nodes[a];
        if me.open & bit != 0 {
            return Some((PASS, NO_FILTER));
        }
        let mine = me.trans[d];
        let theirs = self.nodes[b].trans[(d + 2) & 3];
        if mine[3] <= 0.0 {
            if theirs[3] <= 0.0 {
                return None;
            }
            Some((theirs, NO_FILTER))
        } else {
            Some((mine, if 0.0 < theirs[3] { theirs } else { NO_FILTER }))
        }
    }

    /// 0x180004d50: spread the light list of `a` to its neighbours. Pushes the changed ones onto `out`.
    fn spread_light(&mut self, a: usize, out: &mut VecDeque<usize>) {
        // W, E, N, S (the order of the DLL), then the diagonals, up and down
        for (dir, d, bit) in [(W, 0, 0x04u8), (E, 2, 0x40), (N, 1, 0x01), (S, 3, 0x10)] {
            let Some(b) = self.nodes[a].nb[dir] else {
                continue;
            };
            if let Some((p5, p6)) = self.edge(a, b, d, bit) {
                if self.step_light(a, b, &p5, &p6) {
                    out.push_back(b);
                }
            }
        }
        for (dir, bit) in [(NW, 0x10u8), (NE, 0x20), (SE, 0x40), (SW, 0x80)] {
            if self.nodes[a].unbl & bit != 0 {
                if let Some(b) = self.nodes[a].nb[dir] {
                    if self.step_light(a, b, &PASS, &NO_FILTER) {
                        out.push_back(b);
                    }
                }
            }
        }
        if self.nodes[a].up {
            if let Some(b) = self.nodes[a].nb[UP] {
                if self.step_light(a, b, &PASS, &NO_FILTER) {
                    out.push_back(b);
                }
            }
        }
        if self.nodes[a].down {
            if let Some(b) = self.nodes[a].nb[DOWN] {
                if self.step_light(a, b, &PASS, &NO_FILTER) {
                    out.push_back(b);
                }
            }
        }
    }

    /// 0x180005150: the sky colour over an open edge or a stair loses 16 per step (32 between levels).
    fn sky_step(&mut self, a: usize, b: usize, out: &mut VecDeque<usize>) {
        let k = if self.nodes[a].key.2 == self.nodes[b].key.2 {
            1
        } else {
            2
        };
        let ca = self.nodes[a].c;
        let m = [ca[0] - 16 * k, ca[1] - 16 * k, ca[2] - 16 * k];
        let cb = self.nodes[b].c;
        if m[0] <= cb[0] && m[1] <= cb[1] && m[2] <= cb[2] {
            return;
        }
        self.nodes[b].c = [m[0].max(0), m[1].max(0), m[2].max(0)];
        out.push_back(b);
    }

    /// 0x180005240: the sky colour through a filtered edge (no loss of its own).
    fn sky_filter(
        &mut self,
        a: usize,
        b: usize,
        p5: &Filter,
        p6: &Filter,
        out: &mut VecDeque<usize>,
    ) {
        let ca = self.nodes[a].c;
        let c = [
            ca[0] as f32 / F255,
            ca[1] as f32 / F255,
            ca[2] as f32 / F255,
        ];
        let c = filter(p6, filter(p5, c));
        let cb = self.nodes[b].c;
        if c[0] * F255 <= cb[0] as f32 && c[1] * F255 <= cb[1] as f32 && c[2] * F255 <= cb[2] as f32
        {
            return;
        }
        self.nodes[b].c = [
            (c[0] * F255) as i32,
            (c[1] * F255) as i32,
            (c[2] * F255) as i32,
        ];
        out.push_back(b);
    }

    /// 0x1800054e0: spread the sky colour of `a`.
    fn spread_sky(&mut self, a: usize, out: &mut VecDeque<usize>) {
        for (dir, d, bit) in [(W, 0, 0x04u8), (E, 2, 0x40), (N, 1, 0x01), (S, 3, 0x10)] {
            let Some(b) = self.nodes[a].nb[dir] else {
                continue;
            };
            if self.nodes[a].open & bit != 0 {
                self.sky_step(a, b, out);
            } else if let Some((p5, p6)) = self.edge(a, b, d, bit) {
                self.sky_filter(a, b, &p5, &p6, out);
            }
        }
        // 0x18000580b: down, only from level 0 (z == 32), onto a square that is not open air or is in a room
        let n = &self.nodes[a];
        if n.down && n.key.2 == 32 {
            if let Some(b) = n.nb[DOWN] {
                let nb = &self.nodes[b];
                if !nb.open_air || nb.room != -1 {
                    self.sky_step(a, b, out);
                }
            }
        }
    }

    /// 0x180008650: the sky and light floods.
    fn flood(&mut self, order_desc: &[usize], columns: &[Vec<usize>]) {
        for n in &mut self.nodes {
            n.c = [0; 3];
        }
        // the squares that carry a light entry at their own position seed the light flood
        let mut seeds = Vec::new();
        for &i in order_desc {
            let n = &self.nodes[i];
            if n.la.iter().any(|e| (e.x, e.y, e.z) == n.key) {
                seeds.push(i);
            }
        }
        // sky: per column, from the top level down, while the squares are open air outside rooms
        let mut sky_seeds = Vec::new();
        for col in columns {
            for &i in col {
                let n = &self.nodes[i];
                if !n.open_air || n.room != -1 {
                    break;
                }
                self.nodes[i].c = self.sky;
                sky_seeds.push(i);
            }
        }
        for &s in &sky_seeds {
            let mut q = VecDeque::new();
            self.spread_sky(s, &mut q);
            while let Some(a) = q.pop_front() {
                self.spread_sky(a, &mut q);
            }
        }
        for &s in &seeds {
            let mut q = VecDeque::new();
            self.spread_light(s, &mut q);
            while let Some(a) = q.pop_front() {
                self.spread_light(a, &mut q);
            }
        }
    }

    /// 0x180003970: the colour of one square and its dark multiplier.
    fn colour(&mut self, i: usize) {
        let n = &self.nodes[i];
        let own = n.target;
        let mut sum = own;
        let mut cnt = 1i32;
        // W, N, E, S through +0x1c bits 1, 2, 4, 8
        for (dir, bit) in [(W, 1u8), (N, 2), (E, 4), (S, 8)] {
            if n.unbl & bit != 0 {
                if let Some(b) = n.nb[dir] {
                    let t = self.nodes[b].target;
                    if own < t {
                        if self.nodes[b].flags & 1 != 0 {
                            sum += t;
                        }
                        cnt += 1;
                    }
                }
            }
        }
        let dark = sum / cnt as f32;
        let mut ch = n.c;
        if n.open_air {
            for k in 0..3 {
                ch[k] = ch[k].max(self.sky[k]);
            }
        }
        for e in &n.la {
            let f = 1.0 - e.dist / e.radius as f32;
            let v = [
                e.colour & 0xff,
                (e.colour >> 8) & 0xff,
                (e.colour >> 16) & 0xff,
            ];
            for k in 0..3 {
                ch[k] = ch[k].max((v[k] as f32 * f) as i32);
            }
        }
        for c in &mut ch {
            *c = (*c).min(255);
        }
        let out = |c: i32| ((1.0f32).min((c as f32 / F255) * dark) * F255) as i32 as u8 as i32;
        let n = &mut self.nodes[i];
        n.col = [out(ch[0]), out(ch[1]), out(ch[2])];
        n.dark = dark;
    }

    /// 0x180004010: the colour of the square, maxed with the square below (+3..5) and above (+6..8).
    fn blend(&mut self, i: usize) {
        let base = self.nodes[i].col;
        let mut a = base;
        let mut b = base;
        if self.nodes[i].down {
            if let Some(d) = self.nodes[i].nb[DOWN] {
                let o = self.nodes[d].col;
                for k in 0..3 {
                    a[k] = a[k].max(o[k]);
                }
            }
        }
        if self.nodes[i].up {
            if let Some(u) = self.nodes[i].nb[UP] {
                let o = self.nodes[u].col;
                for k in 0..3 {
                    b[k] = b[k].max(o[k]);
                }
            }
        }
        let n = &mut self.nodes[i];
        n.c35 = a;
        n.c68 = b;
    }

    /// The seven neighbours of 0x1800090d0 in the order the corner calls use: NW, N, NE, E, SE, S, SW, W.
    fn ring(&self, i: usize) -> [Option<usize>; 8] {
        let n = &self.nodes[i];
        let diag = |bit: u8, dir: usize| if n.unbl & bit != 0 { n.nb[dir] } else { None };
        let card = |bit: u8, dir: usize| if n.open & bit != 0 { n.nb[dir] } else { None };
        [
            diag(0x10, NW),
            card(0x01, N),
            diag(0x20, NE),
            card(0x40, E),
            diag(0x40, SE),
            card(0x10, S),
            diag(0x80, SW),
            card(0x04, W),
        ]
    }

    /// 0x1800090d0 + 0x180008440: the eight intermediate corner colours of one square.
    fn corners_init(&mut self, i: usize) {
        let [nw, n, ne, e, se, s, sw, w] = self.ring(i);
        let calls = [(nw, n, w), (ne, n, e), (se, s, e), (sw, s, w)];
        let mut t = [0u32; 8];
        for k in 0..8 {
            let (a, b, c) = calls[k & 3];
            let pick = |n: &Node| if k < 4 { n.c35 } else { n.c68 };
            let mut m = [0i32; 3];
            for nb in [a, b, c].into_iter().flatten().chain(std::iter::once(i)) {
                let v = pick(&self.nodes[nb]);
                for j in 0..3 {
                    m[j] = m[j].max(v[j]);
                }
            }
            t[k] = 0xFF00_0000 | (m[2] as u32) << 16 | (m[1] as u32) << 8 | m[0] as u32;
        }
        self.nodes[i].tmp = t;
    }

    /// The (neighbour, array index) lists of 0x180009370 / 0x180009950 for corner `k`.
    fn corner_sources(&self, i: usize) -> [([Option<usize>; 3], [usize; 3], usize); 8] {
        let [nw, n, ne, e, se, s, sw, w] = self.ring(i);
        [
            ([nw, n, w], [2, 3, 1], 0),
            ([ne, n, e], [3, 2, 0], 1),
            ([se, s, e], [0, 1, 3], 2),
            ([sw, s, w], [1, 0, 2], 3),
            ([nw, n, w], [6, 7, 5], 4),
            ([ne, n, e], [7, 6, 4], 5),
            ([se, s, e], [4, 5, 7], 6),
            ([sw, s, w], [5, 4, 6], 7),
        ]
    }

    fn corner_max(
        &self,
        i: usize,
        nbs: &[Option<usize>; 3],
        idx: &[usize; 3],
        own: usize,
    ) -> [u32; 3] {
        let unpack = |v: u32| [v & 0xff, (v >> 8) & 0xff, (v >> 16) & 0xff];
        let mut m = [0u32; 3];
        for (nb, ix) in nbs.iter().zip(idx) {
            if let Some(b) = nb {
                let v = unpack(self.nodes[*b].tmp[*ix]);
                for j in 0..3 {
                    m[j] = m[j].max(v[j]);
                }
            }
        }
        let v = unpack(self.nodes[i].tmp[own]);
        for j in 0..3 {
            m[j] = m[j].max(v[j]);
        }
        m
    }

    /// 0x1800082d0 (in place): the intermediate corners take the maximum of the neighbours' corners.
    fn corners_max(&mut self, i: usize) {
        for (nbs, idx, own) in self.corner_sources(i) {
            // 0x1800082d0 starts from the square's own value, then the three neighbours, then the own one again
            let m = self.corner_max(i, &nbs, &idx, own);
            self.nodes[i].tmp[own] = 0xFF00_0000 | m[2] << 16 | m[1] << 8 | m[0];
        }
    }

    /// 0x1800080d0: the final corner colours.
    fn corners_final(&mut self, i: usize) {
        for (nbs, idx, own) in self.corner_sources(i) {
            let m = self.corner_max(i, &nbs, &idx, own);
            self.nodes[i].corner[own] =
                0xFF00_0000 | m[2].min(255) << 16 | m[1].min(255) << 8 | m[0].min(255);
        }
    }
}

/// One square of `getSquareLighting` (0x1800140d0): 43 ints.
fn assemble(n: &Node) -> [i32; 43] {
    let mut o = [0i32; 43];
    o[0] = (n.flags & 7) as i32;
    o[1] = n.col[2] << 16 | n.col[1] << 8 | n.col[0];
    o[2] = (n.dark as f64 * 100000.0) as i32;
    o[3] = (n.target as f64 * 100000.0) as i32;
    o[4] = n.c[0] | n.c[1] << 8 | n.c[2] << 16;
    for k in 0..8 {
        o[5 + k] = n.corner[k] as i32;
    }
    o[13] = n.la.len().min(5) as i32;
    for (k, e) in n.la.iter().take(5).enumerate() {
        // the fifth light's colour is int 43: the 43 ints kept here (what the probe prints) stop before it
        let b = 14 + 6 * k;
        for (j, v) in [e.id, e.x, e.y, e.z, e.radius as i32, e.colour as i32].into_iter().enumerate() {
            if let Some(slot) = o.get_mut(b + j) {
                *slot = v;
            }
        }
    }
    o
}

/// The fully dirty colour pass of 0x180009c30 over a window whose vision pass has just run: the 43 ints
/// `getSquareLighting` returns for every square (see the module doc for what the bank swap changes).
pub fn colour_pass(
    st: &LightingState,
    lights: &[GlobalLight],
    room_lights: &[RoomLight],
    sky: i32,
) -> HashMap<Key, [i32; 43]> {
    // the squares in stage order: chunk rows, chunk columns, level ascending, x-major inside a chunk
    let mut keys: Vec<Key> = st.squares.keys().copied().collect();
    let order_key = |k: &Key| {
        (
            k.1.div_euclid(8),
            k.0.div_euclid(8),
            k.2,
            k.0.rem_euclid(8),
            k.1.rem_euclid(8),
        )
    };
    keys.sort_by_key(order_key);
    let idx: HashMap<Key, usize> = keys.iter().enumerate().map(|(i, k)| (*k, i)).collect();
    let get = |x: i32, y: i32, z: i32| -> Option<usize> {
        if x < st.xmin || y < st.ymin || x >= st.xmin + st.width || y >= st.ymin + st.width {
            return None;
        }
        idx.get(&(x, y, z)).copied()
    };
    let mut nodes = Vec::with_capacity(keys.len());
    for k in &keys {
        let s = &st.squares[k];
        let c = &s.colour;
        let mut n = Node {
            key: *k,
            unbl: c.vision_unblocked,
            up: c.can_go_up,
            down: c.can_go_down,
            open_air: c.open_air,
            room: s.room_id,
            trans: c.transmission,
            flags: s.flags,
            target: s.target,
            ..Node::default()
        };
        let (x, y, z) = *k;
        n.nb = [
            get(x - 1, y, z),
            get(x - 1, y - 1, z),
            get(x, y - 1, z),
            get(x + 1, y - 1, z),
            get(x + 1, y, z),
            get(x + 1, y + 1, z),
            get(x, y + 1, z),
            get(x - 1, y + 1, z),
            get(x, y, z + 1),
            get(x, y, z - 1),
        ];
        nodes.push(n);
    }
    // 0x180005d80: the open-edge mask, from my vision bits and the neighbour's opposite bits
    for i in 0..nodes.len() {
        let mut open = 0u8;
        for (dir, mine, theirs, bit) in [
            (W, 1u8, 4u8, 0x04u8),
            (E, 4, 1, 0x40),
            (N, 2, 8, 0x01),
            (S, 8, 2, 0x10),
        ] {
            let a = nodes[i].unbl & mine != 0;
            let b = nodes[i].nb[dir].is_some_and(|j| nodes[j].unbl & theirs != 0);
            if a || b {
                open |= bit;
            }
        }
        nodes[i].open = open;
    }
    // 0x18000eda0 first runs 0x180001cf0 over the room lights, then 0x18000c010 over the point lights
    for l in room_lights.iter().filter(|l| l.active) {
        // 0x180001cf0: the rectangle widened by 7 must touch the window
        let (xmax, ymax) = (st.xmin + st.width, st.ymin + st.width);
        if !(l.x - 7 < xmax && st.xmin < l.width + l.x + 7 && l.y - 7 < ymax && st.ymin < l.height + l.y + 7) {
            continue;
        }
        for y in l.y.max(st.ymin)..(l.y + l.height).min(ymax) {
            for x in l.x.max(st.xmin)..(l.x + l.width).min(xmax) {
                let Some(&i) = idx.get(&(x, y, l.z)) else {
                    continue;
                };
                let e = Entry {
                    id: l.id,
                    x,
                    y,
                    z: l.z,
                    radius: ROOM_LIGHT_RADIUS,
                    colour: ROOM_LIGHT_COLOUR,
                    dist: 0.0,
                };
                insert(&mut nodes[i].la, e);
            }
        }
    }
    // point lights go into the list of their own square (0x18000c010)
    for l in lights.iter().filter(|l| l.active) {
        let Some(&i) = idx.get(&(l.x, l.y, l.z)) else {
            continue;
        };
        if l.x < st.xmin || l.y < st.ymin || l.x >= st.xmin + st.width || l.y >= st.ymin + st.width
        {
            continue;
        }
        let e = Entry {
            id: l.id,
            x: l.x,
            y: l.y,
            z: l.z,
            radius: l.radius as u8,
            colour: to_byte(l.r) | to_byte(l.g) << 8 | to_byte(l.b) << 16,
            dist: 0.0,
        };
        insert(&mut nodes[i].la, e);
    }
    // scan orders of 0x180008650: levels descending inside a chunk for the seeds, columns for the sky
    let mut desc: Vec<usize> = (0..nodes.len()).collect();
    desc.sort_by_key(|&i| {
        let k = nodes[i].key;
        let (cy, cx, z, lx, ly) = order_key(&k);
        // the chunk's square array is indexed y + x * 8 and the scan runs the index u as (u >> 3) + (u & 7) * 8: y outer
        (cy, cx, -z, ly, lx)
    });
    let mut cols: Vec<Vec<usize>> = Vec::new();
    {
        let mut by_col: Vec<usize> = (0..nodes.len()).collect();
        by_col.sort_by_key(|&i| {
            let (cy, cx, z, lx, ly) = order_key(&nodes[i].key);
            (cy, cx, ly, lx, -z)
        });
        let mut last = None;
        for i in by_col {
            let k = nodes[i].key;
            let col = (k.0, k.1);
            if last != Some(col) {
                cols.push(Vec::new());
                last = Some(col);
            }
            if let Some(c) = cols.last_mut() {
                c.push(i);
            }
        }
    }
    let mut p = Pass {
        nodes,
        sky: sky_bytes(sky),
    };
    p.flood(&desc, &cols);
    for i in 0..p.nodes.len() {
        p.colour(i);
    }
    for i in 0..p.nodes.len() {
        p.blend(i);
    }
    for i in 0..p.nodes.len() {
        p.corners_init(i);
    }
    for i in 0..p.nodes.len() {
        p.corners_max(i);
    }
    for i in 0..p.nodes.len() {
        p.corners_final(i);
    }
    p.nodes.iter().map(|n| (n.key, assemble(n))).collect()
}

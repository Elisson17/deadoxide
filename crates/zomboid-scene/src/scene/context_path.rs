//! Conservative same-level, resident-square contextual walking.
//! Uses the original standability and actual movement collision port; no
//! automatic door opening, climb, stairs, vehicles or unloaded shortcuts.
use super::{DoorOutcome, DoorTarget, GetSquare, IsoDirections, IsoFlagType, Mover, Scene};
use std::collections::{HashMap, VecDeque};
type Square = (i32, i32, i32);

impl Scene {
    pub fn context_standable(&self, p: Square) -> bool {
        let Some(st) = self.state.as_ref() else {
            return false;
        };
        let Some(s) = st.get_grid_square(p.0, p.1, p.2) else {
            return false;
        };
        if !s.has(IsoFlagType::solidfloor)
            || s.get_floor(&st.world.sprites).is_none()
            || s.has_stairs()
            || s.get_sloped_surface_direction(&st.world.alias).is_some()
            || [
                IsoFlagType::water,
                IsoFlagType::FloorHeightOneThird,
                IsoFlagType::FloorHeightTwoThirds,
            ]
            .into_iter()
            .any(|f| s.has(f))
        {
            return false;
        }
        if st.vehicle_obstruction.context_blocked(st, p) != Ok(false) {
            return false;
        }
        zomboid_engine::zombie::pathfind::line_clear_collide_main::can_stand_at_old(
            st,
            &st.world.alias,
            p.0 as f32 + 0.5,
            p.1 as f32 + 0.5,
            p.2 as f32,
            16,
        ) == Ok(true)
    }

    /// Validate a cardinal centre-to-centre link against both original
    /// square edge tests and substeps of IsoMovingObject.postupdate.
    pub fn context_path_edge(&self, a: Square, b: Square) -> bool {
        if a.2 != b.2
            || a.0.abs_diff(b.0) + a.1.abs_diff(b.1) != 1
            || !self.context_standable(a)
            || !self.context_standable(b)
        {
            return false;
        }
        let st = self.state.as_ref().unwrap();
        let sa = st.get_grid_square(a.0, a.1, a.2).unwrap();
        let sb = st.get_grid_square(b.0, b.1, b.2).unwrap();
        if sa.is_blocked_to(sb, st) || sb.is_blocked_to(sa, st) || sa.is_window_to(sb, st) {
            return false;
        }
        let mut m = Mover {
            x: a.0 as f32 + 0.5,
            y: a.1 as f32 + 0.5,
            z: a.2 as f32,
        };
        let dx = (b.0 - a.0) as f32 * 0.25;
        let dy = (b.1 - a.1) as f32 * 0.25;
        for _ in 0..4 {
            let x = m.x + dx;
            let y = m.y + dy;
            self.move_character(&mut m, dx, dy);
            if (m.x - x).abs() > 0.001 || (m.y - y).abs() > 0.001 || m.z != a.2 as f32 {
                return false;
            }
        }
        true
    }

    /// Breadth-first shortest cardinal route through actual admitted resident
    /// collision links. Path excludes the start, includes the destination.
    /// Strict local bound intentionally excludes the unported navmesh planner.
    pub fn context_path(&self, start: Square, goal: Square) -> Result<Vec<Square>, String> {
        self.path_over(start, goal, |a, b| self.context_path_edge(a, b))
    }

    /// The same for a script's walk (PathFindBehavior2), which also goes through the closed doors the character can
    /// open. The original also walks up to a locked door and stops there; here it is a wall.
    pub fn walk_path(
        &self,
        start: Square,
        goal: Square,
        keys: &[i32],
    ) -> Result<Vec<Square>, String> {
        self.path_over(start, goal, |a, b| {
            self.context_path_edge(a, b)
                || (self.context_standable(b) && self.closed_door_between(a, b, keys).is_some())
        })
    }

    /// The closed door between two neighbours that opens from `a`.
    pub fn closed_door_between(&self, a: Square, b: Square, keys: &[i32]) -> Option<DoorTarget> {
        let dir = match (b.0 - a.0, b.1 - a.1) {
            (0, -1) => IsoDirections::N,
            (-1, 0) => IsoDirections::W,
            (0, 1) => IsoDirections::S,
            (1, 0) => IsoDirections::E,
            _ => return None,
        };
        let door = self.door_in_direction_with_keys(a, dir, keys).ok()??;
        (!door.open && door.outcome == DoorOutcome::Toggle).then_some(door)
    }

    fn path_over(
        &self,
        start: Square,
        goal: Square,
        passes: impl Fn(Square, Square) -> bool,
    ) -> Result<Vec<Square>, String> {
        if start.2 != goal.2
            || start.0.abs_diff(goal.0) > 12
            || start.1.abs_diff(goal.1) > 12
            || !self.context_standable(start)
            || !self.context_standable(goal)
        {
            return Err("context approach outside resident walking scope".into());
        }
        let mut prev = HashMap::from([(start, start)]);
        let mut queue = VecDeque::from([start]);
        while let Some(p) = queue.pop_front() {
            if p == goal {
                let mut path = Vec::new();
                let mut q = p;
                while q != start {
                    path.push(q);
                    q = prev[&q];
                }
                path.reverse();
                return Ok(path);
            }
            for (dx, dy) in [(0, -1), (-1, 0), (0, 1), (1, 0)] {
                let (Some(x), Some(y)) = (p.0.checked_add(dx), p.1.checked_add(dy)) else {
                    continue;
                };
                let q = (x, y, p.2);
                if x.abs_diff(start.0) > 12 || y.abs_diff(start.1) > 12 || prev.contains_key(&q) {
                    continue;
                }
                if passes(p, q) {
                    prev.insert(q, p);
                    queue.push_back(q);
                }
            }
        }
        Err("no resident collision-clear path to context target".into())
    }
}

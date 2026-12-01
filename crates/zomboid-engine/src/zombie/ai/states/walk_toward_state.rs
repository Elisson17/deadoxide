//! zombie.ai.states.WalkTowardState
use crate::zombie::characters::iso_zombie::{IsoZombie, ZombieWorld};
use crate::zombie::characters::iso_zombie_sp::SpRead;
use crate::zombie::iso::iso_grid_square::GetSquare;
use crate::zombie::core::math::pz_math;
use crate::zombie::iso::vector2::Vector2;

/// IsoUtils.DistanceTo(fromX, fromY, toX, toY): `(float) Math.sqrt(Math.pow(dx, 2.0) + Math.pow(dy, 2.0))`.
fn distance_to(from_x: f32, from_y: f32, to_x: f32, to_y: f32) -> f32 {
    let dx = f64::from(to_x - from_x);
    let dy = f64::from(to_y - from_y);
    (dx * dx + dy * dy).sqrt() as f32
}

impl IsoZombie {
    pub fn enable_live_pathfinding(&mut self){self.path.live_enabled=true;}

    /// On admitted spottedNew success, record last seen tile regardless of
    /// repath delay. Host owns the source's allowRepathDelay / Rand.Next(5)
    /// spotting gate and calls request_live_player_path only when admitted.
    pub fn record_live_path_observation(&mut self,player:[f32;3]){
        self.path.live_last_seen=Some(player.map(pz_math::fastfloor));
    }

    pub fn request_live_player_path(&mut self,world:&ZombieWorld,squares:&dyn GetSquare,player:[f32;3])->Result<(),String>{
        if !self.path.live_enabled{return Err("live pathfinding not enabled".into());}
        let sp=world.sp.as_ref().ok_or("live player path requires single-player world")?;
        let rd=SpRead::new(squares,sp);
        self.record_live_path_observation(player);
        let m=&self.character.moving;
        if !player.iter().all(|v|v.is_finite()) || pz_math::fastfloor(m.z)!=pz_math::fastfloor(player[2])
            || !sp.has_chunk_for_square(pz_math::fastfloor(player[0]),pz_math::fastfloor(player[1])){
            return Err("live player path requires resident same-level target".into());
        }
        self.path.path_to_character((m.x,m.y,m.z),player);
        self.path_to_aux(player[0],player[1],player[2],&rd)?;
        rd.check()
    }

    pub(crate) fn path_to_last_seen_live(&mut self,rd:&SpRead)->Result<bool,String>{
        let Some([x,y,z])=self.path.live_last_seen else{return Ok(false);};
        let (tx,ty,tz)=(x as f32+0.5,y as f32+0.5,z as f32);
        if self.path.is_target_location(tx,ty,tz){return Ok(false);}
        let m=&self.character.moving;
        self.path.path_to_location((m.x,m.y,m.z),x,y,z);
        self.path_to_aux(tx,ty,tz,rd)?;
        Ok(true)
    }

    /// zombie.ai.states.WalkTowardState.enter: the state's params (`IGNORE_OFFSET` false the first time; one that is
    /// true compares against the wall clock, `Err`), `TICK_COUNT` 0, `walkingOnTheSpot.reset(x, y)`. (`isUseless()` is
    /// false for a zombie of this port; `getNetworkCharacterAI().extraUpdate()` is the network sync, UNKNOWN.)
    pub(crate) fn walk_toward_enter(&mut self) -> Result<(), String> {
        match self.sp.walk_toward_ignore_offset {
            None => self.sp.walk_toward_ignore_offset = Some(false),
            Some(true) if self.path.live_enabled => {
                // Java compares IGNORE_TIME against 3000 ms at enter.
                // The runtime's fixed 30 Hz simulation clock supplies this
                // elapsed interval, not a process-global wall clock.
                if self.path.live_ticks.saturating_sub(self.path.live_ignore_offset_since)>90 {
                    self.sp.walk_toward_ignore_offset=Some(false);
                }
            },
            Some(true) => {
                return Err(
                    "WalkTowardState.enter: IGNORE_OFFSET is true and its age is the wall clock (not ported)"
                        .into(),
                )
            }
            Some(false) => {}
        }
        self.sp.walk_toward_tick_count = 0;
        let (x, y) = (self.character.moving.x, self.character.moving.y);
        self.path.walking_on_the_spot.reset(x, y);
        Ok(())
    }

    /// zombie.ai.states.WalkTowardState.execute for a zombie that has no target or a target whose location is not
    /// known (`pathToCharacter` and the vehicle branches are not ported: `Err`). The zombie never collides here: its
    /// movement is not ported (UNKNOWN), so `isCollidedThisFrame()` and `isCollidedWithVehicle()` are false.
    pub(crate) fn walk_toward_execute(
        &mut self,
        world: &ZombieWorld,
        rd: &SpRead,
    ) -> Result<(), String> {
        if !self.crawling {
            self.sp_set_bool("bOnFloor", false)?;
        }
        if self.sp.target {
            if self.is_target_location_known() {
                if !self.path.live_enabled{return Err("WalkTowardState.execute: pathToCharacter is not ported".into());}
                let m=&self.character.moving;
                let p=&rd.world.player;
                self.path.path_to_character((m.x,m.y,m.z),[p.x,p.y,p.z]);
            } else if self.sp.last_target_seen_x != -1 {
                if !self.path.live_enabled{return Err("WalkTowardState.execute: pathing to the last seen location is not ported".into());}
                self.path_to_last_seen_live(rd)?;
            }
        }
        let (mx, my, mz) = (
            self.character.moving.x,
            self.character.moving.y,
            self.character.moving.z,
        );
        // owner.getPathTargetX() == fastfloor(x) && owner.getPathTargetY() == fastfloor(y)
        if pz_math::fastfloor(self.path.target_x) == pz_math::fastfloor(mx)
            && pz_math::fastfloor(self.path.target_y) == pz_math::fastfloor(my)
        {
            if !self.sp.target {
                self.sp_set_bool("bPathfind", false)?;
                self.sp_set_bool("bMoving", false)?;
                return Ok(());
            }
            // the target's z is the player stand-in's
            if pz_math::fastfloor(rd.world.player.z) != pz_math::fastfloor(mz) {
                self.sp_set_bool("bPathfind", true)?;
                self.sp_set_bool("bMoving", false)?;
                return Ok(());
            }
        }
        if self.path.live_enabled && self.sp.collided_this_frame {
            // WalkTowardState: first retry without the crowd offset; if the
            // actual line is blocked, request PolygonalMap2 to route around it.
            let tx=self.path.target_x; let ty=self.path.target_y;
            let clear=if self.sp.walk_toward_ignore_offset==Some(false){
                self.sp.walk_toward_ignore_offset=Some(true);
                self.path.live_ignore_offset_since=self.path.live_ticks;
                !crate::zombie::pathfind::line_clear_collide_main::is_not_clear_old(rd.squares,&rd.world.alias,mx,my,tx,ty,pz_math::fastfloor(mz),3)?
            }else{false};
            if !clear {
                self.allow_repath_delay=0.0;
                let (x,y,z)=(pz_math::fastfloor(tx),pz_math::fastfloor(ty),pz_math::fastfloor(self.path.target_z));
                self.path.path_to_location((mx,my,mz),x,y,z);
                self.sp_set_bool("bPathfind",true)?;
                self.sp_set_bool("bMoving",false)?;
                return Ok(());
            }
        }
        let target_x = self.path.target_x;
        let target_y = self.path.target_y;
        let mut temp = Vector2::new(target_x - mx, target_y - my);
        let dist = temp.get_length();
        if dist < 0.25f32 {
            if !self.path.live_enabled{return Err("WalkTowardState.execute: arriving within 0.25 of the target (setNextX/setNextY are not modelled)".into());}
            // Java snaps both current and next XY, then stops bMoving.
            self.character.moving.x=target_x;
            self.character.moving.y=target_y;
            self.sp.next_x=target_x;
            self.sp.next_y=target_y;
            self.sp_set_bool("bPathfind",false)?;
            self.sp_set_bool("bMoving",false)?;
            return Ok(());
        }
        if dist < 0.025f32 {
            self.sp_set_bool("bPathfind", false)?;
            self.sp_set_bool("bMoving", false)?;
        } else {
            // !GameServer.server && !crawling && IGNORE_OFFSET == FALSE
            if !self.crawling && self.sp.walk_toward_ignore_offset == Some(false) {
                let dist_scale = (dist / 2.0f32).min(4.0f32);
                // (zomb.getID() + zomb.zombieId) % 20 / 10.0F - 1.0F
                let x =
                    ((rd.world.zombie_object_id + self.zombie_id) % 20) as f32 / 10.0f32 - 1.0f32;
                let y = x;
                let (px, py) = (self.character.moving.x, self.character.moving.y);
                if distance_to(px, py, target_x + x * dist_scale, target_y + y * dist_scale) < dist
                {
                    temp.x = target_x + x * dist_scale - px;
                    temp.y = target_y + y * dist_scale - py;
                }
            }
            self.running = false;
            temp.normalize();
            if self.crawling {
                return Err(
                    "WalkTowardState.execute: a crawler's turn direction is not ported".into(),
                );
            }
            // setDir(IsoDirections.fromAngle(temp)), then setForwardDirection(temp)
            self.character.set_forward_direction(temp.x, temp.y)?;
            let (px, py) = (self.character.moving.x, self.character.moving.y);
            if !self.sp.is_turning
                && self.path.walking_on_the_spot.check(
                    px,
                    py,
                    world.multiplier,
                    world.thirty_fps_multiplier(),
                )
            {
                self.sp_set_bool("bMoving", false)?;
            }
            // (tick 2: the zombie state audio parameter, no game state)
            self.sp.walk_toward_tick_count += 1;
        }
        Ok(())
    }

    /// zombie.ai.states.WalkTowardState.exit: `bMoving` false (`extraUpdate()` is the network sync, UNKNOWN).
    pub(crate) fn walk_toward_exit(&mut self) -> Result<(), String> {
        self.sp_set_bool("bMoving", false)
    }
}

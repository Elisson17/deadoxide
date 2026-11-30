//! Live-map collision diagnostics. Fixture selection uses resident tile facts
//! and the ordinary static mover, never inserts fake world geometry.
use crate::desktop_player::DesktopPlayer;
use std::path::Path;
use zomboid_engine::zombie::iso::iso_directions::IsoDirections;
use zomboid_scene::{scene::{Scene,MovingObject},sim::{Player,Zombie,GameClock}};

fn keys_for(dir:IsoDirections)->[bool;4]{
    match dir{
        IsoDirections::N=>[true,false,false,true],
        IsoDirections::S=>[false,true,true,false],
        IsoDirections::W=>[true,false,true,false],
        IsoDirections::E=>[false,true,false,true],
        _=>unreachable!("cardinal fixture"),
    }
}

pub fn run(root:&Path,scene:&Scene,clock:Option<&GameClock>)->anyhow::Result<()>{
    let st=scene.state.as_ref().ok_or_else(||anyhow::anyhow!("no resident map"))?;
    let mut wall=None;
    let mut clear=None;
    let mut tree=None;
    let mut sprint_lane=None;
    for ch in &st.chunks{
        for i in 0..64{
            let Some(sq)=ch.get_grid_square(i%8,i/8,0) else{continue;};
            let at=(sq.x,sq.y,sq.z);
            let Some(t)=scene.player_terrain(at)else{continue;};
            let Some(_)=sq.get_floor(&st.world.sprites)else{continue;};
            if scene.collision.blocked(sq.x,sq.y,sq.z)||sq.has_stairs(){continue;}
            let p=Player{x:sq.x as f32+0.5,y:sq.y as f32+0.5,z:sq.z};
            if t.in_trees_no_bush&&t.tree_slow_factor.is_some()&&tree.is_none(){tree=Some(p);}
            if t.in_trees{continue;}
            if clear.is_none()&&[IsoDirections::N,IsoDirections::S,IsoDirections::W,IsoDirections::E].into_iter().all(|d|
                !scene.test_collide_adjacent(at,d.dx(),d.dy(),0)&&!scene.collision.blocked(sq.x+d.dx(),sq.y+d.dy(),0)){
                clear=Some(p);
            }
            if sprint_lane.is_none() {
                for d in [IsoDirections::N,IsoDirections::S,IsoDirections::W,IsoDirections::E] {
                    let clear_lane=(0..8).all(|n|{
                        let x=sq.x+d.dx()*n;let y=sq.y+d.dy()*n;
                        scene.player_terrain((x,y,0)).is_some_and(|t|!t.in_trees)
                            && !scene.collision.blocked(x,y,0)
                            && !scene.test_collide_adjacent((x,y,0),d.dx(),d.dy(),0)
                    });
                    if clear_lane{sprint_lane=Some((p,d));break;}
                }
            }
            if wall.is_none(){
                for dir in [IsoDirections::N,IsoDirections::W,IsoDirections::S,IsoDirections::E]{
                    let mut m=MovingObject::new(p.x,p.y,p.z as f32,Some(at));
                    m.nx+=dir.dx() as f32*0.3;
                    m.ny+=dir.dy() as f32*0.3;
                    scene.postupdate_for(&mut m,true);
                    let c=scene.player_wall_contact(&m,dir);
                    if c.valid(dir)&&c.door_north.is_none(){wall=Some((p,dir));break;}
                }
            }
        }
        if wall.is_some()&&clear.is_some()&&tree.is_some()&&sprint_lane.is_some(){break;}
    }
    let p=clear.ok_or_else(||anyhow::anyhow!("no clear character contact fixture"))?;
    {
        let mut player=DesktopPlayer::new(root,scene,p,clock).map_err(anyhow::Error::msg)?;
        let before=player.position();
        let mut zombie=Zombie::new(before.x+0.2,before.y,p.z,0.0);
        zombie.pending_move=Some([0.0,0.0]);
        player.tick_with_contacts(scene,[false;4],false,false,false,None,clock,std::slice::from_mut(&mut zombie),|_,_|{}).map_err(anyhow::Error::msg)?;
        anyhow::ensure!(player.position().x<before.x,"player was not separated from overlapping character");
        anyhow::ensure!(zombie.pending_move.is_some_and(|d|d[0]>0.0),"reciprocal character correction missing");
        println!("COLLISION CHARACTER OK {:?} -> {:?}, other correction {:?}",before,player.position(),zombie.pending_move);
    }
    let (p,dir)=sprint_lane.ok_or_else(||anyhow::anyhow!("no clear sprint contact lane"))?;
    {
        let mut player=DesktopPlayer::new(root,scene,p,clock).map_err(anyhow::Error::msg)?;
        player.controller.player.base.set_forward_iso_direction(dir).map_err(anyhow::Error::msg)?;
        for _ in 0..30 {player.tick(scene,[false;4],false,false,clock,|_,_|{}).map_err(anyhow::Error::msg)?;}
        for _ in 0..30 {player.tick(scene,keys_for(dir),true,true,clock,|_,_|{}).map_err(anyhow::Error::msg)?;}
        anyhow::ensure!(player.controller.player.is_sprinting()&&player.controller.player.running_time>0.5,
            "sprint contact fixture did not reach runningTime threshold");
        let pos=player.position();
        let mut zombie=Zombie::new(pos.x+dir.dx() as f32*0.25,pos.y+dir.dy() as f32*0.25,p.z,0.0);
        zombie.pending_move=Some([0.0,0.0]);
        player.tick_with_contacts(scene,keys_for(dir),true,true,false,None,clock,std::slice::from_mut(&mut zombie),|_,_|{}).map_err(anyhow::Error::msg)?;
        let mut saw_bump=false;
        let mut saw_getup=false;
        for tick in 0..300{
            let state=player.controller.action_state().to_ascii_lowercase();
            if state.starts_with("bumped")&&!saw_bump{
                println!("COLLISION SPRINT CHARACTER {tick} {:?}",player.controller.active_root_animations());saw_bump=true;
            }
            saw_getup|=state=="getup";
            if saw_bump&&state=="idle"{break;}
            player.tick(scene,[false;4],false,false,clock,|_,_|{}).map_err(|e|anyhow::anyhow!("sprint bump recovery {tick}: {e}"))?;
        }
        anyhow::ensure!(saw_bump&&saw_getup&&player.controller.action_state()=="idle","sprint character reaction incomplete");
        println!("COLLISION SPRINT CHARACTER OK");
    }
    let (p,dir)=wall.ok_or_else(||anyhow::anyhow!("no real wall impact fixture"))?;
    {
        let mut player=DesktopPlayer::new(root,scene,p,clock).map_err(anyhow::Error::msg)?;
        player.controller.player.base.set_forward_iso_direction(dir).map_err(anyhow::Error::msg)?;
        for _ in 0..45{player.tick(scene,[false;4],false,false,clock,|_,_|{}).map_err(anyhow::Error::msg)?;}
        let mut hit=false;
        let mut recovered=false;
        for tick in 0..240{
            let keys=if hit{[false;4]}else{keys_for(dir)};
            player.tick(scene,keys,!hit,!hit,clock,|_,_|{}).map_err(|e|anyhow::anyhow!("wall tick {tick}: {e}"))?;
            let state=player.controller.action_state();
            if !hit&&state.eq_ignore_ascii_case("collide"){
                println!("COLLISION WALL IMPACT {tick} at {:?}, clips {:?}",player.position(),player.controller.active_root_animations());
                hit=true;
            }
            if hit&&state=="idle"{recovered=true;break;}
        }
        anyhow::ensure!(hit&&recovered,"wall impact did not enter and leave original reaction (state {})",player.controller.action_state());
        println!("COLLISION WALL OK");
    }
    let p=tree.ok_or_else(||anyhow::anyhow!("no real tree fixture"))?;
    {
        let mut player=DesktopPlayer::new(root,scene,p,clock).map_err(anyhow::Error::msg)?;
        let mut saw=false;
        for tick in 0..300{
            let keys=if saw{[false;4]}else{keys_for(IsoDirections::W)};
            player.tick(scene,keys,!saw,!saw,clock,|_,_|{}).map_err(|e|anyhow::anyhow!("tree tick {tick}: {e}"))?;
            let state=player.controller.action_state();
            if !saw&&state.starts_with("bumped"){
                println!("COLLISION TREE TRIP {tick} at {:?}, clips {:?}",player.position(),player.controller.active_root_animations());saw=true;
            }
            if saw&&state=="idle"{break;}
        }
        anyhow::ensure!(saw&&player.controller.action_state()=="idle","tree trip did not recover, state {}",player.controller.action_state());
        println!("COLLISION TREE OK");
    }
    println!("COLLISION TRACE OK");
    Ok(())
}

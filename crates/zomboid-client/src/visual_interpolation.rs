//! Interpolate presentation only. Collision, interaction, streaming, RNG and
//! the original animation event state still advance at the fixed 30 Hz tick.
use crate::desktop_player::DesktopPlayer;
use zomboid_engine::zombie::core::skinnedmodel::animation::pose::SkeletonPose;
use zomboid_scene::scene::Mover;

pub struct VisualSample{
    pub position:Mover,
    pub angle:f32,
    pub pose:SkeletonPose,
    state:String,
}
impl VisualSample{
    pub fn capture(player:&DesktopPlayer)->Option<Self>{
        Some(Self{
            position:player.position(),angle:player.angle(),
            pose:player.controller.pose()?.clone(),state:player.controller.action_state(),
        })
    }
    pub fn interpolate(&self,player:&DesktopPlayer,alpha:f32)->Result<Option<Self>,String>{
        let p=player.position();
        let angle=player.angle();
        // State changes, turns that flip the skeleton, floor changes and
        // teleports must not blend across a discrete original event.
        let state=player.controller.action_state();
        let da=shortest_angle(self.angle,angle);
        if self.state!=state||self.position.z.floor()!=p.z.floor()
            ||(self.position.x-p.x).hypot(self.position.y-p.y)>0.75
            ||(self.position.z-p.z).abs()>0.5||da.abs()>std::f32::consts::FRAC_PI_2{
            return Ok(None);
        }
        let alpha=alpha.clamp(0.0,1.0);
        let lerp=|a:f32,b:f32|a+(b-a)*alpha;
        let current=player.controller.pose().ok_or("missing current visual pose")?;
        Ok(Some(Self{
            position:Mover{x:lerp(self.position.x,p.x),y:lerp(self.position.y,p.y),z:lerp(self.position.z,p.z)},
            angle:self.angle+da*alpha,
            pose:SkeletonPose::interpolate_render(player.skinning(),&self.pose,current,alpha)?,
            state,
        }))
    }
}
fn shortest_angle(a:f32,b:f32)->f32{
    let pi=std::f32::consts::PI;
    (b-a+pi).rem_euclid(2.0*pi)-pi
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn rotation_crosses_wrap_on_short_arc(){
        let d=shortest_angle(179f32.to_radians(),(-179f32).to_radians());
        assert!((d.to_degrees()-2.).abs()<0.001);
    }
}

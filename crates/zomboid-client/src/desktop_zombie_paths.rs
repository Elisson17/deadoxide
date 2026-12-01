//! Resident native PolygonalMap2 queue. The Java pathfind port consumes the
//! actual IsoChunk square bits/costs, not the legacy marker collision grid.
use std::collections::HashMap;
use zomboid_engine::zombie::{characters::iso_zombie::IsoZombie,pathfind::{
    path_map::{BitsContext,ChunkUpdateTask},polygonal_map2::PolygonalMap2,
}};
use zomboid_scene::scene::Scene;

pub struct ResidentZombiePaths {
    map:PolygonalMap2,
    revisions:HashMap<(i32,i32),u64>,
}

impl ResidentZombiePaths {
    pub fn new(scene:&Scene)->Result<Self,String>{
        let st=scene.state.as_ref().ok_or("resident zombie paths need native scene")?;
        let meta=&st.world.meta_grid;
        let width=meta.max_x-meta.min_x+1;
        let height=meta.max_y-meta.min_y+1;
        if width<=0||height<=0{return Err("invalid native metagrid bounds".into());}
        let mut paths=Self{map:PolygonalMap2::new(meta.min_x,meta.min_y,width,height),revisions:HashMap::new()};
        paths.refresh(scene)?;
        Ok(paths)
    }

    /// PolygonalMap2 chunk tasks + rebuild on native scene publication or
    /// interaction mutation. FBO revisions are also bumped on object edits
    /// and chunk eviction/reload. A conservative route invalidation avoids
    /// following an obsolete door/wall path after topology changes.
    fn refresh(&mut self,scene:&Scene)->Result<bool,String>{
        let st=scene.state.as_ref().ok_or("resident zombie paths need native scene")?;
        let mut current=HashMap::with_capacity(st.chunks.len());
        let mut changed=false;
        let cx=BitsContext{sm:&st.world.sprites,alias:&st.world.alias};
        for chunk in &st.chunks {
            let key=(chunk.wx,chunk.wy);
            let revision=scene.fbo_chunk_revision(key.0,key.1);
            current.insert(key,revision);
            if self.revisions.get(&key)!=Some(&revision) {
                self.map.map.execute_chunk_update(&ChunkUpdateTask::init(&cx,chunk));
                changed=true;
            }
        }
        for key in self.revisions.keys(){
            if !current.contains_key(key){self.map.map.chunks.remove(key);changed=true;}
        }
        self.revisions=current;
        if changed{self.map.mark_rebuild();}
        Ok(changed)
    }

    /// One shared queue pump for the whole scene, in actor-slot order. The
    /// original updateThread services up to two requests each invocation.
    /// Call once per simulation tick, never once per visible actor.
    pub fn service(&mut self,scene:&Scene,actors:&mut [Option<IsoZombie>])->Result<(),String>{
        let changed=self.refresh(scene)?;
        for actor in actors.iter_mut().flatten(){
            if changed {
                let m=&actor.character.moving;
                actor.path.invalidate_live_route((m.x,m.y,m.z));
            }
            actor.service_live_path_request(&mut self.map);
        }
        self.map.update_thread();
        for result in self.map.update_main(){
            // Requests can be cancelled/replaced or their actor evicted.
            // Stable map request ID prevents applying a stale answer to a
            // different actor that now occupies a reused slot.
            for actor in actors.iter_mut().flatten(){
                if actor.accept_live_path_result(&result){break;}
            }
        }
        Ok(())
    }
}

//! Authoritative scene handoff for native IsoZombie thump damage. The
//! WorldStreamer, not the render-side copy, owns the streamed chunks.
use super::{Scene, SceneState, IsoChunk, IsoGridSquare, GetSquare};
use std::collections::HashMap;
use zomboid_engine::zombie::characters::iso_zombie_thump::{LiveThumpBatch, SquaresMut};

/// Borrow the square store independently of the sprite definitions and alias
/// table. This also keeps the engine mutation independent of rendering.
struct ThumpSquares<'a> {
    chunks: &'a mut [IsoChunk],
    index: &'a HashMap<(i32,i32),usize>,
}

impl GetSquare for ThumpSquares<'_> {
    fn get_grid_square(&self,x:i32,y:i32,z:i32)->Option<&IsoGridSquare> {
        let i=*self.index.get(&(x.div_euclid(8),y.div_euclid(8)))?;
        self.chunks.get(i)?.get_grid_square(x.rem_euclid(8),y.rem_euclid(8),z)
    }
}
impl SquaresMut for ThumpSquares<'_> {
    fn get_grid_square_mut(&mut self,x:i32,y:i32,z:i32)->Option<&mut IsoGridSquare> {
        let i=*self.index.get(&(x.div_euclid(8),y.div_euclid(8)))?;
        self.chunks.get_mut(i)?.get_grid_square_mut(x.rem_euclid(8),y.rem_euclid(8),z)
    }
}

impl SceneState {
    fn apply_thump_batch(&mut self,batch:&LiveThumpBatch)->Result<(),String> {
        let mut squares=ThumpSquares { chunks:&mut self.chunks,index:&self.chunk_index };
        batch.apply(&mut squares,&self.world.sprites,&self.world.alias)
    }
}

impl Scene {
    /// Apply on the authoritative WorldStreamer and publish using its
    /// existing stream_snapshot path. The latter rebuilds collision, adjacent
    /// chunk presentations and FBO revisions in worker order. Callers must
    /// not speculatively mutate the presentation scene.
    pub fn apply_zombie_thump_batch_unrebuilt(&mut self,batch:&LiveThumpBatch)->Result<(),String> {
        if batch.is_empty() { return Ok(()); }
        let state=self.state.as_mut().ok_or("no authoritative thump scene")?;
        state.apply_thump_batch(batch)?;
        for at in batch.affected_squares() { self.touch_window_square(at); }
        Ok(())
    }

    /// Synchronous fixed-region scene path; no independently owned streamer.
    /// The streamed desktop must use the worker publication API instead.
    pub fn apply_zombie_thump_batch(&mut self,batch:&LiveThumpBatch)->Result<(),String> {
        if batch.is_empty() { return Ok(()); }
        self.apply_zombie_thump_batch_unrebuilt(batch)?;
        self.rebuild();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{load_streaming,StreamReport,StreamSnapshotCache};
    use zomboid_engine::zombie::characters::iso_zombie_thump::{LiveThumpChange,LiveThumpState,LiveThumpSquareIdentity,ThumpTarget};
    use zomboid_engine::zombie::iso::iso_object::ObjectKind;

    #[test]
    #[ignore = "requires original Project Zomboid 42.21 assets (PZ_ROOT)"]
    fn original_zombie_window_thump_publishes_scene_collision_and_fbo() -> Result<(),String> {
        let root=std::path::PathBuf::from(std::env::var_os("PZ_ROOT").ok_or("PZ_ROOT")?);
        let mut worker=load_streaming(&root,None,8280.5,11696.5,3,false).map_err(|e|e.to_string())?;
        let mut main=load_streaming(&root,None,8280.5,11696.5,3,false).map_err(|e|e.to_string())?;
        let mut cache=StreamSnapshotCache::default();
        main.accept_stream_snapshot(worker.stream_snapshot(&mut cache,StreamReport::default(),true).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
        let (_,_,target)=worker.find_window_aux_fixture().ok_or("no original smashable window fixture")?;
        let owner=target.square;
        let dest=target.span.1;
        let st=worker.state.as_ref().ok_or("worker scene missing")?;
        let sq=st.get_grid_square(owner.0,owner.1,owner.2).ok_or("window missing")?;
        let ObjectKind::IsoWindow(w)=&sq.objects[target.object_index].kind else {return Err("window replaced".into());};
        let before=LiveThumpState::Window {north:w.north,open:w.open,locked:w.locked,perma_locked:w.perma_locked,
            smashed:w.smashed,glass_removed:w.glass_removed,health:w.health,max_health:w.max_health};
        let mut after=before.clone();
        let LiveThumpState::Window{health,smashed,..}=&mut after else {unreachable!()};
        *health=0;*smashed=true;
        let identity=|at:(i32,i32,i32)|->Result<LiveThumpSquareIdentity,String>{
            let s=st.get_grid_square(at.0,at.1,at.2).ok_or("window neighbour missing")?;
            Ok(LiveThumpSquareIdentity {square:at,objects:s.objects.iter().map(|o|
                (o.kind.class_name().to_owned(),o.sprite.map(|r|st.world.sprites.sprite(r).id),o.special)).collect()})
        };
        let glass=if worker.window_smash_spawns_glass(target)? {vec![(dest,2)]}else{Vec::new()};
        let mut identities=vec![identity(owner)?];
        if dest!=owner&&!glass.is_empty(){identities.push(identity(dest)?);}
        let batch=LiveThumpBatch {changes:vec![LiveThumpChange{
            target:ThumpTarget{x:owner.0,y:owner.1,z:owner.2,index:target.object_index},before,after
        }],glass,identities};
        let revision=main.fbo_chunk_revision(owner.0.div_euclid(8),owner.1.div_euclid(8));
        worker.apply_zombie_thump_batch_unrebuilt(&batch)?;
        assert!(!main.observe_window(target)?.smashed);
        let snapshot=worker.stream_snapshot(&mut cache,StreamReport::default(),false).map_err(|e|e.to_string())?;
        main.accept_stream_snapshot(snapshot).map_err(|e|e.to_string())?;
        let after=main.observe_window(target)?;
        assert!(after.smashed && after.health==0);
        assert_eq!(main.has_floor_glass(dest),!batch.glass.is_empty());
        assert!(main.state.as_ref().unwrap().stream.as_ref().unwrap().dirty.contains(&(owner.0.div_euclid(8),owner.1.div_euclid(8))));
        assert_ne!(main.fbo_chunk_revision(owner.0.div_euclid(8),owner.1.div_euclid(8)),revision);
        assert!(worker.apply_zombie_thump_batch_unrebuilt(&batch).is_err());
        // Existing checked window traversal now observes the actual smashed
        // state; the collision matrices came from the same scene publication.
        assert!(main.window_climb_span(after).is_ok());
        Ok(())
    }

    #[test]
    #[ignore = "requires original Project Zomboid 42.21 assets and WorldStreamer (PZ_ROOT)"]
    fn original_zombie_window_thump_async_fifo_publication() -> Result<(),String> {
        use crate::async_stream::{AsyncWorldStreamer,Completion};
        use std::time::{Duration,Instant};
        let root=std::path::PathBuf::from(std::env::var_os("PZ_ROOT").ok_or("PZ_ROOT")?);
        let mut main=load_streaming(&root,None,8280.5,11696.5,3,false).map_err(|e|e.to_string())?;
        let mut worker=AsyncWorldStreamer::spawn(root,None,(8280.5,11696.5),3,false)?;
        let deadline=Instant::now()+Duration::from_secs(120);
        // The worker publishes its independently loaded initial atlas and
        // chunk identity before it can accept any native thump edit.
        let mut initialized=false;
        while !initialized {
            for result in worker.poll(){
                match result {
                    Completion::Prepared(snapshot)=>{
                        main.accept_stream_snapshot(snapshot).map_err(|e|e.to_string())?;
                        initialized=true;
                    }
                    Completion::Failed(e)=>return Err(e),
                    _=>return Err("unexpected worker result before initial scene".into()),
                }
            }
            if !initialized{
                if Instant::now()>deadline{return Err("initial native scene publication timed out".into());}
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let (_,_,target)=main.find_window_aux_fixture().ok_or("no original smashable window fixture")?;
        let owner=target.square;
        let dest=target.span.1;
        let st=main.state.as_ref().ok_or("foreground scene missing")?;
        let sq=st.get_grid_square(owner.0,owner.1,owner.2).ok_or("window missing")?;
        let ObjectKind::IsoWindow(w)=&sq.objects[target.object_index].kind else{return Err("window replaced".into());};
        let before=LiveThumpState::Window{north:w.north,open:w.open,locked:w.locked,
            perma_locked:w.perma_locked,smashed:w.smashed,glass_removed:w.glass_removed,
            health:w.health,max_health:w.max_health};
        let mut after=before.clone();
        let LiveThumpState::Window{health,smashed,..}=&mut after else{unreachable!()};
        *health=0;*smashed=true;
        let identity=|at:(i32,i32,i32)|->Result<LiveThumpSquareIdentity,String>{
            let s=st.get_grid_square(at.0,at.1,at.2).ok_or("window neighbour missing")?;
            Ok(LiveThumpSquareIdentity{square:at,objects:s.objects.iter().map(|o|
                (o.kind.class_name().to_owned(),o.sprite.map(|r|st.world.sprites.sprite(r).id),o.special)).collect()})
        };
        let glass=if main.window_smash_spawns_glass(target)? {vec![(dest,2)]}else{Vec::new()};
        let mut identities=vec![identity(owner)?];
        if dest!=owner&&!glass.is_empty(){identities.push(identity(dest)?);}
        let batch=LiveThumpBatch{changes:vec![LiveThumpChange{
            target:ThumpTarget{x:owner.0,y:owner.1,z:owner.2,index:target.object_index},before,after,
        }],glass,identities};
        worker.apply_zombie_thump_batch(batch.clone())?;
        // A worker ACK is deliberately NOT a foreground world mutation.
        assert!(!main.observe_window(target)?.smashed);
        let mut published=false;
        let mut acknowledged=false;
        while !acknowledged {
            for result in worker.poll(){
                match result{
                    Completion::Prepared(snapshot)=>{
                        main.accept_stream_snapshot(snapshot).map_err(|e|e.to_string())?;
                        published=true;
                    }
                    Completion::ThumpResult{result}=>{
                        if !published{return Err("native thump result preceded FIFO snapshot".into());}
                        result?;
                        acknowledged=true;
                    }
                    Completion::Failed(e)=>return Err(e),
                    _=>return Err("unrelated result in isolated native thump test".into()),
                }
            }
            if !acknowledged{
                if Instant::now()>deadline{return Err("native thump publication timed out".into());}
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let observed=main.observe_window(target)?;
        assert!(observed.smashed&&observed.health==0);
        assert_eq!(main.has_floor_glass(dest),!batch.glass.is_empty());
        Ok(())
    }
}

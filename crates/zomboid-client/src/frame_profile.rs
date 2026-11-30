//! Opt-in CPU frame phase measurements. The inter-redraw interval includes
//! scheduling/presentation delays; individual timings are not GPU timestamps.
use std::{fs::File,io::{BufWriter,Write},path::Path,time::Instant};

#[derive(Default)]
pub struct Frame {
    pub interval:f64,
    pub cpu:f64,
    pub sim:f64,
    pub ticks:u32,
    pub stream:f64,
    pub commits:u32,
    pub color:f64,
    pub depth:f64,
    pub acquire:f64,
    pub draw:f64,
    pub ui:f64,
    pub present:f64,
    pub gpu_wait:f64,
    pub pending:usize,
    pub color_patches:usize,
    pub color_bytes:usize,
    pub submitted:bool,
    pub x:f32,
    pub y:f32,
}

pub fn ms(start:Instant)->f64 {start.elapsed().as_secs_f64()*1000.0}

pub struct Profiler {
    out:BufWriter<File>,
    start:Instant,
    frame:u64,
    intervals:Vec<f64>,
}

impl Profiler {
    pub fn new(path:&Path)->std::io::Result<Self>{
        let mut out=BufWriter::with_capacity(256*1024,File::create(path)?);
        writeln!(out,"frame,elapsed_ms,interval_ms,cpu_ms,simulation_ms,ticks,stream_ms,commits,color_upload_ms,depth_instances_ms,acquire_ms,draw_ms,ui_ms,present_ms,gpu_wait_ms,pending,color_patches,color_bytes,submitted,x,y")?;
        Ok(Self{out,start:Instant::now(),frame:0,intervals:Vec::new()})
    }
    pub fn record(&mut self,f:Frame)->std::io::Result<()>{
        self.frame+=1;
        // First redraw includes startup work; it is recorded but excluded
        // from the steady-state frame-interval distribution.
        if self.frame>1 && f.interval.is_finite() {self.intervals.push(f.interval);}
        writeln!(self.out,"{},{:.3},{:.3},{:.3},{:.3},{},{:.3},{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{},{},{},{},{:.3},{:.3}",
            self.frame,ms(self.start),f.interval,f.cpu,f.sim,f.ticks,f.stream,f.commits,f.color,f.depth,f.acquire,f.draw,f.ui,f.present,f.gpu_wait,f.pending,f.color_patches,f.color_bytes,u8::from(f.submitted),f.x,f.y)
    }
}
fn percentile(sorted:&[f64],p:f64)->f64{
    sorted[((sorted.len() as f64*p).ceil() as usize).saturating_sub(1).min(sorted.len()-1)]
}
impl Drop for Profiler{
    fn drop(&mut self){
        if let Err(e)=self.out.flush(){log::error!("frame profile flush: {e}");}
        if self.intervals.is_empty(){return;}
        self.intervals.sort_by(f64::total_cmp);
        let n=self.intervals.len();
        println!("PROFILE intervals n={n} p50={:.2}ms p95={:.2}ms p99={:.2}ms p99.9={:.2}ms max={:.2}ms",
            percentile(&self.intervals,0.5),percentile(&self.intervals,0.95),
            percentile(&self.intervals,0.99),percentile(&self.intervals,0.999),self.intervals[n-1]);
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn nearest_rank_percentiles(){
        let a=[1.,2.,3.,4.,100.];
        assert_eq!(percentile(&a,0.5),3.);
        assert_eq!(percentile(&a,0.99),100.);
        assert_eq!(percentile(&a,0.0),1.);
    }
}

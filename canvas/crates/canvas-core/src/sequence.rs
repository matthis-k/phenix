//! Incremental computation for locally dependent, ordered geometry.
//! The caller supplies a conservative right-context dependency window.
//! Independent expensive stages may use bounded parallel execution;
//! all results retain input order, and a short changed tail stays serial.
#[derive(Clone,Debug)]
pub struct LocalSequence<I,O>{input:Vec<I>,output:Vec<O>,retained:usize}
impl<I:Clone+PartialEq,O:Clone> LocalSequence<I,O>{
    fn retained_prefix(previous:Option<&Self>,input:&[I],count:usize,lookahead:usize)->Vec<O>{
        let mut output=Vec::with_capacity(count);
        if let Some(old)=previous{
            let common=old.input.iter().zip(input).take_while(|(a,b)|a==b).count();
            let unchanged=common==old.input.len()&&common==input.len();
            let stable=if unchanged{common.max(count)}else{common.saturating_sub(lookahead)};
            let retained=stable.min(old.output.len()).min(count);
            output.extend_from_slice(&old.output[..retained]);
        }
        output
    }
    pub fn update(previous:Option<&Self>,input:&[I],count:usize,lookahead:usize,mut compute:impl FnMut(usize)->O)->Self{
        let mut output=Self::retained_prefix(previous,input,count,lookahead);
        let retained=output.len();
        for i in retained..count{output.push(compute(i));}
        Self{input:input.to_vec(),output,retained}
    }
    /// Pure, independent output items can be computed concurrently. The
    /// scheduler chooses serial execution for small suffixes and single
    /// core hosts. The provider does not own threads or a worker count.
    pub fn update_independent(previous:Option<&Self>,input:&[I],count:usize,lookahead:usize,compute:impl Fn(usize)->O+Sync)->Self
    where O:Send{
        let mut output=Self::retained_prefix(previous,input,count,lookahead);
        let retained=output.len();
        output.extend(ordered_independent(retained,count,&compute,worker_count(count-retained)));
        Self{input:input.to_vec(),output,retained}
    }
    pub fn values(&self)->&[O]{&self.output}
    pub fn retained(&self)->usize{self.retained}
}
fn worker_count(count:usize)->usize{
    // Thread startup is not free. Large independent batches are the initial
    // target; never start workers for the ordinary short live-preview tail.
    static PARALLELISM:std::sync::OnceLock<usize>=std::sync::OnceLock::new();
    let available=*PARALLELISM.get_or_init(||std::thread::available_parallelism().map_or(1,usize::from).min(4));
    available.min((count/512).max(1))
}
fn ordered_independent<O:Send>(start:usize,end:usize,compute:&(impl Fn(usize)->O+Sync),workers:usize)->Vec<O>{
    if workers<=1||start==end{return (start..end).map(compute).collect();}
    let chunk=(end-start).div_ceil(workers);
    std::thread::scope(|scope|{
        let mut handles=vec![];
        for first in (start..end).step_by(chunk){
            let last=(first+chunk).min(end);
            handles.push(scope.spawn(move ||(first..last).map(compute).collect::<Vec<_>>()));
        }
        let mut output=Vec::with_capacity(end-start);
        for handle in handles{output.extend(handle.join().unwrap_or_else(|e|std::panic::resume_unwind(e)));}
        output
    })
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_local_recompute_with_append_replace_and_truncate(){
        let mut input=vec![1,2,3,4,5];
        let mut cache=None;
        for step in 0..4{
            let mut computed=0;
            let next=LocalSequence::update(cache.as_ref(),&input,input.len(),1,|i|{
                computed+=1;input[i]+input.get(i+1).copied().unwrap_or(0)
            });
            let full=LocalSequence::update(None,&input,input.len(),1,|i|input[i]+input.get(i+1).copied().unwrap_or(0));
            assert_eq!(next.values(),full.values());
            if step==1{assert_eq!(computed,2);}
            cache=Some(next);
            match step{0=>input.push(6),1=>input[4]=9,2=>input.truncate(3),_=>{}}
        }
    }
    #[test]
    fn independent_results_preserve_order_and_retain_short_tail(){
        let compute=|i:usize|i.wrapping_mul(7919);
        assert_eq!(ordered_independent(13,8195,&compute,4),ordered_independent(13,8195,&compute,1));
        let mut input:Vec<_>=(0..4096usize).collect();
        let old=LocalSequence::update_independent(None,&input,input.len(),0,|i|compute(input[i]));
        input.extend(4096..4112);
        let next=LocalSequence::update_independent(Some(&old),&input,input.len(),0,|i|compute(input[i]));
        assert_eq!(next.retained(),4096);
        assert_eq!(next.values(),LocalSequence::update(None,&input,input.len(),0,|i|compute(input[i])).values());
        assert_eq!(worker_count(16),1);
    }
}

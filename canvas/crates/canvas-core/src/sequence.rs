//! Incremental computation for locally dependent, ordered geometry.
//! A stage is a pure function of its input and fixed configuration. A
//! caller provides a conservative right-context size; the core discovers
//! the common prefix and recomputes only the affected output suffix.
#[derive(Clone,Debug)]
pub struct LocalSequence<I,O>{input:Vec<I>,output:Vec<O>,retained:usize}
impl<I:Clone+PartialEq,O:Clone> LocalSequence<I,O>{
    pub fn update(previous:Option<&Self>,input:&[I],count:usize,lookahead:usize,mut compute:impl FnMut(usize)->O)->Self{
        let mut output=Vec::with_capacity(count);
        if let Some(old)=previous{
            let common=old.input.iter().zip(input).take_while(|(a,b)|a==b).count();
            let unchanged=common==old.input.len()&&common==input.len();
            let stable=if unchanged{common.max(count)}else{common.saturating_sub(lookahead)};
            let retained=stable.min(old.output.len()).min(count);
            output.extend_from_slice(&old.output[..retained]);
        }
        let retained=output.len();
        for i in retained..count{output.push(compute(i));}
        Self{input:input.to_vec(),output,retained}
    }
    pub fn values(&self)->&[O]{&self.output}
    /// Number of output items inherited unchanged from the prior computation.
    pub fn retained(&self)->usize{self.retained}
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
}

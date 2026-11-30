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
        // Live updates usually change only a small suffix. Append directly
        // into the already reserved output instead of allocating a temporary
        // Vec for the serial case (including an unchanged/empty suffix).
        let workers=worker_count(count-retained);
        if workers<=1{
            output.extend((retained..count).map(&compute));
        }else{
            append_independent(&mut output,retained,count,&compute,workers);
        }
        Self{input:input.to_vec(),output,retained}
    }
    pub fn values(&self)->&[O]{&self.output}
    pub fn retained(&self)->usize{self.retained}
}
/// Flatten variable-length sequence outputs while reusing the stable prefix.
/// Keep one cumulative offset per piece; only changed pieces are traversed.
/// The flat buffer is still copied for snapshot ownership. Pass the flattened
/// snapshot corresponding to the previous LocalSequence used for this update.
pub struct FlattenedSequence<T>{values:Vec<T>,ends:Vec<usize>}
impl<T:Clone+PartialEq> FlattenedSequence<T>{
    pub fn update<I,O>(previous:Option<&Self>,sequence:&LocalSequence<I,O>,head:T,items:impl Fn(&O)->&[T])->Self{
        let retained=previous.filter(|p|p.values.first()==Some(&head))
            .map_or(0,|p|sequence.retained.min(p.ends.len()));
        let mut values=Vec::new();
        let mut ends=Vec::with_capacity(sequence.output.len());
        if retained>0{
            let old=previous.unwrap();
            values.extend_from_slice(&old.values[..old.ends[retained-1]]);
            ends.extend_from_slice(&old.ends[..retained]);
        }else{values.push(head);}
        for piece in &sequence.output[retained..]{
            values.extend_from_slice(items(piece));
            ends.push(values.len());
        }
        Self{values,ends}
    }
    pub fn values(&self)->&[T]{&self.values}
}

fn worker_count(count:usize)->usize{
    // Thread startup is not free. Large independent batches are the initial
    // target; never start workers for the ordinary short live-preview tail.
    static PARALLELISM:std::sync::OnceLock<usize>=std::sync::OnceLock::new();
    let available=*PARALLELISM.get_or_init(||std::thread::available_parallelism().map_or(1,usize::from).min(4));
    available.min((count/512).max(1))
}
fn append_independent<O:Send>(output:&mut Vec<O>,start:usize,end:usize,compute:&(impl Fn(usize)->O+Sync),workers:usize){
    if workers<=1||start==end{output.extend((start..end).map(compute));return;}
    let chunk=(end-start).div_ceil(workers);
    std::thread::scope(|scope|{
        let mut handles=vec![];
        for first in (start..end).step_by(chunk){
            let last=(first+chunk).min(end);
            handles.push(scope.spawn(move ||(first..last).map(compute).collect::<Vec<_>>()));
        }
        for handle in handles{output.extend(handle.join().unwrap_or_else(|e|std::panic::resume_unwind(e)));}
    })
}

/// Exact incremental reduction of ordered batches into independent keys.
///
/// The producer supplies the stable batch prefix (for example,
/// LocalSequence::retained()). The core rolls back only the superseded
/// suffix and folds the replacement batches, in original order. The fold
/// need not be associative, commutative or invertible. No approximate
/// subtraction of floating point state is used.
pub struct KeyedFold<K,V>{
    values:std::collections::BTreeMap<K,V>,
    undo:Vec<std::sync::Arc<Vec<(K,Option<V>)>>>,
}
impl<K:Ord+Clone,V:Clone> KeyedFold<K,V>{
    pub fn update<B,D,T>(
        previous:Option<&Self>,retained:usize,batches:impl IntoIterator<Item=B>,
        mut fold:impl FnMut(Option<&V>,T)->V
    )->Self
    where B:IntoIterator<Item=(K,T),IntoIter=D>,D:Iterator<Item=(K,T)>{
        let retained=previous.map_or(0,|p|retained.min(p.undo.len()));
        let mut values=previous.map_or_else(std::collections::BTreeMap::new,|p|p.values.clone());
        let mut undo=previous.map_or_else(Vec::new,|p|p.undo[..retained].to_vec());
        if let Some(old)=previous{
            for batch in old.undo[retained..].iter().rev(){
                for (key,value) in batch.iter().rev(){
                    match value{
                        Some(v)=>{values.insert(key.clone(),v.clone());}
                        None=>{values.remove(key);}
                    }
                }
            }
        }
        for batch in batches.into_iter().skip(retained){
            let mut journal=vec![];
            for (key,input) in batch{
                let next=fold(values.get(&key),input);
                let old=values.insert(key.clone(),next);
                journal.push((key,old));
            }
            undo.push(std::sync::Arc::new(journal));
        }
        Self{values,undo}
    }
    pub fn values(&self)->impl Iterator<Item=(&K,&V)>{self.values.iter()}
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
    fn variable_length_flattening_reuses_only_stable_pieces(){
        let mut previous=None;
        let mut flat=None;
        for (input,head) in [(vec![1,2,0,3],9),(vec![1,2,0,3,4],9),(vec![1,2,0,5],9),(vec![1,2],9),(vec![1,2],8),(vec![],8)]{
            let sequence=LocalSequence::update(previous.as_ref(),&input,input.len(),0,|i|vec![input[i];input[i] as usize]);
            let calls=std::cell::Cell::new(0);
            let next=FlattenedSequence::update(flat.as_ref(),&sequence,head,|piece|{calls.set(calls.get()+1);piece.as_slice()});
            let expected:Vec<_>=std::iter::once(head).chain(sequence.values().iter().flatten().copied()).collect();
            assert_eq!(next.values(),expected);
            let retained=flat.as_ref().filter(|p:& &FlattenedSequence<i32>|p.values.first()==Some(&head)).map_or(0,|p|sequence.retained().min(p.ends.len()));
            assert_eq!(calls.get(),input.len()-retained);
            previous=Some(sequence);flat=Some(next);
        }
    }
    #[test]
    fn keyed_fold_reverses_only_changed_batches_in_exact_order(){
        let fold=|old:Option<&u64>,n:u64|old.copied().unwrap_or(0)*10+n;
        let inputs=vec![vec![(1,2),(2,3),(1,4)],vec![(2,7),(3,1)],vec![(1,5),(3,6)]];
        let first=KeyedFold::update(None,0,inputs.clone(),fold);
        let next=vec![inputs[0].clone(),vec![(1,8),(4,9)]];
        let mut calls=0;
        let changed=KeyedFold::update(Some(&first),1,next.clone(),|a,b|{calls+=1;fold(a,b)});
        let full=KeyedFold::update(None,0,next.clone(),fold);
        assert_eq!(changed.values().collect::<Vec<_>>(),full.values().collect::<Vec<_>>());
        assert_eq!(calls,2);
        let truncated=KeyedFold::update(Some(&changed),1,next[..1].to_vec(),fold);
        let reference=KeyedFold::update(None,0,next[..1].to_vec(),fold);
        assert_eq!(truncated.values().collect::<Vec<_>>(),reference.values().collect::<Vec<_>>());
        let empty=KeyedFold::update(Some(&truncated),0,Vec::<Vec<(i32,u64)>>::new(),fold);
        assert_eq!(empty.values().count(),0);
    }
    #[test]
    fn independent_results_preserve_order_and_retain_short_tail(){
        let compute=|i:usize|i.wrapping_mul(7919);
        let mut serial=vec![42];
        let mut parallel=serial.clone();
        append_independent(&mut serial,13,8195,&compute,1);
        append_independent(&mut parallel,13,8195,&compute,4);
        assert_eq!(parallel,serial);
        assert_eq!(parallel[0],42);
        append_independent(&mut parallel,8195,8195,&compute,4);
        assert_eq!(parallel,serial);
        let mut input:Vec<_>=(0..4096usize).collect();
        let old=LocalSequence::update_independent(None,&input,input.len(),0,|i|compute(input[i]));
        input.extend(4096..4112);
        let next=LocalSequence::update_independent(Some(&old),&input,input.len(),0,|i|compute(input[i]));
        assert_eq!(next.retained(),4096);
        assert_eq!(next.values(),LocalSequence::update(None,&input,input.len(),0,|i|compute(input[i])).values());
        assert_eq!(worker_count(16),1);
    }
}

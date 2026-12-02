//! Incremental computation for locally dependent, ordered geometry.
//! The caller supplies a conservative right-context dependency window.
//! Independent expensive stages may use bounded parallel execution;
//! all results retain input order, and a short changed tail stays serial.
use std::sync::{Arc,Weak};

#[derive(Clone,Debug)]
enum SequenceInput<I>{Owned(Vec<I>),Shared(Arc<Vec<I>>)}
impl<I> SequenceInput<I>{
    fn values(&self)->&[I]{match self{Self::Owned(v)=>v,Self::Shared(v)=>v.as_slice()}}
}
#[derive(Clone,Debug)]
pub struct LocalSequence<I,O>{input:SequenceInput<I>,output:Vec<O>,retained:usize,identity:Arc<()>,predecessor:Weak<()>}
impl<I:Clone+PartialEq,O:Clone> LocalSequence<I,O>{
    fn retained_prefix(previous:Option<&Self>,input:&[I],count:usize,lookahead:usize,known_prefix:usize)->Vec<O>{
        let mut output=Vec::with_capacity(count);
        if let Some(old)=previous{
            let old_input=old.input.values();
            let known=known_prefix.min(old_input.len()).min(input.len());
            let common=known+old_input[known..].iter().zip(&input[known..]).take_while(|(a,b)|a==b).count();
            let unchanged=common==old_input.len()&&common==input.len();
            let stable=if unchanged{common.max(count)}else{common.saturating_sub(lookahead)};
            let retained=stable.min(old.output.len()).min(count);
            output.extend_from_slice(&old.output[..retained]);
        }
        output
    }
    pub fn update(previous:Option<&Self>,input:&[I],count:usize,lookahead:usize,mut compute:impl FnMut(usize)->O)->Self{
        let mut output=Self::retained_prefix(previous,input,count,lookahead,0);
        let retained=output.len();
        for i in retained..count{output.push(compute(i));}
        Self{input:SequenceInput::Owned(input.to_vec()),output,retained,identity:Arc::new(()),predecessor:previous.map_or_else(Weak::new,|p|Arc::downgrade(&p.identity))}
    }
    /// Pure, independent output items can be computed concurrently. The
    /// scheduler chooses serial execution for small suffixes and single
    /// core hosts. The provider does not own threads or a worker count.
    pub fn update_independent(previous:Option<&Self>,input:&[I],count:usize,lookahead:usize,compute:impl Fn(usize)->O+Sync)->Self
    where O:Send{
        let mut output=Self::retained_prefix(previous,input,count,lookahead,0);
        let retained=output.len();
        append_independent(&mut output,retained,count,&compute,worker_count(count-retained));
        Self{input:SequenceInput::Owned(input.to_vec()),output,retained,identity:Arc::new(()),predecessor:previous.map_or_else(Weak::new,|p|Arc::downgrade(&p.identity))}
    }
    /// Consume a flattened snapshot directly. A verified predecessor
    /// identity permits skipping comparisons of its retained prefix; if
    /// updates were skipped or came from a different producer, compare
    /// normally. Share the immutable flat input instead of cloning it.
    pub fn update_independent_flattened(previous:Option<&Self>,input:&FlattenedSequence<I>,count:usize,lookahead:usize,compute:impl Fn(usize)->O+Sync)->Self
    where O:Send{
        let known=previous.map_or(0,|old|match &old.input{
            SequenceInput::Shared(v) if Arc::ptr_eq(v,&input.values)=>input.values.len(),
            SequenceInput::Shared(v) if Weak::ptr_eq(&Arc::downgrade(v),&input.predecessor)=>input.retained,
            _=>0,
        });
        let mut output=Self::retained_prefix(previous,input.values(),count,lookahead,known);
        let retained=output.len();
        append_independent(&mut output,retained,count,&compute,worker_count(count-retained));
        Self{input:SequenceInput::Shared(input.values.clone()),output,retained,identity:Arc::new(()),predecessor:previous.map_or_else(Weak::new,|p|Arc::downgrade(&p.identity))}
    }
    pub fn values(&self)->&[O]{&self.output}
    pub fn retained(&self)->usize{self.retained}
}
/// Flatten variable-length sequence outputs while reusing the stable prefix.
/// Keep one cumulative offset per piece; only changed pieces are traversed.
/// Retained offsets are used only when producer identity matches. Entirely
/// unchanged outputs share the previous immutable flat buffer and offsets.
/// The item mapping must have the same semantics for a reused snapshot.
pub struct FlattenedSequence<T>{values:Arc<Vec<T>>,ends:Arc<Vec<usize>>,predecessor:Weak<Vec<T>>,retained:usize,producer:Arc<()>}
impl<T:Clone+PartialEq> FlattenedSequence<T>{
    pub fn update<I,O>(previous:Option<&Self>,sequence:&LocalSequence<I,O>,head:T,items:impl Fn(&O)->&[T])->Self{
        let previous=previous.filter(|p|p.values.first()==Some(&head));
        let retained=previous.map_or(0,|p|{
            if Arc::ptr_eq(&p.producer,&sequence.identity){sequence.output.len().min(p.ends.len())}
            else if Weak::ptr_eq(&Arc::downgrade(&p.producer),&sequence.predecessor){sequence.retained.min(p.ends.len())}
            else{0}
        });
        if let Some(old)=previous.filter(|p|retained==sequence.output.len()&&retained==p.ends.len()){
            return Self{values:old.values.clone(),ends:old.ends.clone(),predecessor:Arc::downgrade(&old.values),retained:old.values.len(),producer:sequence.identity.clone()};
        }
        let prefix=if retained>0{previous.unwrap().ends[retained-1]}else{1};
        let mut values=Vec::with_capacity(previous.map_or(prefix,|p|p.values.len().min(prefix.saturating_mul(2)).max(prefix)));
        let mut ends=Vec::with_capacity(sequence.output.len());
        if retained>0{
            let old=previous.unwrap();
            values.extend_from_slice(&old.values[..prefix]);
            ends.extend_from_slice(&old.ends[..retained]);
        }else{values.push(head);}
        for piece in &sequence.output[retained..]{
            values.extend_from_slice(items(piece));
            ends.push(values.len());
        }
        Self{values:Arc::new(values),ends:Arc::new(ends),predecessor:previous.map_or_else(Weak::new,|p|Arc::downgrade(&p.values)),retained:if previous.is_some(){prefix}else{0},producer:sequence.identity.clone()}
    }
    pub fn values(&self)->&[T]{self.values.as_slice()}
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
    fn flattened_consumer_skips_known_prefix_and_handles_skipped_updates(){
        #[derive(Clone,Debug)]
        struct Counted(i32,std::rc::Rc<std::cell::Cell<usize>>);
        impl PartialEq for Counted{
            fn eq(&self,other:&Self)->bool{self.1.set(self.1.get()+1);self.0==other.0}
        }
        let calls=std::rc::Rc::new(std::cell::Cell::new(0));
        let input1:Vec<_>=(0..1000).collect::<Vec<i32>>();
        let first=LocalSequence::update(None,&input1,input1.len(),0,|i|vec![Counted(input1[i],calls.clone())]);
        let flat1=FlattenedSequence::update(None,&first,Counted(-1,calls.clone()),|v|v.as_slice());
        let a=LocalSequence::update_independent_flattened(None,&flat1,flat1.values().len(),0,|_|0u32);
        let mut input2=input1.clone();input2.push(1000);
        let second=LocalSequence::update(Some(&first),&input2,input2.len(),0,|i|vec![Counted(input2[i],calls.clone())]);
        let flat2=FlattenedSequence::update(Some(&flat1),&second,Counted(-1,calls.clone()),|v|v.as_slice());
        calls.set(0);
        let b=LocalSequence::update_independent_flattened(Some(&a),&flat2,flat2.values().len(),1,|_|0u32);
        assert_eq!(b.retained(),1000);
        assert_eq!(calls.get(),0);
        assert!(matches!(&b.input,SequenceInput::Shared(v) if Arc::ptr_eq(v,&flat2.values)));
        let mut input3=input2.clone();input3[10]=-3;
        let third=LocalSequence::update(Some(&second),&input3,input3.len(),0,|i|vec![Counted(input3[i],calls.clone())]);
        let flat3=FlattenedSequence::update(Some(&flat2),&third,Counted(-1,calls.clone()),|v|v.as_slice());
        calls.set(0);
        let skipped=LocalSequence::update_independent_flattened(Some(&a),&flat3,flat3.values().len(),1,|_|0u32);
        assert_eq!(skipped.retained(),10);
        assert!(calls.get()>0);
    }
    #[test]
    fn flattened_snapshot_checks_producer_identity_and_shares_unchanged_buffers(){
        let input=[1,2,3];
        let a=LocalSequence::update(None,&input,3,0,|i|vec![input[i]]);
        let flat=FlattenedSequence::update(None,&a,0,|p|p.as_slice());
        let b=LocalSequence::update(Some(&a),&input,3,0,|_|unreachable!());
        let unchanged=FlattenedSequence::update(Some(&flat),&b,0,|_|unreachable!());
        assert!(Arc::ptr_eq(&flat.values,&unchanged.values));
        assert!(Arc::ptr_eq(&flat.ends,&unchanged.ends));
        // Same length and retained count but an unrelated producer.
        let other=[7,8,9];
        let c=LocalSequence::update(None,&other,3,0,|i|vec![other[i]]);
        let d=LocalSequence::update(Some(&c),&other,3,0,|_|unreachable!());
        let unrelated=FlattenedSequence::update(Some(&flat),&d,0,|p|p.as_slice());
        assert_eq!(unrelated.values(),&[0,7,8,9]);
        assert!(!Arc::ptr_eq(&flat.values,&unrelated.values));
        // A truncation can share all remaining pieces but not the old tail.
        let shorter=LocalSequence::update(Some(&b),&input[..2],2,0,|_|unreachable!());
        let shortened=FlattenedSequence::update(Some(&unchanged),&shorter,0,|_|unreachable!());
        assert_eq!(shortened.values(),&[0,1,2]);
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

//! Reversible document deltas. Ordinary edit drafts remain isolated; history
//! retains only the replaced ranges and changed document-level state.
use super::*;

struct ObjectEdit{
    /// Index in the source document, before any edit has been applied.
    start:usize,
    remove:usize,
    insert:Vec<Object>,
}
pub(crate) struct HistoryEntry{
    objects:Vec<ObjectEdit>,
    layers:Option<Arc<Vec<Layer>>>,
    assets:Option<Arc<BTreeMap<u64,Asset>>>,
    measurement:Option<MeasurementSettings>,
}
impl HistoryEntry{
    /// A directional patch from source to target. The ordinary document
    /// order is increasing allocation ID. Imported order is supported by
    /// the common-prefix/suffix fallback, without reordering any object.
    pub(crate) fn between(source:&Document,target:&Document)->Self{
        let a=source.objects();let b=target.objects();
        let mut objects=Vec::new();
        let ordered=|v:&[Object]|v.windows(2).all(|p|p[0].id<p[1].id);
        if Arc::ptr_eq(&source.objects,&target.objects){
            // Metadata-only edit: the object collection is shared.
        }else if ordered(a)&&ordered(b){
            let mut i=0;let mut j=0;
            let mut pending:Option<ObjectEdit>=None;
            while i<a.len()||j<b.len(){
                if i<a.len()&&j<b.len()&&a[i].id==b[j].id&&same_object(&a[i],&b[j]){
                    if let Some(edit)=pending.take(){objects.push(edit);}
                    i+=1;j+=1;continue;
                }
                let edit=pending.get_or_insert_with(||ObjectEdit{start:i,remove:0,insert:vec![]});
                match (a.get(i),b.get(j)){
                    (Some(x),Some(y)) if x.id==y.id=>{edit.remove+=1;edit.insert.push(y.clone());i+=1;j+=1;}
                    (Some(x),Some(y)) if x.id<y.id=>{edit.remove+=1;i+=1;}
                    (Some(_),Some(y))=>{edit.insert.push(y.clone());j+=1;}
                    (Some(_),None)=>{edit.remove+=1;i+=1;}
                    (None,Some(y))=>{edit.insert.push(y.clone());j+=1;}
                    (None,None)=>break,
                }
            }
            if let Some(edit)=pending{objects.push(edit);}
        }else{
            let prefix=a.iter().zip(b).take_while(|(x,y)|same_object(x,y)).count();
            let suffix=a[prefix..].iter().rev().zip(b[prefix..].iter().rev()).take_while(|(x,y)|same_object(x,y)).count();
            if prefix+suffix!=a.len()||prefix+suffix!=b.len(){
                objects.push(ObjectEdit{start:prefix,remove:a.len()-prefix-suffix,insert:b[prefix..b.len()-suffix].to_vec()});
            }
        }
        Self{objects,layers:(source.layers!=target.layers).then(||target.layers.clone()),
            assets:(!Arc::ptr_eq(&source.assets,&target.assets)&&!same_assets(&source.assets,&target.assets)).then(||target.assets.clone()),
            measurement:(source.measurement!=target.measurement).then_some(target.measurement)}
    }
    /// Apply in one ordered pass and derive the reverse patch. The
    /// allocation watermark intentionally never moves backward.
    pub(crate) fn apply(self,source:&Document)->(Document,Self){
        let mut target=source.clone();
        let mut inverse=Vec::with_capacity(self.objects.len());
        if !self.objects.is_empty(){
            // One ordered pass: multiple separated edits must not repeatedly
            // shift the unchanged suffix. Construct the inverse as we go.
            let mut remaining=source.objects.iter().cloned();
            let mut objects=Vec::with_capacity(source.objects.len());
            let mut consumed=0;
            for edit in self.objects{
                objects.extend(remaining.by_ref().take(edit.start-consumed));
                let start=objects.len();
                let removed:Vec<_>=remaining.by_ref().take(edit.remove).collect();
                let inserted=edit.insert.len();
                objects.extend(edit.insert);
                consumed=edit.start+edit.remove;
                inverse.push(ObjectEdit{start,remove:inserted,insert:removed});
            }
            objects.extend(remaining);
            target.objects=Arc::new(objects);
        }
        let layers=self.layers.map(|layers|std::mem::replace(&mut target.layers,layers));
        let assets=self.assets.map(|assets|std::mem::replace(&mut target.assets,assets));
        let measurement=self.measurement.map(|measurement|std::mem::replace(&mut target.measurement,measurement));
        (target,Self{objects:inverse,layers,assets,measurement})
    }
}
fn same_object(a:&Object,b:&Object)->bool{
    // The common case avoids traversing large JSON payloads, but retains
    // exact value equality when a plugin reconstructs an identical payload.
    a.same_render(b)&&a.layer==b.layer&&a.construction==b.construction&&a.attachment==b.attachment&&a.layout_base==b.layout_base||a==b
}
fn same_assets(a:&BTreeMap<u64,Asset>,b:&BTreeMap<u64,Asset>)->bool{
    a.len()==b.len()&&a.iter().zip(b).all(|((id,x),(other,y))|id==other&&x.mime==y.mime&&(std::sync::Arc::ptr_eq(&x.bytes,&y.bytes)||x.bytes==y.bytes))
}
pub(crate) fn same_document(a:&Document,b:&Document)->bool{
    a.next_id==b.next_id&&a.measurement==b.measurement&&(Arc::ptr_eq(&a.layers,&b.layers)||a.layers==b.layers)
        &&(Arc::ptr_eq(&a.objects,&b.objects)||(a.objects.len()==b.objects.len()&&a.objects.iter().zip(b.objects.iter()).all(|(x,y)|same_object(x,y))))
        &&(Arc::ptr_eq(&a.assets,&b.assets)||same_assets(&a.assets,&b.assets))
}

#[cfg(test)]
mod tests{
    use super::*;
    fn fixture(n:usize)->Document{
        let mut d=Document::default();
        for i in 0..n{d.insert(0,"test.history",1,serde_json::json!({"i":i})).unwrap();}
        d
    }
    #[test]
    fn sparse_edits_retain_only_changed_objects(){
        let a=fixture(1000);let mut b=a.clone();
        b.translate(10,Point::new(3.,4.)).unwrap();
        b.remove(400).unwrap();
        b.translate(800,Point::new(2.,1.)).unwrap();
        b.insert(0,"test.history",1,serde_json::json!(null)).unwrap();
        let backward=HistoryEntry::between(&b,&a);
        assert_eq!(backward.objects.iter().map(|e|e.insert.len()).sum::<usize>(),3);
        assert_eq!(backward.objects.len(),4);
        let (restored,forward)=backward.apply(&b);
        let mut expected=a.clone();expected.next_id=b.next_id;
        assert_eq!(restored,expected);
        assert_eq!(forward.apply(&restored).0,b);
    }
    #[test]
    fn noncanonical_paint_order_and_document_metadata_roundtrip(){
        let mut a=fixture(8);Arc::make_mut(&mut a.objects).swap(0,5);
        let mut b=a.clone();Arc::make_mut(&mut b.objects).swap(1,6);
        b.add_asset("image/test",vec![1,2,3]).unwrap();
        b.add_layer("extra").unwrap();
        let (restored,forward)=HistoryEntry::between(&b,&a).apply(&b);
        let mut expected=a.clone();expected.next_id=b.next_id;
        assert_eq!(restored,expected);
        assert_eq!(forward.apply(&restored).0,b);
    }
    #[test]
    fn copy_on_write_drafts_share_unchanged_collections(){
        let a=fixture(1000);let mut b=a.clone();
        assert!(Arc::ptr_eq(&a.objects,&b.objects));
        assert!(Arc::ptr_eq(&a.layers,&b.layers));
        assert!(Arc::ptr_eq(&a.assets,&b.assets));
        b.rename_layer(0,"Renamed".into()).unwrap();
        assert!(Arc::ptr_eq(&a.objects,&b.objects));
        assert!(!Arc::ptr_eq(&a.layers,&b.layers));
        let (restored,inverse)=HistoryEntry::between(&b,&a).apply(&b);
        assert_eq!(restored,a);
        assert!(Arc::ptr_eq(&restored.objects,&a.objects));
        assert_eq!(inverse.apply(&restored).0,b);
        b.translate(1,Point::new(10.,0.)).unwrap();
        assert!(!Arc::ptr_eq(&a.objects,&b.objects));
        assert!(Arc::ptr_eq(&a.objects()[0].payload,&b.objects()[0].payload));
        assert_eq!(a.objects()[0].transform,Transform::default());
    }
    #[test]
    fn sparse_history_preserves_serialized_document_shape(){
        let a=fixture(8);
        let serialized=serde_json::to_value(&a).unwrap();
        assert!(serialized["objects"].is_array());
        assert!(serialized["layers"].is_array());
        let decoded:Document=serde_json::from_value(serialized).unwrap();
        assert_eq!(a,decoded);
        assert!(same_document(&a,&decoded));
    }
    #[test]
    fn lookup_preserves_imported_order_and_rejects_missing_ids(){
        let mut d=fixture(256);
        Arc::make_mut(&mut d.objects).reverse();
        for id in 1..=256{assert_eq!(d.object(id).unwrap().id,id);}
        assert!(d.object(0).is_none());
        assert!(d.object(257).is_none());
        d.validate().unwrap();
        d.set_layer_locked(0,true).unwrap();
        let before=d.objects.clone();
        assert!(d.translate(128,Point::new(2.,3.)).is_err());
        assert!(Arc::ptr_eq(&before,&d.objects));
        assert!(d.editable_object(128).is_none());
    }
    #[test]
    fn ownership_chains_validate_and_remove_independent_of_order(){
        let mut d=fixture(512);
        for o in Arc::make_mut(&mut d.objects).iter_mut().skip(1){
            o.attachment=Some(Attachment{parent:o.id-1,slot:"slot".into()});
        }
        Arc::make_mut(&mut d.objects).reverse();
        d.validate().unwrap();
        let mut invalid=d.clone();
        let root=invalid.object_position(1).unwrap();
        Arc::make_mut(&mut invalid.objects)[root].attachment=Some(Attachment{parent:512,slot:"slot".into()});
        assert!(invalid.validate().is_err());
        let mut invalid=d.clone();
        let leaf=invalid.object_position(512).unwrap();
        Arc::make_mut(&mut invalid.objects)[leaf].attachment=Some(Attachment{parent:600,slot:"slot".into()});
        assert!(invalid.validate().is_err());
        d.remove(256).unwrap();
        assert_eq!(d.objects().len(),255);
        assert!(d.object(256).is_none());
        d.validate().unwrap();
    }
    #[test]
    fn validation_rejects_duplicate_object_and_metadata_ids(){
        let mut d=fixture(12);
        Arc::make_mut(&mut d.objects)[5].id=5;
        assert!(d.validate().is_err());
        let mut d=fixture(12);
        Arc::make_mut(&mut d.objects)[0].id=0;
        assert!(d.validate().is_err());
    }
    #[test]
    #[ignore="release-mode speed reference"]
    fn document_lookup_speed_reference(){
        use std::{hint::black_box,time::Instant};
        let d=fixture(10000);
        let ids:Vec<_>=(0..10000).map(|i|1+(i*7919%10000) as u64).collect();
        for (label,indexed) in [("document_lookup_binary",true),("document_lookup_linear",false)]{
            let start=Instant::now();
            for id in &ids{
                let result=if indexed{d.object(*id)}else{d.objects().iter().find(|o|o.id==*id)};
                assert_eq!(black_box(result).unwrap().id,*id);
            }
            println!("canvas_bench scenario={label} objects=10000 iterations={} ns_per_op={}",ids.len(),start.elapsed().as_nanos()/ids.len() as u128);
        }
        let iterations=100;
        let start=Instant::now();
        for _ in 0..iterations{black_box(d.validate().unwrap());}
        println!("canvas_bench scenario=document_validate objects=10000 iterations={iterations} ns_per_op={}",start.elapsed().as_nanos()/iterations as u128);
    }
    #[test]
    #[ignore="release-mode speed reference"]
    fn history_storage_speed_reference(){
        use std::{hint::black_box,time::Instant};
        let a=fixture(10000);let mut b=a.clone();
        b.translate(5000,Point::new(5.,0.)).unwrap();
        let entry=HistoryEntry::between(&b,&a);
        let retained=entry.objects.iter().map(|e|e.insert.len()).sum::<usize>();
        assert_eq!(retained,1);
        let iterations=100;
        let start=Instant::now();
        for _ in 0..iterations{black_box(HistoryEntry::between(&b,&a));}
        println!("canvas_bench scenario=history_delta_create objects=10000 retained_objects={retained} iterations={iterations} ns_per_op={}",start.elapsed().as_nanos()/iterations as u128);
        let start=Instant::now();
        for _ in 0..iterations{black_box(a.clone());}
        println!("canvas_bench scenario=history_shared_snapshot objects=10000 iterations={iterations} ns_per_op={}",start.elapsed().as_nanos()/iterations as u128);
        let start=Instant::now();
        for _ in 0..iterations{black_box(a.objects.as_ref().clone());}
        println!("canvas_bench scenario=history_snapshot_clone objects=10000 retained_objects=10000 iterations={iterations} ns_per_op={}",start.elapsed().as_nanos()/iterations as u128);
    }
}

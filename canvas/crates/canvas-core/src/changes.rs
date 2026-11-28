//! A committed change is derived from ordinary plugin document mutations.
//! No plugin-specific invalidation hooks or optimization flags.
use super::*;
#[derive(Clone,Debug,Default)]
pub struct DocumentChanges {
    pub from_revision:u64,
    pub to_revision:u64,
    /// Added, deleted and semantically modified object envelopes.
    pub objects:BTreeMap<u64,ObjectChange>,
    pub layers_changed:bool,
    pub object_order_changed:bool,
    pub resources_changed:BTreeSet<u64>,
    pub measurement_changed:bool,
}
#[derive(Clone,Debug)]
pub struct ObjectChange {pub before:Option<Object>,pub after:Option<Object>}
impl ObjectChange {
    pub fn render_changed(&self)->bool{
        match (&self.before,&self.after){
            (Some(a),Some(b))=>!a.same_render(b),
            _=>true,
        }
    }
}
impl DocumentChanges {
    pub(crate) fn between(before:&Document,after:&Document,from:u64,to:u64)->Self{
        let mut out=Self{from_revision:from,to_revision:to,layers_changed:before.layers!=after.layers,
            measurement_changed:before.measurement!=after.measurement,..Default::default()};
        let prefix=before.objects.iter().zip(&after.objects).take_while(|(a,b)|a.id==b.id).count();
        out.object_order_changed=prefix!=before.objects.len()||prefix!=after.objects.len();
        for (a,b) in before.objects[..prefix].iter().zip(&after.objects[..prefix]){
            if a!=b{out.objects.insert(a.id,ObjectChange{before:Some(a.clone()),after:Some(b.clone())});}
        }
        // Append/removal at the end requires no lookup. Other structural
        // changes compare by identity, independently of stacking order.
        let mut remaining:std::collections::HashMap<_,_>=before.objects[prefix..].iter().map(|o|(o.id,o)).collect();
        for b in &after.objects[prefix..]{
            match remaining.remove(&b.id){
                Some(a) if a==b=>{},
                Some(a)=>{out.objects.insert(b.id,ObjectChange{before:Some(a.clone()),after:Some(b.clone())});},
                None=>{out.objects.insert(b.id,ObjectChange{before:None,after:Some(b.clone())});}
            }
        }
        for (id,a) in remaining{out.objects.insert(id,ObjectChange{before:Some(a.clone()),after:None});}
        for (id,a) in &before.assets{if after.assets.get(id)!=Some(a){out.resources_changed.insert(*id);}}
        for (id,a) in &after.assets{if before.assets.get(id)!=Some(a){out.resources_changed.insert(*id);}}
        out
    }
    pub fn render_ids(&self)->BTreeSet<u64>{self.objects.iter().filter(|(_,c)|c.render_changed()).map(|(id,_)|*id).collect()}
    pub fn removed_ids(&self)->impl Iterator<Item=u64>+'_ {self.objects.iter().filter(|(_,c)|c.after.is_none()).map(|(id,_)|*id)}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn changes_distinguish_transform_layer_order_and_removal()->Result<()>{
        let mut a=Document::default();
        let id=a.insert(0,"test",1,Value::Null)?;
        let mut b=a.clone();b.set_transform(id,Transform::translation(Point::new(4.,5.)))?;
        let second=b.insert(0,"test",1,Value::Null)?;
        let changes=DocumentChanges::between(&a,&b,0,1);
        assert_eq!(changes.render_ids(),BTreeSet::from([id,second]));
        assert!(changes.object_order_changed);
        assert!(!changes.layers_changed);
        let reverse=DocumentChanges::between(&b,&a,1,2);
        assert_eq!(reverse.removed_ids().collect::<Vec<_>>(),vec![second]);
        assert_eq!(reverse.render_ids(),changes.render_ids());
        Ok(())
    }
}

//! Optional object-contributed placements for a new brush stroke.
//! This feature does not alter stored strokes or route samples back through another tool.
use crate::{Contributions, Document, Object, Point, Primitive, Result, ToolRead, Transform};
use std::sync::{Arc, OnceLock};

pub const MAX_BRUSH_PLACEMENTS:usize=128;

/// Scope of a replication recipe, resolved once from the original stroke
/// origin. Local scopes take precedence over a page-wide fallback.
#[derive(Clone,Copy,Debug,Default)]
pub enum BrushScope {
    #[default]
    Page,
    Disk { center: Point, radius: f64 },
}
impl BrushScope {
    fn valid(self)->bool{
        match self {
            Self::Page=>true,
            Self::Disk{center,radius}=>center.x.is_finite()&&center.y.is_finite()&&radius.is_finite()&&radius>0.,
        }
    }
    fn priority(self,origin:Option<Point>)->Option<(f64,f64)>{
        match self {
            Self::Page=>Some((f64::INFINITY,0.)),
            Self::Disk{center,radius}=>origin.map(|p|(p-center).hypot()).filter(|d|*d<=radius).map(|distance|(radius,distance)),
        }
    }
}

/// A visible source instance chooses this recipe when the stroke starts in
/// its scope. Copies are rigid placements relative to that instance; identity
/// is implicit.
pub struct BrushRecipe {
    pub scope:BrushScope,
    pub copies:Vec<Transform>,
}

/// A document object contributes zero or more source instances for a new
/// stroke. The provider owns any relations to its visible peers.
pub trait BrushReplication: Send + Sync {
    fn recipes(&self, object:&Object, peers:&[&Object]) -> Result<Vec<BrushRecipe>>;
    fn overlay(&self, _object:&Object, _peers:&[&Object], _ctx:&ToolRead<'_>, _out:&mut Vec<Primitive>) -> Result<()> { Ok(()) }
}

struct Candidate {
    scope:BrushScope,
    copies:Arc<[Transform]>,
}
struct ProviderRecipes {
    id:u64,
    instances:Vec<Candidate>,
}
type Recipes = Arc<[ProviderRecipes]>;

#[derive(Default)]
pub(crate) struct ReplicationCache(OnceLock<Recipes>);
impl ReplicationCache {
    pub fn invalidate(&mut self, changes: &crate::DocumentChanges, c: &Contributions) {
        if changes.layers_changed || !changes.positions_preserved || changes.objects.values().any(|change|
            change.before.iter().chain(&change.after).any(|o|
                c.objects.get(&o.type_id).is_some_and(|p| p.0.brush_replication().is_some()))) {
            self.0.take();
        }
    }

    fn get(&self, document: &Document, c: &Contributions) -> Result<Recipes> {
        if let Some(value) = self.0.get() { return Ok(value.clone()); }
        let value = recipes(document, c)?;
        let _ = self.0.set(value.clone());
        Ok(value)
    }
}

fn recipes(document:&Document,c:&Contributions)->Result<Recipes>{
    let objects:Vec<_>=document.objects().iter().filter(|o|
        !o.geometry_unavailable&&c.objects.get(&o.type_id).is_some_and(|p|p.0.brush_replication().is_some())
        &&document.layers().iter().any(|l|l.id==o.layer&&l.visible)
    ).collect();
    let mut plans=Vec::with_capacity(objects.len());
    for object in &objects{
        let provider=c.objects[&object.type_id].0.brush_replication().ok_or("missing brush replication provider")?;
        let recipes=provider.recipes(object,&objects)?;
        if recipes.len()>MAX_BRUSH_PLACEMENTS{return Err("too many brush source instances".into());}
        let mut instances=Vec::with_capacity(recipes.len());
        for BrushRecipe{scope,copies} in recipes {
            if !scope.valid(){return Err("invalid brush replication scope".into());}
            if copies.len()>=MAX_BRUSH_PLACEMENTS{return Err("brush replication exceeds placement limit".into());}
            for Transform([a,b,c,d,x,y]) in &copies{
                if ![a,b,c,d,x,y].into_iter().all(|v|v.is_finite())
                    ||(a.hypot(*b)-1.).abs()>1e-8||(c.hypot(*d)-1.).abs()>1e-8||(a*c+b*d).abs()>1e-8 {
                    return Err("brush replication requires finite rigid placements".into());
                }
            }
            if !copies.is_empty(){instances.push(Candidate{scope,copies:copies.into()});}
        }
        plans.push(ProviderRecipes{id:object.id,instances});
    }
    Ok(plans.into())
}

fn choose(recipes:&[ProviderRecipes],origin:Option<Point>)->Option<Arc<[Transform]>>{
    // Closest instance within a guide; smallest radius across guides.
    // Equal-sized overlapping guides keep the recent-placement priority.
    recipes.iter().rev().filter_map(|guide|guide.instances.iter()
        .filter_map(|r|r.scope.priority(origin).map(|p|(p,r)))
        .min_by(|(a,_),(b,_)|a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))))
        .min_by(|(a,_),(b,_)|a.0.total_cmp(&b.0)).map(|(_,r)|r.copies.clone())
}

impl crate::ToolContext<'_> {
    /// Resolve against the immutable transaction base, before the brush
    /// makes any document mutations.
    pub(crate) fn initial_brush_copies(&self) -> Result<Option<Arc<[Transform]>>> {
        let recipes=match self.initial_spatial {
            Some(cache)=>cache.brush_replication.get(self.document,self.contributions)?,
            None=>recipes(self.document,self.contributions)?,
        };
        Ok(choose(&recipes,self.gesture_origin))
    }
}

impl ToolRead<'_> {
    fn recipes(&self) -> Result<Recipes> {
        if let Some(cache) = self.spatial { cache.brush_replication.get(self.document, self.contributions) }
        else { recipes(self.document,self.contributions) }
    }
    pub(crate) fn brush_copies(&self, origin:Option<Point>) -> Result<Option<Arc<[Transform]>>> {
        Ok(choose(&self.recipes()?,origin))
    }
    pub(crate) fn brush_replication_overlay(&self, out: &mut Vec<Primitive>) -> Result<()> {
        let recipes=self.recipes()?;
        if recipes.is_empty(){return Ok(());}
        let objects:Vec<_>=recipes.iter().filter_map(|r|self.document.object(r.id)).collect();
        for object in &objects {
            if let Some(provider) = self.contributions.objects.get(&object.type_id).and_then(|p| p.0.brush_replication()) {
                provider.overlay(object,&objects,self,out)?;
            }
        }
        Ok(())
    }
}

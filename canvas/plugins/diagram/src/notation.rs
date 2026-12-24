use crate::{EDGE,NODE,labels,mermaid,objects::*,typed_mermaid as typed};
use canvas_core::*;
use std::collections::{BTreeMap,VecDeque};

pub(crate) struct DraftNode { pub id:String,pub form:Form,pub label:String,pub members:Vec<String> }
pub(crate) struct DraftEdge { pub from:String,pub to:String,pub label:String,pub link:Link }
pub(crate) struct Draft { pub direction:mermaid::Direction,pub nodes:Vec<DraftNode>,pub edges:Vec<DraftEdge> }

pub(crate) fn read(source:&str)->Result<Draft>{
    if let Some(graph)=typed::parse(source)?{
        return Ok(Draft{direction:graph.direction,
            nodes:graph.nodes.into_iter().map(|n|DraftNode{id:n.id,label:n.label,members:n.members,form:match n.form{
                typed::NodeForm::Class=>Form::Class,typed::NodeForm::State=>Form::State,typed::NodeForm::Start=>Form::Start,typed::NodeForm::End=>Form::End,
            }}).collect(),
            edges:graph.edges.into_iter().map(|e|DraftEdge{from:e.from,to:e.to,label:e.label,link:Link{
                style:match e.relation{
                    typed::Relation::Arrow=>LinkStyle::Arrow,typed::Relation::Solid=>LinkStyle::Solid,typed::Relation::Inheritance=>LinkStyle::Inheritance,
                    typed::Relation::Realization=>LinkStyle::Realization,typed::Relation::Composition=>LinkStyle::Composition,
                    typed::Relation::Aggregation=>LinkStyle::Aggregation,typed::Relation::Dependency=>LinkStyle::Dependency,
                },from_cardinality:e.from_cardinality,to_cardinality:e.to_cardinality,
            }}).collect(),
        });
    }
    let graph=mermaid::parse(source)?;
    Ok(Draft{direction:graph.direction,
      nodes:graph.nodes.into_iter().map(|n|DraftNode{id:n.id,form:n.shape.into(),label:n.label,members:vec![]}).collect(),
      edges:graph.edges.into_iter().map(|e|DraftEdge{from:e.from,to:e.to,label:e.label,link:Link::default()}).collect(),
    })
}
pub(crate) fn export(doc:&Document,layer:u64)->Result<Vec<(Family,String)>>{
    let mut families:BTreeMap<Family,Draft>=BTreeMap::new();
    let mut ids=BTreeMap::new();
    for o in doc.objects().iter().filter(|o|o.layer==layer&&o.type_id==NODE){
        let n=node(o.schema,&o.payload)?;
        let family=n.form.family();
        let draft=families.entry(family).or_insert(Draft{direction:mermaid::Direction::TopDown,nodes:vec![],edges:vec![]});
        let id=format!("n{}",draft.nodes.len()+1);
        draft.nodes.push(DraftNode{id:id.clone(),form:n.form,label:n.label,members:n.members});
        ids.insert(o.id,(family,id));
    }
    let mut directions:BTreeMap<Family,[usize;4]>=BTreeMap::new();
    for o in doc.objects().iter().filter(|o|o.layer==layer&&o.type_id==EDGE){
        let from=o.geometry_bindings.get("start").and_then(|a|ids.get(&a.object_id));
        let to=o.geometry_bindings.get("end").and_then(|a|ids.get(&a.object_id));
        let (Some((family,a)),Some((other,b)))=(from,to)else{continue;};
        if family!=other{continue;}
        let e=edge(o.schema,&o.payload)?;
        let mut d=difference(o.transform.apply(e.end),o.transform.apply(e.start));
        if matches!(e.link.style,LinkStyle::Inheritance|LinkStyle::Realization|LinkStyle::Composition|LinkStyle::Aggregation){d=add(Point::new(0.,0.),d,-1.);}
        if a!=b{
            let axis=if d.x.abs()>d.y.abs(){if d.x>=0.{2}else{3}}else if d.y>=0.{0}else{1};
            directions.entry(*family).or_default()[axis]+=1;
        }
        families.get_mut(family).expect("known family").edges.push(DraftEdge{from:a.clone(),to:b.clone(),label:e.label,link:e.link});
    }
    Ok(families.into_iter().map(|(family,mut draft)|{
        if let Some(counts)=directions.get(&family){
            let dominant=(0..4).max_by_key(|&i|(counts[i],std::cmp::Reverse(i))).unwrap_or(0);
            use mermaid::Direction::*;
            draft.direction=[TopDown,BottomUp,LeftRight,RightLeft][dominant];
        }
        let source=write(family,draft);
        (family,source)
    }).collect())
}
pub(crate) fn write(family:Family,draft:Draft)->String{
    if family==Family::Flow{
        return mermaid::write(&mermaid::Graph{direction:draft.direction,
            nodes:draft.nodes.into_iter().filter_map(|n|Some(mermaid::Node{id:n.id,label:n.label,shape:n.form.flow_shape()?})).collect(),
            edges:draft.edges.into_iter().map(|e|mermaid::Edge{from:e.from,to:e.to,label:e.label}).collect(),
        });
    }
    typed::write(&typed::TypedGraph{
        kind:if family==Family::Class{typed::Kind::Class}else{typed::Kind::State},
        direction:draft.direction,
        nodes:draft.nodes.into_iter().map(|n|typed::TypedNode{id:n.id,label:n.label,members:n.members,form:match n.form{
            Form::Class=>typed::NodeForm::Class,Form::Start=>typed::NodeForm::Start,Form::End=>typed::NodeForm::End,_=>typed::NodeForm::State,
        }}).collect(),
        edges:draft.edges.into_iter().map(|e|typed::TypedEdge{from:e.from,to:e.to,label:e.label,relation:match e.link.style{
            LinkStyle::Arrow=>typed::Relation::Arrow,LinkStyle::Solid=>typed::Relation::Solid,
            LinkStyle::Inheritance=>typed::Relation::Inheritance,LinkStyle::Realization=>typed::Relation::Realization,
            LinkStyle::Composition=>typed::Relation::Composition,LinkStyle::Aggregation=>typed::Relation::Aggregation,LinkStyle::Dependency=>typed::Relation::Dependency,
        },from_cardinality:e.link.from_cardinality,to_cardinality:e.link.to_cardinality}).collect(),
    })
}

pub(crate) struct PlacedNode{pub position:Point,pub node:Node}
pub(crate) struct PlacedEdge{pub start:usize,pub from:Port,pub end:usize,pub to:Port,pub label:String,pub link:Link}
pub(crate) struct Placement{pub nodes:Vec<PlacedNode>,pub edges:Vec<PlacedEdge>}

pub(crate) fn layout(draft:Draft,style:Paint)->Result<Placement>{
    use mermaid::Direction::*;
    let index:BTreeMap<_,_>=draft.nodes.iter().enumerate().map(|(i,n)|(n.id.as_str(),i)).collect();
    let mut incoming=vec![0;draft.nodes.len()];
    let mut outgoing=vec![vec![];draft.nodes.len()];
    for e in &draft.edges{
        let (mut a,mut b)=(*index.get(e.from.as_str()).ok_or("Missing source node")?,*index.get(e.to.as_str()).ok_or("Missing target node")?);
        if matches!(e.link.style,LinkStyle::Inheritance|LinkStyle::Realization|LinkStyle::Composition|LinkStyle::Aggregation){
            std::mem::swap(&mut a,&mut b);
        }
        if a!=b{incoming[b]+=1;outgoing[a].push(b);}
    }
    let mut queue:VecDeque<_>=(0..incoming.len()).filter(|&i|incoming[i]==0).collect();
    let mut ranks=vec![0_usize;incoming.len()];
    let mut placed=vec![false;incoming.len()];
    while let Some(i)=queue.pop_front().or_else(||placed.iter().position(|v|!*v)){
        if placed[i]{continue;}
        placed[i]=true;
        for &j in &outgoing[i]{
            if placed[j]{continue;}
            ranks[j]=ranks[j].max(ranks[i]+1);
            incoming[j]-=1;
            if incoming[j]==0{queue.push_back(j);}
        }
    }
    let horizontal=matches!(draft.direction,LeftRight|RightLeft);
    let reverse=matches!(draft.direction,BottomUp|RightLeft);
    let highest=ranks.iter().copied().max().unwrap_or(0);
    let mut shapes=vec![];
    for n in &draft.nodes{
        let mut node=Node{width:146.,height:72.,form:n.form,label:n.label.clone(),members:n.members.clone(),paint:style.clone()};
        let [w,h]=node.natural_content();
        if node.form.is_marker(){node.width=22.;node.height=22.;}
        else {node.width=w.max(labels::width(&node.label,15.)+40.).clamp(146.,420.);node.height=h.max(72.);}
        shapes.push(node);
    }
    let step_w=shapes.iter().map(|n|n.width).fold(0.,f64::max)+74.;
    let step_h=shapes.iter().map(|n|n.height).fold(0.,f64::max)+64.;
    let mut columns=BTreeMap::<usize,usize>::new();
    let mut nodes=vec![];
    for (i,node) in shapes.into_iter().enumerate(){
        let rank=ranks[i];
        let lane=columns.entry(rank).or_default();
        let main=if reverse{highest-rank}else{rank};
        let (x,y)=if horizontal{(main,*lane)}else{(*lane,main)};
        let position=Point::new(x as f64*step_w+(step_w-74.-node.width)/2.,
                               y as f64*step_h+(step_h-64.-node.height)/2.);
        *lane+=1;
        nodes.push(PlacedNode{position,node});
    }
    let center=|i:usize|add(nodes[i].position,Point::new(nodes[i].node.width/2.,nodes[i].node.height/2.),1.);
    let edges=draft.edges.into_iter().map(|e|{
        let a=index[e.from.as_str()];
        let b=index[e.to.as_str()];
        let d=difference(center(b),center(a));
        let upstream=matches!(e.link.style,LinkStyle::Inheritance|LinkStyle::Realization|LinkStyle::Composition|LinkStyle::Aggregation);
        let (from,to)=if a==b{(Port::Bottom,Port::Right)}
        else if !upstream&&ranks[b]<ranks[a]{
            // Return along the outside of the origin lane rather than
            // threading through the other row/column of nodes.
            let side=if horizontal{
                if d.y < -1.{Port::Bottom}else{Port::Top}
            }else if d.x <= 1.{Port::Right}else{Port::Left};
            (side,side)
        }
        else if (horizontal&&d.x.abs()>1.)||d.y.abs()<1.{
            if d.x>=0.{(Port::Right,Port::Left)}else{(Port::Left,Port::Right)}
        }else if d.y>=0.{(Port::Bottom,Port::Top)}else{(Port::Top,Port::Bottom)};
        PlacedEdge{start:a,end:b,from,to,label:e.label,link:e.link}
    }).collect();
    Ok(Placement{nodes,edges})
}

#[test]
fn editable_typed_layout_and_document_roundtrip_keep_notation() {
    use serde_json::json;
    let style=Paint{rgb:[90,130,220],slot:String::new()};
    let class_source=r#"classDiagram
direction LR
Cart "1" *-- "0..*" Item : contains
class Item {
  +String name
  +price()
}
"#;
    let state_source="stateDiagram-v2\n[*] --> Idle\nIdle --> Working: Start\nWorking --> [*]: Finish";
    let mut document=Document::default();
    for (source,y) in [(class_source,100.),(state_source,330.)] {
        let placed=layout(read(source).unwrap(),style.clone()).unwrap();
        super::import(&mut document,0,placed,Point::new(120.,y)).unwrap();
    }
    let output=export(&document,0).unwrap();
    assert_eq!(output.len(),2);
    let uml=output.iter().find(|r|r.0==Family::Class).unwrap().1.as_str();
    let state=output.iter().find(|r|r.0==Family::State).unwrap().1.as_str();
    assert!(uml.contains("+price()")&&uml.contains("0..*")&&uml.contains("contains"));
    assert!(state.contains("[*]")&&state.contains("Finish"));
    assert_eq!(read(uml).unwrap().nodes.len(),2);
    assert_eq!(read(state).unwrap().nodes.len(),4);
    let legacy=node(1,&json!({"width":60,"height":40,"form":"rounded","label":"","rgb":[10,20,30],"slot":""})).unwrap();
    assert_eq!(legacy.form.family(),Family::Flow);
    assert!(legacy.members.is_empty());
}

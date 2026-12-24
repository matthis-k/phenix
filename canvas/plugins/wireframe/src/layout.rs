use crate::model::{Align, Justify, Kind, Node, Screen, Sizing};
use canvas_core::Result;
use taffy::geometry::{Rect, Size};
use taffy::prelude::{AlignItems, AlignSelf, AvailableSpace, Dimension, Display, FlexDirection, FlexWrap, JustifyContent, LengthPercentage, LengthPercentageAuto, NodeId, Style, TaffyTree};

#[derive(Clone)]
pub(crate) struct Element<'a> { pub(crate) node: &'a Node, pub(crate) path: Vec<usize>, pub(crate) bounds: [f64;4], pub(crate) text_color: Option<[u8;3]> }
fn dimension(sizing:Sizing, intrinsic:f64) -> Dimension { match sizing {
    Sizing::Fixed(n)=>Dimension::Length(n as f32),
    Sizing::Hug if intrinsic>0.=>Dimension::Length(intrinsic as f32),
    _=>Dimension::Auto,
}}
fn add(tree:&mut TaffyTree<()>, node:&Node, parent_row:bool, parent_align:Align, fixed:Option<[f64;2]>) -> Result<NodeId> {
    let row=node.kind==Kind::Row;
    let natural=crate::paint::intrinsic(node);
    let width=node.width.unwrap_or_default();let height=node.height.unwrap_or_default();
    let main=if parent_row {width} else {height};let cross=if parent_row {height} else {width};
    let gap=LengthPercentage::Length(node.gap as f32);
    let [top,right,bottom,left]=node.padding.map(|v|LengthPercentage::Length(v as f32));
    let [mt,mr,mb,ml]=node.margin.map(|v|LengthPercentageAuto::Length(v as f32));
    let size=match fixed {Some([w,h])=>Size{width:Dimension::Length(w as f32),height:Dimension::Length(h as f32)},None=>Size{width:dimension(width,natural[0]),height:dimension(height,natural[1])}};
    let align=match node.align {Align::Start=>AlignItems::Start, Align::Center=>AlignItems::Center, Align::End=>AlignItems::End, Align::Stretch=>AlignItems::Stretch};
    let justify=match node.justify {Justify::Start=>JustifyContent::Start, Justify::Center=>JustifyContent::Center, Justify::End=>JustifyContent::End, Justify::SpaceBetween=>JustifyContent::SpaceBetween};
    let style=Style{display:Display::Flex, flex_direction:if row {FlexDirection::Row} else {FlexDirection::Column},size,
        flex_wrap:if node.wrap {FlexWrap::Wrap} else {FlexWrap::NoWrap},
        flex_grow:if main==Sizing::Fill {1.} else {0.},flex_shrink:0.,
        flex_basis:if main==Sizing::Fill {Dimension::Length(0.)} else {Dimension::Auto},
        min_size:Size{width:if parent_row && width==Sizing::Fill {Dimension::Length(natural[0].min(48.) as f32)} else {Dimension::Auto}, height:if !parent_row && height==Sizing::Fill {Dimension::Length(natural[1] as f32)} else {Dimension::Auto}},
        align_self:if cross==Sizing::Fill {Some(AlignSelf::Stretch)} else if cross==Sizing::Hug && matches!(parent_align,Align::Stretch) {Some(AlignSelf::Start)} else {None},
        align_items:Some(align),justify_content:Some(justify),gap:Size{width:gap,height:gap},padding:Rect{top,right,bottom,left},margin:Rect{top:mt,right:mr,bottom:mb,left:ml},..Default::default()};
    let children=node.children.iter().map(|n|add(tree,n,row,node.align,None)).collect::<Result<Vec<_>>>()?;
    tree.new_with_children(style,&children).map_err(|e|format!("Cannot lay out wireframe: {e}").into())
}
fn collect<'a>(tree:&TaffyTree<()>, key:NodeId, node:&'a Node, origin:[f64;2], path:&mut Vec<usize>, inherited:Option<[u8;3]>, out:&mut Vec<Element<'a>>) -> Result<()> {
    let l=tree.layout(key).map_err(|e|format!("Missing wireframe layout: {e}"))?;
    let at=[origin[0]+l.location.x as f64,origin[1]+l.location.y as f64];
    let text_color=node.style.text.or(inherited);
    out.push(Element{node,path:path.clone(),bounds:[at[0],at[1],l.size.width as f64,l.size.height as f64],text_color});
    let keys=tree.children(key).map_err(|e|format!("Missing wireframe children: {e}"))?;
    for (i,(child_id,child)) in keys.into_iter().zip(&node.children).enumerate() {
        path.push(i);collect(tree,child_id,child,at,path,text_color,out)?;path.pop();
    }
    Ok(())
}
pub(crate) fn calculate(screen:&Screen) -> Result<Vec<Element<'_>>> {
    let mut tree=TaffyTree::new();
    let root=add(&mut tree,&screen.root,false,Align::Stretch,Some([screen.width,screen.height]))?;
    tree.compute_layout(root,Size{width:AvailableSpace::Definite(screen.width as f32),height:AvailableSpace::Definite(screen.height as f32)})
        .map_err(|e|format!("Cannot lay out wireframe: {e}"))?;
    let mut out=vec![];collect(&tree,root,&screen.root,[0.,0.],&mut vec![],None,&mut out)?;Ok(out)
}

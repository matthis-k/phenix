use crate::scheme::Scheme;
use canvas_core::Result;
use serde::{Deserialize, Serialize};
pub(crate) const MIN_SIDE: f64 = 120.;
pub(crate) const MAX_SIDE: f64 = 4096.;
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind { Column, Row, Card, Box, Label, Button, Field, Slider, Toggle }
impl Kind {
    pub(crate) fn container(self) -> bool { matches!(self, Self::Column | Self::Row | Self::Card | Self::Box) }
    pub(crate) fn title(self) -> &'static str { match self {
        Self::Column => "Column", Self::Row => "Row", Self::Card => "Card", Self::Box => "Box", Self::Label => "Label",
        Self::Button => "Button", Self::Field => "Field", Self::Slider => "Slider", Self::Toggle => "Toggle",
    }}
}
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub(crate) enum Sizing { Fill, #[default] Hug, Fixed(f64) }
impl Sizing {
    fn validate(self) -> bool { match self { Self::Fixed(n) => (1. ..=MAX_SIDE).contains(&n), _ => true } }
}
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Align { Start, Center, End, #[default] Stretch }
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Justify { #[default] Start, Center, End, SpaceBetween }
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ComponentStyle {
    pub(crate) radius: f64,
    pub(crate) fill: Option<[u8;3]>,
    pub(crate) border: Option<[u8;3]>,
    pub(crate) text: Option<[u8;3]>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Node {
    pub(crate) kind: Kind,
    #[serde(default)] pub(crate) label: String,
    #[serde(default)] pub(crate) width: Option<Sizing>,
    #[serde(default)] pub(crate) height: Option<Sizing>,
    #[serde(default)] pub(crate) padding: [f64; 4],
    #[serde(default)] pub(crate) gap: f64,
    #[serde(default)] pub(crate) margin: [f64;4],
    #[serde(default)] pub(crate) style: ComponentStyle,
    #[serde(default)] pub(crate) align: Align,
    #[serde(default)] pub(crate) justify: Justify,
    #[serde(default)] pub(crate) wrap: bool,
    #[serde(default)] pub(crate) children: Vec<Node>,
}
impl Node {
    pub(crate) fn preset(kind: Kind) -> Self {
        use Kind::*;
        let width = match kind { Column | Card | Field | Slider | Toggle => Sizing::Fill, _ => Sizing::Hug };
        let label = match kind { Label | Button | Field | Slider | Toggle => kind.title(), _ => "" };
        Self { kind, label: label.into(), width: Some(width), height: None, margin:[0.;4], style:ComponentStyle::default(), padding: if matches!(kind, Card | Box) { [12.;4] } else { [0.;4] }, gap: if kind.container() { 8. } else { 0. }, align: Align::Stretch, justify: Justify::Start, wrap: false, children: vec![] }
    }
    pub(crate) fn caption(&self) -> &str { if self.label.is_empty() { self.kind.title() } else { &self.label } }
    pub(crate) fn at(&self, path: &[usize]) -> Option<&Self> { match path.split_first() { None => Some(self), Some((i, tail)) => self.children.get(*i)?.at(tail) } }
    pub(crate) fn at_mut(&mut self, path: &[usize]) -> Option<&mut Self> { match path.split_first() { None => Some(self), Some((i, tail)) => self.children.get_mut(*i)?.at_mut(tail) } }
    fn validate(&self, depth:u8, count:&mut usize) -> Result<()> {
        *count += 1;
        if depth > 12 || *count > 160 { return Err("Wireframe exceeds 160 elements or 12 nested levels".into()); }
        if self.label.chars().count()>128 || self.label.chars().any(|c|c.is_control()) || !self.width.unwrap_or_default().validate() || !self.height.unwrap_or_default().validate() || (!(0. ..=512.).contains(&self.style.radius)) || self.padding.iter().chain(self.margin.iter()).chain([&self.gap]).any(|n|! (0. ..=512.).contains(n)) || (!self.kind.container() && !self.children.is_empty()) { return Err("Invalid wireframe element".into()); }
        for child in &self.children { child.validate(depth+1,count)?; }
        Ok(())
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Screen { pub(crate) title: String, pub(crate) width: f64, pub(crate) height: f64, #[serde(default)] pub(crate) scheme: Scheme, pub(crate) root: Node }
impl Screen {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.title.chars().count() > 128 || self.title.chars().any(|c|c.is_control()) || !(MIN_SIDE..=MAX_SIDE).contains(&self.width) || !(MIN_SIDE..=MAX_SIDE).contains(&self.height) || !self.root.kind.container() { return Err("Invalid wireframe screen".into()); }
        self.root.validate(0,&mut 0)
    }
    pub(crate) fn blank(width:f64,height:f64) -> Self {
        let mut root=Node::preset(Kind::Column);root.padding=[16.;4];root.gap=12.;
        Self { title:"Screen".into(),width,height,scheme:Scheme::Latte,root }
    }
    pub(crate) fn settings_preset() -> Self {
        use Kind::*;
        let labeled = |kind, text: &str| Node{label:text.into(),..Node::preset(kind)};
        let mut screen=Self::blank(560.,480.); screen.title="Settings screen".into();
        screen.root.children.push(labeled(Label,"Settings"));
        let mut row=Node::preset(Row); row.wrap=true;row.width=Some(Sizing::Fill); row.gap=12.;
        let mut profile=Node::preset(Card); profile.width=Some(Sizing::Fixed(240.));
        profile.children=vec![labeled(Label,"Profile"),labeled(Field,"Display name"),labeled(Button,"Save")];
        let mut appearance=Node::preset(Card);appearance.width=Some(Sizing::Fixed(240.));
        appearance.children=vec![labeled(Label,"Appearance"),labeled(Slider,"Brightness"),labeled(Toggle,"Dark mode")];
        row.children=vec![profile,appearance]; screen.root.children.push(row); screen
    }
}

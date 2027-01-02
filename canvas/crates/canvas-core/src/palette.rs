//! Document colors keyed by author-selected identifiers, independent of UI themes.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NamedPalette(Arc<BTreeMap<String, NamedSwatch>>);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedSwatch {
    pub label: String,
    pub rgb: [u8; 3],
}

impl NamedPalette {
    pub fn new(slots: BTreeMap<String, NamedSwatch>) -> Result<Self> {
        let palette=Self(Arc::new(slots));
        palette.validate()?;
        Ok(palette)
    }
    pub fn slots(&self) -> &BTreeMap<String, NamedSwatch> { &self.0 }
    pub(crate) fn is_empty(&self) -> bool { self.0.is_empty() }
    pub fn same_slots(&self,other:&Self)->bool{Arc::ptr_eq(&self.0,&other.0)||self==other}
    pub(crate) fn validate(&self) -> Result<()> {
        if self.0.len()>256 { return Err("named palette exceeds slot limit".into()); }
        for (key,slot) in self.slots() {
            validate_named_color_key(key)?;
            if slot.label.trim().is_empty()||slot.label.len()>128||slot.label.chars().any(char::is_control) {
                return Err("invalid palette label".into());
            }
        }
        Ok(())
    }
    pub fn resolve(&self,binding:NamedColorBinding<'_>)->ResolvedNamedColor{
        let mapped=self.slots().get(binding.key).map(|s|s.rgb);
        let [r,g,b]=mapped.unwrap_or(binding.fallback);
        ResolvedNamedColor{color:Color(r,g,b),mapped:mapped.is_some()}
    }
}
pub fn validate_named_color_key(key:&str)->Result<()> {
    if key.is_empty()||key.len()>128||key.trim()!=key||key.chars().any(char::is_control) {
        return Err("invalid named color key".into());
    }
    Ok(())
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct NamedColorBinding<'a>{pub key:&'a str,pub fallback:[u8;3]}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct ResolvedNamedColor{
    pub color:Color,
    /// False means the saved authored fallback is in use, not a relink.
    pub mapped:bool,
}

impl ResolvedNamedColor {
    /// Apply only the provider's declared primary paint channel, to clones
    /// at the output boundary; geometry/coverage and literal caches survive.
    pub fn paint_primitives(self, paths:&mut [Primitive]){
        for path in paths { match path {
            Primitive::Ribbon{color,..}=>*color=self.color,
            Primitive::Path{fill,stroke,..}=>{
                if let Some(fill)=fill{*fill=self.color;}
                if let Some(stroke)=stroke{stroke.color=self.color;}
            }
            Primitive::Image{..}|Primitive::PaintedPath{..}|Primitive::OverlayLabel{..}=>{}
        }}
    }
    pub fn paint_contacts(self, contacts:&mut [canvas_render::textured::Contact]){
        let Color(r,g,b)=self.color;
        let rgb=[r,g,b].map(|v|v as f32/255.);
        for contact in contacts{contact.material[..3].copy_from_slice(&rgb);}
    }
}

/// The selected preset projects to renderer-neutral document lookup.
#[derive(Clone,Debug,Default,PartialEq,Serialize,Deserialize)]
pub struct PaintCatalog {
    pub presets:Arc<BTreeMap<String,NamedPalette>>,
    pub active:Option<String>,
    pub paper:Option<PaperPaint>,
    /// Ruling color. Unset follows the paper color automatically.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub pattern:Option<PaperPaint>,
    /// A pattern that a plugin contributes. Unset uses the page layout's.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub page_pattern:Option<StoredPattern>,
}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub struct PaperPaint{pub slot:Option<String>,pub fallback:[u8;3]}
impl PaintCatalog{
    pub(crate) fn validate(&self)->Result<()>{
        if self.presets.len()>32{return Err("document palette preset limit exceeded".into());}
        if self.active.as_ref().is_some_and(|key|!self.presets.contains_key(key)){return Err("unknown active palette".into());}
        for (key,preset) in self.presets.iter(){validate_named_color_key(key)?;preset.validate()?;}
        if let Some(pattern)=&self.page_pattern{pattern.validate()?;}
        for paint in [&self.paper,&self.pattern].into_iter().flatten(){
            if let Some(key)=paint.slot.as_deref(){validate_named_color_key(key)?;}
        }
        Ok(())
    }
    pub(crate) fn is_empty(&self)->bool{self.presets.is_empty()&&self.active.is_none()&&self.paper.is_none()&&self.pattern.is_none()&&self.page_pattern.is_none()}
}
impl PaperPaint{
    pub fn resolve(&self,palette:&NamedPalette)->[u8;3]{
        let Some(key)=self.slot.as_deref()else{return self.fallback;};
        let Color(r,g,b)=palette.resolve(NamedColorBinding{key,fallback:self.fallback}).color;
        [r,g,b]
    }
}

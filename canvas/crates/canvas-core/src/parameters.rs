//! Declarative, tool-owned parameter values. UI vocabulary is intentionally
//! closed; plugin behavior and parameter names are open.
use super::*;
use serde_json::json;

pub fn scope_parameter(label:&'static str)->Parameter{
    let icon=|path,accent|ChoiceIcon{path,accent};
    Parameter::icon_choices("scope",label,json!("auto"),vec![
        ("Auto",json!("auto"),icon("M 10 5 Q 11 12 18 13 Q 11 14 10 21 Q 9 14 2 13 Q 9 12 10 5 Z",Some("M 19 3 V 8 M 16.5 5.5 H 21.5"))),
        ("Drawing",json!("artwork"),icon("M 3 16 C 4 7 10 2 11 7 C 12 12 5 19 8 20 C 12 21 14 8 17 9 C 20 10 14 17 17 18 C 19 18.5 20 16.5 21 15",None)),
        ("Geometry",json!("construction"),icon("M 7.5 3.5 L 12 11 H 3 Z M 21 7.5 A 3.7 3.7 0 1 1 13.6 7.5 A 3.7 3.7 0 1 1 21 7.5 Z M 7 14.5 H 17 V 21 H 7 Z",None)),
        ("Both",json!("both"),icon("M 3 8 C 4 3 10 0.4 11 3 C 12 5.9 5 9.7 8 10.2 C 12 10.8 14 3.7 17 4.2 C 20 4.8 14 8.6 17 9.1 C 19 9.4 20 8.3 21 7.5 M 7 13.5 L 11.5 21 H 2.5 Z M 14.5 14 H 21 V 20.5 H 14.5 Z",None))])
        .quick("M 10 5 Q 11 12 18 13 Q 11 14 10 21 Q 9 14 2 13 Q 9 12 10 5 Z M 19 3 V 8 M 16.5 5.5 H 21.5")
        .describe("Auto follows the tool you used last. Drawing is ink and finished shapes, Geometry is construction lines.")
}

/// Familiar orientations on a continuous, clockwise bearing scale.
pub const CARDINAL_ANGLE_MARKS: &[(f64,&str)] = &[
    (0.,"0°"),(90.,"90°"),(180.,"180°"),(270.,"270°"),(360.,"360°"),
];

#[derive(Clone,Serialize)]
pub struct Parameter {
    pub key:&'static str,pub label:&'static str,pub default:Value,pub kind:ParameterKind,
    #[serde(skip_serializing_if="Option::is_none")]
    pub description:Option<&'static str>,
    /// Optional shorter text for surfaces with fixed-size targets.
    #[serde(skip_serializing_if="Option::is_none")]
    pub compact:Option<CompactParameter>,
    pub quick:bool,
    pub icon:Option<&'static str>,
    pub logarithmic:bool,
    pub percentage:bool,
    /// Discrete whole-number input, rendered as a stepper by clients.
    pub integer:bool,
    /// Optional semantic track appearance, independent of actual rendering.
    #[serde(skip_serializing_if="Option::is_none")]
    pub slider_style:Option<&'static str>,
    /// Named reference positions, not discrete constraints on numeric values.
    #[serde(skip_serializing_if="Vec::is_empty")]
    pub marks:Vec<(f64,&'static str)>,
    /// Optional soft detents for on-screen slider input only.
    #[serde(skip_serializing_if="std::ops::Not::not")]
    pub snap_marks:bool,
    /// Rarely adjusted controls; independent of compact dock eligibility.
    pub advanced:bool,
    /// Presentation condition; values remain available and validated while hidden.
    #[serde(skip_serializing_if="Option::is_none")]
    pub visible_when:Option<(&'static str,Value)>,
}
#[derive(Clone,Serialize)]
pub struct CompactParameter {
    #[serde(skip_serializing_if="Option::is_none")]
    pub label:Option<&'static str>,
    #[serde(skip_serializing_if="Option::is_none")]
    pub unit:Option<&'static str>,
    #[serde(skip_serializing_if="Vec::is_empty")]
    pub choices:Vec<&'static str>,
}
#[derive(Clone,Serialize)]
#[serde(tag="type",rename_all="snake_case")]
pub enum ParameterKind {
    Number{min:f64,max:f64,choices:Vec<f64>},
    /// Ordered interval, edited and validated atomically.
    Range{min:f64,max:f64},
    /// Editable collection of numeric reference values, not a choice menu.
    NumberList{min:f64,max:f64,max_count:usize},
    Color{choices:Vec<(&'static str,[u8;3])>},
    NamedColorSlot,
    /// A paint of the page: null mixes it from the paper, this much towards
    /// the opposite tone. Otherwise a fixed color or a document color.
    PagePaint{contrast:f64},
    Choice{choices:Vec<(&'static str,Value)>},
    /// The same choice semantics, with contributed compact presentation.
    /// Older clients can still consume the ordinary label/value pairs.
    #[serde(rename="choice")]
    IconChoice{choices:Vec<(&'static str,Value)>,icons:Vec<ChoiceIcon>},
}
#[derive(Clone,Serialize)]
pub struct ChoiceIcon{
    pub path:&'static str,
    #[serde(skip_serializing_if="Option::is_none")]
    pub accent:Option<&'static str>,
}
/// Logical preview dimensions, independent of the rendering backend.
#[derive(Clone,Copy,Debug,Deserialize)]
pub struct SweepViewport{pub width:f64,pub height:f64}
impl SweepViewport{
    pub fn validate(self)->Result<()>{
        if !(8. ..=1024.).contains(&self.width)||!(8. ..=256.).contains(&self.height){return Err("invalid preview extent".into());}
        Ok(())
    }
}
#[derive(Debug,PartialEq)]
pub struct ParameterSweep{
    pub scale:f64,
    pub paths:Vec<Primitive>,
    /// Renderer-neutral analytic material, evaluated by the same executor
    /// as the canvas. A plugin returns either paths or contacts for now.
    pub contacts:Vec<canvas_render::textured::Contact>,
}
#[derive(Clone,Deserialize)]
pub struct SweepRequest{pub tool:String,pub key:String,pub values:Value,pub viewport:SweepViewport}
/// One spatial property profile. All other settings remain constant.
pub struct ParameterProfile<'a>{pub parameter:&'a Parameter,pub start:f64,pub end:f64}
impl ParameterProfile<'_>{
    pub fn value(&self,key:&str,x:f64,constant:f64)->f64{
        if self.parameter.key!=key||!x.is_finite()||!self.start.is_finite()||!self.end.is_finite()||self.end<=self.start{return constant;}
        self.parameter.sweep_value(((x-self.start)/(self.end-self.start)).clamp(0.,1.)).unwrap_or(constant)
    }
}
impl Parameter{
    /// Same mapping as the normalized numeric controls, including endpoints.
    pub fn sweep_value(&self,t:f64)->Option<f64>{
        let ParameterKind::Number{min,max,..}=&self.kind else{return None;};
        if !t.is_finite()||max<=min{return None;}
        let t=t.clamp(0.,1.);
        let n=if t==0.{*min}else if t==1.{*max}else if self.logarithmic&&*min>0.{min*(max/min).powf(t)}else{min+(max-min)*t};
        Some(if self.integer{n.round()}else{n})
    }
    pub fn icon_choices(key:&'static str,label:&'static str,default:Value,options:Vec<(&'static str,Value,ChoiceIcon)>)->Self{
        let mut choices=Vec::with_capacity(options.len());
        let mut icons=Vec::with_capacity(options.len());
        for (label,value,icon) in options{choices.push((label,value));icons.push(icon);}
        Self{key,label,description:None,compact:None,default,kind:ParameterKind::IconChoice{choices,icons},quick:true,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],snap_marks:false,advanced:false,visible_when:None}
    }
    pub fn choice(key:&'static str,label:&'static str,default:Value,choices:Vec<(&'static str,Value)>)->Self{
        Self{key,label,description:None,compact:None,default,kind:ParameterKind::Choice{choices},quick:false,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],snap_marks:false,advanced:false,visible_when:None}
    }
    pub fn toggle(key:&'static str,label:&'static str,default:bool)->Self{
        Self{key,label,description:None,compact:None,default:json!(default),kind:ParameterKind::Choice{choices:vec![("Off",json!(false)),("On",json!(true))]},quick:false,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],snap_marks:false,advanced:false,visible_when:None}
    }
    pub fn named_color_slot()->Self{
        let mut parameter=Self::choice("color_slot","Document swatch",json!(""),vec![]);
        parameter.kind=ParameterKind::NamedColorSlot;
        parameter
    }
    pub fn page_paint(key:&'static str,label:&'static str,contrast:f64)->Self{
        let mut parameter=Self::choice(key,label,Value::Null,vec![]).quick("");
        parameter.kind=ParameterKind::PagePaint{contrast};
        parameter
    }
    pub fn number(key:&'static str,label:&'static str,default:f64,min:f64,max:f64,choices:&[f64])->Self{
        Self{key,label,description:None,compact:None,default:json!(default),kind:ParameterKind::Number{min,max,choices:choices.to_vec()},quick:false,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],snap_marks:false,advanced:false,visible_when:None}
    }
    pub fn range(key:&'static str,label:&'static str,default:[f64;2],min:f64,max:f64)->Self{
        Self{key,label,description:None,compact:None,default:json!(default),kind:ParameterKind::Range{min,max},quick:false,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],snap_marks:false,advanced:false,visible_when:None}
    }
    pub fn number_list(key:&'static str,label:&'static str,default:&[f64],min:f64,max:f64,max_count:usize)->Self{
        Self{key,label,description:None,compact:None,default:json!(default),kind:ParameterKind::NumberList{min,max,max_count},quick:false,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],snap_marks:false,advanced:false,visible_when:None}
    }
    pub fn color(key:&'static str,label:&'static str,default:[u8;3])->Self{
        Self{key,label,description:None,compact:None,default:json!(default),quick:false,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],snap_marks:false,advanced:false,visible_when:None,kind:ParameterKind::Color{choices:vec![
            ("Black",[25,25,25]),("Blue",[39,72,108]),("Red",[185,45,45]),("Green",[36,107,93]),("Purple",[112,65,150]),("Yellow",[244,207,45]),("Gray",[90,90,90]),("White",[255,255,255])
        ]}}
    }
    pub fn describe(mut self,description:&'static str)->Self{self.description=Some(description);self}
    pub fn quick(mut self,icon:&'static str)->Self{self.quick=true;self.icon=Some(icon);self}
    pub fn compact_caption(mut self,label:&'static str,unit:&'static str)->Self{
        self.compact=Some(CompactParameter{label:Some(label),unit:Some(unit),choices:vec![]});
        self
    }
    pub fn unit(mut self,unit:&'static str)->Self{
        self.compact.get_or_insert(CompactParameter{label:None,unit:None,choices:vec![]}).unit=Some(unit);
        self
    }
    pub fn compact_choices(mut self,choices:&[&'static str])->Self{
        if matches!(&self.kind,ParameterKind::Choice{choices:options}|ParameterKind::IconChoice{choices:options,..}
            if options.len()==choices.len()) {
            self.compact=Some(CompactParameter{label:None,unit:None,choices:choices.to_vec()});
        }
        self
    }
    pub fn logarithmic(mut self)->Self{self.logarithmic=true;self}
    pub fn percent(mut self)->Self{self.percentage=true;self}
    pub fn slider_style(mut self,style:&'static str)->Self{self.slider_style=Some(style);self}
    pub fn marks(mut self,marks:&[(f64,&'static str)])->Self{
        if let ParameterKind::Number{min,max,..}=&self.kind{
            self.marks=marks.iter().copied().filter(|(v,label)|v.is_finite()&&v>=min&&v<=max&&!label.is_empty()).collect();
            self.marks.sort_by(|a,b|a.0.total_cmp(&b.0));
            self.marks.dedup_by(|a,b|a.0==b.0);
        }
        self
    }
    pub fn snap_marks(mut self)->Self{self.snap_marks=true;self}
    pub fn visible_when(mut self,key:&'static str,value:Value)->Self{self.visible_when=Some((key,value));self}
    fn visible(&self,values:&Value)->bool{
        self.visible_when.as_ref().is_none_or(|(key,expected)|values.get(*key).is_some_and(|actual|
            actual==expected||expected.as_array().is_some_and(|one_of|one_of.contains(actual))))
    }
    pub fn advanced(mut self)->Self{self.advanced=true;self}
    pub fn integer(mut self)->Self{self.integer=true;self}
    pub(crate) fn accepts(&self,value:&Value)->bool{self.valid(value)}
    fn valid(&self,v:&Value)->bool{
        match &self.kind{
            ParameterKind::Number{min,max,..}=>v.as_f64().is_some_and(|n|n.is_finite()&&n>=*min&&n<=*max&&(!self.integer||n.fract()==0.)),
            ParameterKind::Range{min,max}=>serde_json::from_value::<[f64;2]>(v.clone()).is_ok_and(|[a,b]|a.is_finite()&&b.is_finite()&&a>=*min&&b<=*max&&a<=b),
            ParameterKind::NumberList{min,max,max_count}=>v.as_array().is_some_and(|values|values.len()<=*max_count&&values.iter().all(|v|v.as_f64().is_some_and(|n|n.is_finite()&&n>=*min&&n<=*max))),
            ParameterKind::NamedColorSlot=>v.as_str().is_some_and(|key|key.is_empty()||validate_named_color_key(key).is_ok()),
            ParameterKind::PagePaint{..}=>v.is_null()||serde_json::from_value::<PaperPaint>(v.clone())
                .is_ok_and(|paint|paint.slot.is_none_or(|key|validate_named_color_key(&key).is_ok())),
            ParameterKind::Color{..}=>serde_json::from_value::<[u8;3]>(v.clone()).is_ok(),
            ParameterKind::Choice{choices}|ParameterKind::IconChoice{choices,..}=>choices.iter().any(|(_,x)|x==v),
        }
    }
    fn choices(&self)->Vec<(String,Value)>{
        match &self.kind{
            ParameterKind::Number{choices,..}=>choices.iter().map(|n|(n.to_string(),json!(n))).collect(),
            ParameterKind::Range{..}|ParameterKind::NumberList{..}|ParameterKind::NamedColorSlot|ParameterKind::PagePaint{..}=>vec![],
            ParameterKind::Color{choices}=>choices.iter().map(|(l,c)|(l.to_string(),json!(c))).collect(),
            ParameterKind::Choice{choices}|ParameterKind::IconChoice{choices,..}=>choices.iter().map(|(l,v)|(l.to_string(),v.clone())).collect(),
        }
    }
}
pub fn resolve_parameters(spec:&[Parameter],input:&Value)->Result<Value>{
    if !input.is_null()&&!input.is_object(){return Err("invalid parameter object".into());}
    if input.as_object().is_some_and(|m|m.keys().any(|k|!spec.iter().any(|p|p.key==k))){return Err("unknown parameter".into());}
    let mut result=serde_json::Map::new();
    for p in spec{
        let v=input.get(p.key).unwrap_or(&p.default);
        if !p.valid(v){return Err(format!("invalid parameter {}",p.key).into());}
        result.insert(p.key.into(),v.clone());
    }
    Ok(Value::Object(result))
}
/// Update selected fields without resetting inactive property profiles.
pub fn update_parameters(spec:&[Parameter],current:&Value,patch:&Value)->Result<Value>{
    if patch.is_null(){return resolve_parameters(spec,patch);}
    let edits=patch.as_object().ok_or("invalid parameter object")?;
    let mut merged=resolve_parameters(spec,current)?;
    let fields=merged.as_object_mut().ok_or("invalid resolved parameters")?;
    for (key,value) in edits{fields.insert(key.clone(),value.clone());}
    resolve_parameters(spec,&merged)
}
/// Store only explicitly edited values so switching profile changes defaults
/// without resetting unrelated user preferences. Validate the entire merge.
pub fn update_parameter_overrides(spec:&[Parameter],current:&Value,patch:&Value)->Result<Value>{
    if patch.is_null(){return Ok(json!({}));}
    let edits=patch.as_object().ok_or("invalid parameter object")?;
    resolve_parameters(spec,current)?;
    let mut merged=current.as_object().cloned().unwrap_or_default();
    for (key,value) in edits{merged.insert(key.clone(),value.clone());}
    let merged=Value::Object(merged);
    resolve_parameters(spec,&merged)?;
    Ok(merged)
}
#[derive(Serialize)]
pub struct ParameterPanel{
    /// Optional title for an object-specific settings panel.
    #[serde(skip_serializing_if="Option::is_none")]
    pub title:Option<String>,
    pub parameters:Vec<Parameter>,pub values:Value,
    #[serde(skip_serializing_if="Vec::is_empty")]
    pub construction_modes:Vec<ConstructionMode>,
}
#[derive(Clone,Serialize)]
pub struct ConstructionMode{
    pub label:&'static str,pub settings:Value,pub icon:ChoiceIcon,pub selected:bool,
}
impl ParameterPanel{
    pub fn new(mut parameters:Vec<Parameter>,current:&Value)->Result<Option<Self>>{
        if parameters.is_empty(){return Ok(None);}
        let values=resolve_parameters(&parameters,current)?;
        parameters.retain(|p|!matches!(p.kind,ParameterKind::NamedColorSlot));
        Ok(Some(Self{title:None,parameters,values,construction_modes:vec![]}))
    }
}
/// Tool-owned radial presentation policy. The default derives a wheel from
/// the ordinary parameter panel; plugins can choose a dedicated ordering,
/// angle and palette without implementing another settings or input API.
#[derive(Clone,Debug,Default)]
pub enum RadialLayout{
    #[default] Automatic,
    Custom{controls:Vec<RadialControl>,palette:Option<&'static str>},
    Disabled,
}
#[derive(Clone,Debug)]
pub struct RadialControl{pub key:&'static str,pub degrees:f64}
impl RadialControl{
    pub fn new(key:&'static str,degrees:f64)->Self{Self{key,degrees}}
}
#[derive(Clone,Serialize)]
pub struct RadialSector{
    pub parameter:Parameter,pub start:f64,pub end:f64,
}
#[derive(Clone,Serialize)]
pub struct RadialPanel{
    pub sectors:Vec<RadialSector>,pub palettes:Vec<Parameter>,
    pub palette_start:f64,
}
impl RadialLayout{
    pub fn resolve(self,panel:&ParameterPanel)->Result<Option<RadialPanel>>{
        let visible=|p:&Parameter|p.visible(&panel.values);
        let supported=|p:&Parameter|match &p.kind{
            ParameterKind::Number{min,max,..}|ParameterKind::Range{min,max}=>max>min,
            ParameterKind::Choice{choices}|ParameterKind::IconChoice{choices,..}=>choices.len()>1,
            _=>false,
        };
        let color=|p:&Parameter|matches!(&p.kind,ParameterKind::Color{..});
        let (controls,palette_keys):(_,Vec<_>)=match self{
            Self::Disabled=>return Ok(None),
            Self::Automatic=>{
                let basic:Vec<_>=panel.parameters.iter().filter(|p|!p.advanced&&visible(p)&&supported(p)
                    &&(p.quick||!matches!(p.kind,ParameterKind::Range{..}))).collect();
                let quick=basic.iter().any(|p|p.quick);
                let controls=basic.into_iter().filter(|p|!quick||p.quick).take(5).map(|p|RadialControl::new(p.key,30.)).collect();
                let mut palettes:Vec<_>=panel.parameters.iter().filter(|p|!p.advanced&&visible(p)&&color(p))
                    .map(|p|p.key).collect();
                // Keep the conventional primary channel first; otherwise preserve descriptor order.
                palettes.sort_by_key(|key|*key!="color");
                (controls,palettes)
            }
            Self::Custom{controls,palette}=>(controls,palette.into_iter().collect()),
        };
        let get=|key:&str|panel.parameters.iter().find(|p|p.key==key).ok_or_else(||format!("unknown radial parameter {key}"));
        let mut palettes=vec![];
        for key in palette_keys{
            let p=get(key)?;
            if !color(p){return Err("radial palette must reference a color parameter".into());}
            if visible(p){palettes.push(p.clone());}
        }
        let mut sectors=vec![];let mut angle=0.;let mut seen=BTreeSet::new();
        for control in controls{
            if !seen.insert(control.key){return Err("duplicate radial control".into());}
            let p=get(control.key)?;
            if !supported(p){return Err("unsupported radial control type".into());}
            if !control.degrees.is_finite()||control.degrees<20.||control.degrees>180.{return Err("invalid radial sector angle".into());}
            // Keep the angular identity stable even if a conditional control
            // is hidden. Hidden space remains inert until next invocation.
            let end=angle+control.degrees;
            if end>if palettes.is_empty(){360.}else{300.}{return Err("radial layout exceeds angular budget".into());}
            if visible(p){sectors.push(RadialSector{parameter:p.clone(),start:angle,end});}
            angle=end;
        }
        Ok((!sectors.is_empty()||!palettes.is_empty()).then_some(RadialPanel{sectors,palettes,palette_start:angle}))
    }
}

pub fn parameter_choices(spec:&[Parameter],current:&Value)->Result<Vec<MenuChoice>>{
    let current=resolve_parameters(spec,current)?;
    let mut result=vec![];
    for p in spec{
        for (label,value) in p.choices(){
            let checked=current[p.key]==value;
            let next=json!({(p.key):value});
            result.push(MenuChoice{label:format!("{}{}: {}",if checked{"✓ "}else{""},p.label,label),input:json!({"settings":next})});
        }
    }
    Ok(result)
}
/// Portable paint style for a straight outline, separate from its exact geometry.
#[derive(Clone,Copy,Debug,Default,PartialEq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum StrokePattern {
    #[default]
    Solid,
    Patterned {
        /// Clear gap between consecutive round-capped marks, in canvas units.
        distance: f64,
        /// Centerline length of each dash; zero draws a round dot.
        length: f64,
    },
    Fit {
        sections: u16,
        coverage: f64,
    },
}
impl StrokePattern {
    const MAX_DIMENSION: f64 = 512.;

    fn is_solid(&self)->bool{matches!(self, Self::Solid)}

    const MAX_SECTIONS: u16 = 256;
    const DEFAULT_SECTIONS: u16 = 20;
    const DEFAULT_COVERAGE: f64 = 0.5;

    pub fn parameters()->[Parameter; 5] {
        let fixed = json!("fixed");
        let fit = json!("fit");
        [
            Parameter::choice("stroke_scale","Pattern scale",fixed.clone(),
                vec![("Fixed",fixed.clone()),("Fit",fit.clone())])
                .describe("Keep dash and gap lengths fixed, or fit a set number of sections to the line.")
                .quick("M 3 6 V 18 M 21 6 V 18 M 7 12 H 17"),
            Parameter::number("stroke_distance","Distance",0.,0.,Self::MAX_DIMENSION,&[])
                .describe("Clear gap between marks, in canvas units. Set to 0 for a solid line.")
                .quick("M 5 7 V 17 M 19 7 V 17 M 9 12 H 15").visible_when("stroke_scale",fixed.clone()),
            Parameter::number("stroke_length","Dash length",0.,0.,Self::MAX_DIMENSION,&[])
                .describe("Dash length in canvas units. Set to 0 for dots when Distance is above 0.")
                .quick("M 4 12 H 20").visible_when("stroke_scale",fixed),
            Parameter::number("stroke_sections","Sections",Self::DEFAULT_SECTIONS.into(),1.,Self::MAX_SECTIONS.into(),&[])
                .integer().logarithmic().describe("Number of equal sections along the whole line.")
                .quick("M 3 12 H 7 M 10 12 H 14 M 17 12 H 21").visible_when("stroke_scale",fit.clone()),
            Parameter::number("stroke_coverage","Drawn",Self::DEFAULT_COVERAGE,0.,1.,&[])
                .percent().describe("Share of each section filled by the mark. 0% draws dots, 100% is solid.")
                .quick("M 3 12 H 14 M 21 6 V 18").visible_when("stroke_scale",fit),
        ]
    }

    fn from_settings(resolved: &Value) -> Self {
        if resolved["stroke_scale"] == "fit" {
            let coverage=resolved["stroke_coverage"].as_f64().unwrap_or(Self::DEFAULT_COVERAGE);
            if coverage == 1. { return Self::Solid; }
            let sections=resolved["stroke_sections"].as_f64().map(|n| n as u16).unwrap_or(Self::DEFAULT_SECTIONS);
            return Self::Fit {sections,coverage};
        }
        let distance = resolved["stroke_distance"].as_f64().unwrap_or(0.);
        if distance == 0. {
            Self::Solid
        } else {
            Self::Patterned {distance, length: resolved["stroke_length"].as_f64().unwrap_or(0.)}
        }
    }

    fn validate(&self) -> Result<()> {
        let valid=match *self {
            Self::Solid => true,
            Self::Patterned{distance,length} =>
                (0. ..=Self::MAX_DIMENSION).contains(&distance) && (0. ..=Self::MAX_DIMENSION).contains(&length),
            Self::Fit{sections,coverage} =>
                (1..=Self::MAX_SECTIONS).contains(&sections) && (0. ..=1.).contains(&coverage),
        };
        if !valid {return Err("invalid stroke pattern".into());}
        Ok(())
    }
}
/// Common optional outline parameters, selected by construction providers.
/// This is appearance, never part of a shape's mathematical definition.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct OutlineStyle{
    pub color:[u8;3],pub width:f64,pub opacity:f64,
    #[serde(default,skip_serializing_if="is_false")]
    pub solid_fill:bool,
    #[serde(default,skip_serializing_if="StrokePattern::is_solid")]
    pub stroke_pattern:StrokePattern,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    erasures:Vec<crate::outline_erase::OutlineErasePass>,
}
fn is_false(value:&bool)->bool{!*value}
impl OutlineStyle{
    pub fn parameters(color:[u8;3])->Vec<Parameter>{
        vec![Parameter::color("color","Color",color).quick("M 12 3 C 17 3 21 7 21 12 C 21 17 17 21 12 21 C 7 21 3 17 3 12 C 3 7 7 3 12 3 Z"),
            Parameter::number("width","Size",2.,0.1,100.,&[0.5,1.,2.,4.,8.,16.]).logarithmic().quick("M 3 5 L 21 5 M 3 12 L 21 12 M 3 19 L 21 19"),
            Parameter::number("opacity","Opacity",1.,0.01,1.,&[0.1,0.25,0.5,0.75,1.]).percent().quick("M 12 2 C 9 7 4 12 4 16 C 4 24 20 24 20 16 C 20 12 15 7 12 2 Z")]
    }
    pub(crate) fn from_settings(resolved: Value) -> Result<Self> {
        let pattern = StrokePattern::from_settings(&resolved);
        let mut outline: Self = serde_json::from_value(resolved)?;
        outline.stroke_pattern = pattern;
        outline.validate()?;
        Ok(outline)
    }

    pub(crate) fn add_erase_sweep(&mut self,transform:Transform,points:&[Point],radius:f64)->Result<()>{
        let pass=crate::outline_erase::OutlineErasePass::capture(transform,points,radius)?;
        if !self.erasures.last_mut().is_some_and(|p|p.append(pass.clone())){self.erasures.push(pass);}
        self.validate()
    }

    pub(crate) fn extends_erase_sweeps(&self,old:&Self)->bool{
        let Some((tail,head))=old.erasures.split_last()else{return true;};
        self.erasures.starts_with(head)&&self.erasures.get(head.len()).is_some_and(|p|p.is_extension_of(tail))
    }

    pub fn validate(&self)->Result<()>{
        if !self.width.is_finite()||self.width<=0.||!self.opacity.is_finite()||!(0.01..=1.).contains(&self.opacity){return Err("invalid outline style".into());}
        if self.erasures.len()>1024||self.erasures.iter().map(|pass|pass.sample_count()).sum::<usize>()>32768{return Err("too many outline erasures".into());}
        for pass in &self.erasures{pass.validate()?;}
        self.stroke_pattern.validate()
    }
    pub(crate) fn clip_reference(&self,commands:&mut Vec<PathCommand>,transform:Transform){
        if self.erasures.is_empty(){return;}
        let Some(inverse)=transform.inverse()else{return;};
        let local:Vec<_>=commands.iter().map(|p|p.transformed(inverse)).collect();
        if let Some(clipped)=crate::outline_erase::clip_outline(&local,self.width,&self.erasures){
            *commands=clipped.iter().map(|p|p.transformed(transform)).collect();
        }
    }

    pub fn apply(&self,paths:&mut [Primitive]){
        for p in paths{
            if self.solid_fill{
                if let Primitive::Path{commands,fill:None,stroke:Some(_)}=p{
                    if matches!(commands.first(),Some(PathCommand::Move(_)))&&matches!(commands.last(),Some(PathCommand::Close))
                        &&!commands[1..].iter().any(|c|matches!(c,PathCommand::Move(_))){
                        let [r,g,b]=self.color;
                        let rgba=[r,g,b,(self.opacity*255.).round() as u8];
                        *p=Primitive::PaintedPath{commands:std::mem::take(commands),paint:crate::PathPaint::Solid{rgba}};
                        continue;
                    }
                }
            }
            if let Primitive::Path{commands,fill,stroke:Some(stroke)}=p{
                stroke.color=Color(self.color[0],self.color[1],self.color[2]);stroke.width=self.width;stroke.opacity=self.opacity;
                if let (None,[PathCommand::Move(a),PathCommand::Line(b)])=(fill.as_ref(),commands.as_slice()){
                    match self.stroke_pattern {
                        StrokePattern::Solid => {},
                        StrokePattern::Patterned {distance,length} => {
                            if let Some(marks)=patterned_segment(*a,*b,self.width,distance,length){*commands=marks;}
                        },
                        StrokePattern::Fit {sections,coverage} => {
                            if let Some((marks,width))=fit_segment(*a,*b,self.width,sections,coverage){
                                *commands=marks;
                                stroke.width=width;
                            }
                        },
                    }
                }
                if fill.is_none(){
                    if let Some(clipped)=crate::outline_erase::clip_outline(commands,stroke.width,&self.erasures){*commands=clipped;}
                }
            }
        }
    }
}

/// Shared round-cap lowering: mark positions depend on the exact line, not zoom.
/// A tiny nonzero inner segment preserves dots on rasterizers that cull empty paths.
fn patterned_segment(a:Point,b:Point,width:f64,distance:f64,dash_length:f64)->Option<Vec<PathCommand>>{
    use PathCommand::{Line,Move};
    const MAX_MARKS:usize=4096;
    let delta=b-a;
    let length=delta.hypot();
    if !length.is_finite()||length<=0.||!width.is_finite()||width<=0.||distance<=0.{return None;}
    let direction=delta/length;
    // Keep the outside of each round cap within the line wherever it fits.
    let margin=if length<=width{length*0.25}else{width*0.5};
    let end=length-margin;
    let inner_length=if dash_length==0.{(width*0.002).min(length*0.25)}else{dash_length};
    let pitch=inner_length+width+distance;
    // Bound generated geometry for extreme lengths without truncating the line.
    let pitch=pitch.max((end-margin)/(MAX_MARKS-1) as f64);
    let count=(((end-margin)/pitch).floor() as usize).min(MAX_MARKS-1)+1;
    let mut marks=Vec::with_capacity(2*count);
    for index in 0..count {
        let start=margin+index as f64*pitch;
        let remaining=end-start;
        // A final mark may be shortened; don't emit a degenerate point path.
        if remaining<=0.{break;}
        marks.push(Move(a+direction*start));
        marks.push(Line(a+direction*(start+inner_length.min(remaining))));
    }
    Some(marks)
}

/// Center one mark in each equal section, measuring coverage to the outside of its caps.
fn fit_segment(a:Point,b:Point,width:f64,sections:u16,coverage:f64)->Option<(Vec<PathCommand>,f64)>{
    if !(1..=StrokePattern::MAX_SECTIONS).contains(&sections)||!(0. ..1.).contains(&coverage){return None;}
    let delta=b-a;
    let length=delta.hypot();
    if !length.is_finite()||length<=0.||!width.is_finite()||width<=0.{return None;}
    let cell=length/f64::from(sections);
    let dot=coverage==0.;
    let visible=if dot{cell*0.8}else{cell*coverage};
    if visible<=0.{return None;}
    // For marks narrower than the pen, reduce width just enough to retain round dots
    // and prevent neighboring sections from visually merging.
    let width=width.min(visible*0.998);
    let half=if dot{width*0.001}else{(visible-width)*0.5};
    let direction=delta/length;
    let mut marks=Vec::with_capacity(2*usize::from(sections));
    for index in 0..sections{
        let center=(f64::from(index)+0.5)*cell;
        marks.push(PathCommand::Move(a+direction*(center-half)));
        marks.push(PathCommand::Line(a+direction*(center+half)));
    }
    Some((marks,width))
}

#[cfg(test)]
mod icon_choice_tests{
    use super::*;
    #[test]
    fn icon_choices_have_ordinary_value_semantics_and_contributed_presentation()->Result<()> {
        let parameter=Parameter::icon_choices("mode","Mode",json!("new"),vec![
            ("New",json!("new"),ChoiceIcon{path:"M 0 0 L 1 1",accent:None}),
            ("Add",json!("add"),ChoiceIcon{path:"M 0 0 L 1 1",accent:Some("M 2 2 L 3 3")})]);
        let descriptor=serde_json::to_value(&parameter)?;
        assert_eq!(descriptor["kind"]["type"],"choice");
        assert_eq!(descriptor["kind"]["choices"][1],json!(["Add","add"]));
        assert_eq!(descriptor["kind"]["icons"][1]["accent"],"M 2 2 L 3 3");
        assert_eq!(resolve_parameters(&[parameter.clone()],&json!({"mode":"add"}))?["mode"],"add");
        assert!(resolve_parameters(&[parameter],&json!({"mode":"unknown"})).is_err());
        Ok(())
    }
}

#[cfg(test)]
mod sweep_mapping_tests{
    use super::*;
    #[test]
    fn normalized_mapping_preserves_endpoints_and_spacing(){
        let p=Parameter::number("width","Width",1.,0.1,100.,&[]).logarithmic();
        assert_eq!(p.sweep_value(0.),Some(0.1));
        assert_eq!(p.sweep_value(1.),Some(100.));
        assert!((p.sweep_value(0.5).unwrap()-10f64.sqrt()).abs()<1e-9);
        let p=Parameter::number("n","N",2.,0.,9.,&[]).integer();
        assert_eq!(p.sweep_value(0.5),Some(5.));
        assert!(Parameter::toggle("on","On",false).sweep_value(0.).is_none());
    }
}

#[cfg(test)]
#[test]
fn range_parameter_validates_both_endpoints_as_one_value(){
    let spec=[Parameter::range("response","Response",[0.,1.],0.,1.)];
    for v in [json!([0.,1.]),json!([0.4,0.4]),json!([0.2,0.8])]{assert!(resolve_parameters(&spec,&json!({"response":v})).is_ok());}
    for v in [json!([0.8,0.2]),json!([-0.1,1.]),json!([0.,1.1]),json!([0.5]),json!(0.5)]{assert!(resolve_parameters(&spec,&json!({"response":v})).is_err());}
}

#[cfg(test)]
#[test]
fn shared_guide_angle_can_be_visible_in_two_placements_without_restricting_exact_values(){
    let p=Parameter::number("angle","Angle",0.,-90.,90.,&[])
        .marks(&[(-90.,"Perpendicular"),(0.,"Tangent / parallel"),(90.,"Perpendicular")])
        .snap_marks()
        .visible_when("placement",json!(["on_guide","through_point"]));
    assert!(p.visible(&json!({"placement":"on_guide"})));
    assert!(p.visible(&json!({"placement":"through_point"})));
    assert!(!p.visible(&json!({"placement":"free"})));
    assert_eq!(resolve_parameters(&[p.clone()],&json!({"angle":1.25})).unwrap()["angle"],1.25);
    assert_eq!(serde_json::to_value(p).unwrap()["snap_marks"],true);
}

#[test]
fn numeric_marks_are_reference_positions_not_value_constraints(){
    let p=Parameter::number("hardness","Hardness",0.25,0.,1.,&[]).percent().marks(&[(1.,"6H"),(0.5,"HB"),(0.,"6B"),(2.,"invalid"),(f64::NAN,"invalid")]);
    assert_eq!(p.marks,vec![(0.,"6B"),(0.5,"HB"),(1.,"6H")]);
    assert!(p.valid(&json!(0.37)));
    assert_eq!(p.sweep_value(0.37),Some(0.37));
}

#[cfg(test)]
#[test]
fn numeric_lists_validate_all_entries_and_allow_empty(){
    let spec=[Parameter::number_list("angles","Angles",&[0.,45.],0.,360.,3)];
    for v in [json!([]),json!([12.3,45.]),json!([360.])]{assert!(resolve_parameters(&spec,&json!({"angles":v})).is_ok());}
    for v in [json!([-1.]),json!([361.]),json!([1.,2.,3.,4.]),json!(45.)]{assert!(resolve_parameters(&spec,&json!({"angles":v})).is_err());}
}

#[cfg(test)]
#[test]
fn automatic_radial_resolves_all_visible_basic_color_channels()->Result<()>{
    let panel=ParameterPanel::new(vec![
        Parameter::toggle("show_third","Show third",false),
        Parameter::color("trim","Trim",[10,20,30]),
        Parameter::color("color","Primary",[1,2,3]),
        Parameter::color("tip","Tip",[20,30,40]).visible_when("show_third",json!(true)),
        Parameter::color("detail","Detail",[30,40,50]).advanced(),
    ],&Value::Null)?.unwrap();
    let radial=RadialLayout::Automatic.resolve(&panel)?.unwrap();
    assert_eq!(radial.palettes.iter().map(|p|p.key).collect::<Vec<_>>(),["color","trim"]);
    let custom=RadialLayout::Custom{controls:vec![],palette:Some("trim")}.resolve(&panel)?.unwrap();
    assert_eq!(custom.palettes.iter().map(|p|p.key).collect::<Vec<_>>(),["trim"]);
    Ok(())
}

#[cfg(test)]
#[test]
fn radial_layout_uses_current_tool_parameters_and_validates_custom_layouts()->Result<()>{
    let panel=ParameterPanel::new(vec![
        Parameter::number("width","Width",1.,0.1,100.,&[]).quick("M 0 0 L 1 1"),
        Parameter::toggle("lock","Lock",true),
        Parameter::color("color","Color",[1,2,3]),
    ],&Value::Null)?.unwrap();
    let auto=RadialLayout::Automatic.resolve(&panel)?.unwrap();
    assert_eq!(auto.sectors.len(),1);
    assert_eq!(auto.sectors[0].parameter.key,"width");
    assert_eq!(auto.palettes.iter().map(|p|p.key).collect::<Vec<_>>(),["color"]);
    let custom=RadialLayout::Custom{controls:vec![RadialControl::new("lock",60.),RadialControl::new("width",20.)],palette:None}.resolve(&panel)?.unwrap();
    assert_eq!(custom.sectors[0].parameter.key,"lock");
    assert_eq!(custom.sectors[1].start,60.);
    assert_eq!(custom.palette_start,80.);
    assert!(RadialLayout::Disabled.resolve(&panel)?.is_none());
    assert!(RadialLayout::Custom{controls:vec![RadialControl::new("unknown",30.)],palette:None}.resolve(&panel).is_err());
    assert!(RadialLayout::Custom{controls:vec![RadialControl::new("width",30.),RadialControl::new("width",30.)],palette:None}.resolve(&panel).is_err());
    assert!(RadialLayout::Custom{controls:vec![RadialControl::new("width",10.)],palette:None}.resolve(&panel).is_err());
    let fallback=ParameterPanel::new(vec![Parameter::toggle("lock","Lock",true)],&Value::Null)?.unwrap();
    assert_eq!(RadialLayout::Automatic.resolve(&fallback)?.unwrap().sectors[0].parameter.key,"lock");
    Ok(())
}

#[cfg(test)]
#[test]
fn radial_ranges_require_an_explicit_quick_or_custom_control()->Result<()>{
    let range=Parameter::range("pressure","Pressure",[0.,1.],0.,1.);
    let ordinary=ParameterPanel::new(vec![range.clone()],&Value::Null)?.unwrap();
    assert!(RadialLayout::Automatic.resolve(&ordinary)?.is_none());
    let custom=RadialLayout::Custom{controls:vec![RadialControl::new("pressure",60.)],palette:None};
    assert_eq!(custom.resolve(&ordinary)?.unwrap().sectors[0].parameter.key,"pressure");
    let quick=ParameterPanel::new(vec![range.quick("M 4 12 H 20")],&Value::Null)?.unwrap();
    assert_eq!(RadialLayout::Automatic.resolve(&quick)?.unwrap().sectors[0].parameter.key,"pressure");
    Ok(())
}

#[cfg(test)]
#[test]
fn radial_controls_can_fill_the_whole_ring_without_a_palette()->Result<()>{
    let dense=RadialLayout::Custom{controls:vec![RadialControl::new("width",180.),RadialControl::new("other",180.)],palette:None}
        .resolve(&ParameterPanel::new(vec![Parameter::number("width","Width",1.,0.1,100.,&[]),Parameter::number("other","Other",1.,0.,2.,&[])],&Value::Null)?.unwrap())?.unwrap();
    assert_eq!(dense.sectors[1].end,360.);
    assert_eq!(dense.palette_start,360.);
    Ok(())
}

#[cfg(test)]
mod stroke_pattern_tests{
    use super::*;
    #[test]
    fn legacy_outline_defaults_to_solid_and_reserializes_unchanged()->Result<()>{
        let legacy=json!({"color":[3,4,5],"width":2.,"opacity":1.});
        let style:OutlineStyle=serde_json::from_value(legacy.clone())?;
        assert_eq!(style.stroke_pattern,StrokePattern::Solid);
        assert_eq!(serde_json::to_value(style)?,legacy);
        Ok(())
    }

    #[test]
    fn pattern_respects_length_and_visible_gap(){
        let a=Point::new(0.,0.);
        assert!(patterned_segment(a,Point::new(58.,0.),4.,0.,12.).is_none());
        let marks=patterned_segment(a,Point::new(58.,0.),4.,8.,12.).unwrap();
        assert_eq!(&marks[..4], &[
            PathCommand::Move(Point::new(2.,0.)), PathCommand::Line(Point::new(14.,0.)),
            PathCommand::Move(Point::new(26.,0.)), PathCommand::Line(Point::new(38.,0.)),
        ]);
        assert_eq!(marks.last(),Some(&PathCommand::Line(Point::new(56.,0.))));
        let short=patterned_segment(a,Point::new(0.01,0.),2.,8.,0.).unwrap();
        assert_eq!(short.len(),2);
        let b=Point::new(4e6,3e6);
        let long=patterned_segment(a,b,0.1,10.,0.).unwrap();
        assert!((8190..=8192).contains(&long.len()));
        let Some(PathCommand::Line(end))=long.last()else{panic!("missing final dot")};
        assert!((*end-b).hypot()<1250.);
    }

    #[test]
    fn fit_preserves_count_and_visible_coverage_across_lengths(){
        for sections in [20,50] {
            for length in [32.,200.,500.] {
                let (marks,width)=fit_segment(Point::new(0.,0.),Point::new(length,0.),4.,sections,0.6).unwrap();
                assert_eq!(marks.len(),2*usize::from(sections));
                for (i,pair) in marks.chunks_exact(2).enumerate() {
                    let [PathCommand::Move(a),PathCommand::Line(b)]=pair else{panic!("incorrect mark")};
                    let cell=length/f64::from(sections);
                    assert!((b.x-a.x+width-cell*0.6).abs()<1e-10);
                    assert!(((a.x+b.x)*0.5-(i as f64+0.5)*cell).abs()<1e-10);
                }
            }
        }
        let (dots,width)=fit_segment(Point::new(0.,0.),Point::new(10.,0.),4.,20,0.).unwrap();
        assert_eq!(dots.len(),40);
        assert!(width<0.5);
        assert!(fit_segment(Point::new(0.,0.),Point::new(10.,0.),4.,20,1.).is_none());
    }
}

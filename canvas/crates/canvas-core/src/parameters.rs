//! Declarative, tool-owned parameter values. UI vocabulary is intentionally
//! closed; plugin behavior and parameter names are open.
use super::*;
use serde_json::json;

#[derive(Clone,Serialize)]
pub struct Parameter {
    pub key:&'static str,pub label:&'static str,pub default:Value,pub kind:ParameterKind,
    #[serde(skip_serializing_if="Option::is_none")]
    pub description:Option<&'static str>,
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
    /// Rarely adjusted controls; independent of compact dock eligibility.
    pub advanced:bool,
    /// Presentation condition; values remain available and validated while hidden.
    #[serde(skip_serializing_if="Option::is_none")]
    pub visible_when:Option<(&'static str,Value)>,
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
        Self{key,label,description:None,default,kind:ParameterKind::IconChoice{choices,icons},quick:true,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],advanced:false,visible_when:None}
    }
    pub fn choice(key:&'static str,label:&'static str,default:Value,choices:Vec<(&'static str,Value)>)->Self{
        Self{key,label,description:None,default,kind:ParameterKind::Choice{choices},quick:false,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],advanced:false,visible_when:None}
    }
    pub fn toggle(key:&'static str,label:&'static str,default:bool)->Self{
        Self{key,label,description:None,default:json!(default),kind:ParameterKind::Choice{choices:vec![("Off",json!(false)),("On",json!(true))]},quick:false,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],advanced:false,visible_when:None}
    }
    pub fn number(key:&'static str,label:&'static str,default:f64,min:f64,max:f64,choices:&[f64])->Self{
        Self{key,label,description:None,default:json!(default),kind:ParameterKind::Number{min,max,choices:choices.to_vec()},quick:false,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],advanced:false,visible_when:None}
    }
    pub fn range(key:&'static str,label:&'static str,default:[f64;2],min:f64,max:f64)->Self{
        Self{key,label,description:None,default:json!(default),kind:ParameterKind::Range{min,max},quick:false,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],advanced:false,visible_when:None}
    }
    pub fn number_list(key:&'static str,label:&'static str,default:&[f64],min:f64,max:f64,max_count:usize)->Self{
        Self{key,label,description:None,default:json!(default),kind:ParameterKind::NumberList{min,max,max_count},quick:false,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],advanced:false,visible_when:None}
    }
    pub fn color(key:&'static str,label:&'static str,default:[u8;3])->Self{
        Self{key,label,description:None,default:json!(default),quick:false,icon:None,logarithmic:false,percentage:false,integer:false,slider_style:None,marks:vec![],advanced:false,visible_when:None,kind:ParameterKind::Color{choices:vec![
            ("Black",[25,25,25]),("Blue",[39,72,108]),("Red",[185,45,45]),("Green",[36,107,93]),("Purple",[112,65,150]),("Yellow",[244,207,45]),("Gray",[90,90,90]),("White",[255,255,255])
        ]}}
    }
    pub fn describe(mut self,description:&'static str)->Self{self.description=Some(description);self}
    pub fn quick(mut self,icon:&'static str)->Self{self.quick=true;self.icon=Some(icon);self}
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
    pub fn visible_when(mut self,key:&'static str,value:Value)->Self{self.visible_when=Some((key,value));self}
    pub fn advanced(mut self)->Self{self.advanced=true;self}
    pub fn integer(mut self)->Self{self.integer=true;self}
    fn valid(&self,v:&Value)->bool{
        match &self.kind{
            ParameterKind::Number{min,max,..}=>v.as_f64().is_some_and(|n|n.is_finite()&&n>=*min&&n<=*max&&(!self.integer||n.fract()==0.)),
            ParameterKind::Range{min,max}=>serde_json::from_value::<[f64;2]>(v.clone()).is_ok_and(|[a,b]|a.is_finite()&&b.is_finite()&&a>=*min&&b<=*max&&a<=b),
            ParameterKind::NumberList{min,max,max_count}=>v.as_array().is_some_and(|values|values.len()<=*max_count&&values.iter().all(|v|v.as_f64().is_some_and(|n|n.is_finite()&&n>=*min&&n<=*max))),
            ParameterKind::Color{..}=>serde_json::from_value::<[u8;3]>(v.clone()).is_ok(),
            ParameterKind::Choice{choices}|ParameterKind::IconChoice{choices,..}=>choices.iter().any(|(_,x)|x==v),
        }
    }
    fn choices(&self)->Vec<(String,Value)>{
        match &self.kind{
            ParameterKind::Number{choices,..}=>choices.iter().map(|n|(n.to_string(),json!(n))).collect(),
            ParameterKind::Range{..}|ParameterKind::NumberList{..}=>vec![],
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
    pub parameters:Vec<Parameter>,pub values:Value,
    #[serde(skip_serializing_if="Vec::is_empty")]
    pub construction_modes:Vec<ConstructionMode>,
}
#[derive(Clone,Serialize)]
pub struct ConstructionMode{
    pub label:&'static str,pub settings:Value,pub icon:ChoiceIcon,pub selected:bool,
}
impl ParameterPanel{
    pub fn new(parameters:Vec<Parameter>,current:&Value)->Result<Option<Self>>{
        if parameters.is_empty(){return Ok(None);}
        let values=resolve_parameters(&parameters,current)?;
        Ok(Some(Self{parameters,values,construction_modes:vec![]}))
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
    pub sectors:Vec<RadialSector>,pub palette:Option<Parameter>,
    pub palette_start:f64,
    pub family:Option<RadialFamily>,
}
/// The core derives family members from the same registered tools as the
/// dock. This is a navigation contribution, not a parameter or a second tool.
#[derive(Clone,Serialize)]
pub struct RadialVariant{
    pub id:&'static str,pub label:&'static str,pub icon:Option<&'static str>,
}
#[derive(Clone,Serialize)]
pub struct RadialFamily{
    pub label:&'static str,pub start:f64,pub end:f64,pub members:Vec<RadialVariant>,
}
impl RadialPanel{
    pub fn empty()->Self{Self{sectors:vec![],palette:None,palette_start:0.,family:None}}
    pub fn add_family(&mut self,label:&'static str,members:Vec<RadialVariant>){
        if members.len()<2{return;}
        // Reserve the final 30 degrees. Preserve the existing slider angles
        // whenever possible; otherwise fit the whole control group uniformly.
        let limit=330.;
        if self.palette_start>limit{
            let scale=limit/self.palette_start;
            for sector in &mut self.sectors{sector.start*=scale;sector.end*=scale;}
            self.palette_start=limit;
        }
        self.family=Some(RadialFamily{label,start:limit,end:360.,members});
    }
}
impl RadialLayout{
    pub fn resolve(self,panel:&ParameterPanel)->Result<Option<RadialPanel>>{
        let visible=|p:&Parameter|p.visible_when.as_ref().is_none_or(|(key,value)|panel.values.get(*key)==Some(value));
        let supported=|p:&Parameter|match &p.kind{
            ParameterKind::Number{min,max,..}=>max>min,
            ParameterKind::Choice{choices}|ParameterKind::IconChoice{choices,..}=>choices.len()>1,
            _=>false,
        };
        let color=|p:&Parameter|matches!(&p.kind,ParameterKind::Color{..});
        let (controls,palette)=match self{
            Self::Disabled=>return Ok(None),
            Self::Automatic=>{
                let basic:Vec<_>=panel.parameters.iter().filter(|p|!p.advanced&&visible(p)&&supported(p)).collect();
                let quick=basic.iter().any(|p|p.quick);
                let controls=basic.into_iter().filter(|p|!quick||p.quick).take(5).map(|p|RadialControl::new(p.key,30.)).collect();
                let palette=panel.parameters.iter().filter(|p|!p.advanced&&visible(p)&&color(p))
                    .min_by_key(|p|if p.key=="color"{0}else{1}).map(|p|p.key);
                (controls,palette)
            }
            Self::Custom{controls,palette}=>(controls,palette),
        };
        let get=|key:&str|panel.parameters.iter().find(|p|p.key==key).ok_or_else(||format!("unknown radial parameter {key}"));
        let palette=if let Some(key)=palette{
            let p=get(key)?;
            if !color(p){return Err("radial palette must reference a color parameter".into());}
            visible(p).then(||p.clone())
        }else{None};
        let mut sectors=vec![];let mut angle=0.;let mut seen=BTreeSet::new();
        for control in controls{
            if !seen.insert(control.key){return Err("duplicate radial control".into());}
            let p=get(control.key)?;
            if !supported(p){return Err("unsupported radial control type".into());}
            if !control.degrees.is_finite()||control.degrees<20.||control.degrees>180.{return Err("invalid radial sector angle".into());}
            // Keep the angular identity stable even if a conditional control
            // is hidden. Hidden space remains inert until next invocation.
            let end=angle+control.degrees;
            if end>if palette.is_some(){300.}else{360.}{return Err("radial layout exceeds angular budget".into());}
            if visible(p){sectors.push(RadialSector{parameter:p.clone(),start:angle,end});}
            angle=end;
        }
        Ok((!sectors.is_empty()||palette.is_some()).then_some(RadialPanel{sectors,palette,palette_start:angle,family:None}))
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
/// Common optional outline parameters, selected by construction providers.
/// This is appearance, never part of a shape's mathematical definition.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
pub struct OutlineStyle{pub color:[u8;3],pub width:f64,pub opacity:f64}
impl OutlineStyle{
    pub fn parameters(color:[u8;3])->Vec<Parameter>{
        vec![Parameter::color("color","Color",color).quick("M 12 3 C 17 3 21 7 21 12 C 21 17 17 21 12 21 C 7 21 3 17 3 12 C 3 7 7 3 12 3 Z"),
            Parameter::number("width","Size",2.,0.1,100.,&[0.5,1.,2.,4.,8.,16.]).logarithmic().quick("M 3 5 L 21 5 M 3 12 L 21 12 M 3 19 L 21 19"),
            Parameter::number("opacity","Opacity",1.,0.01,1.,&[0.1,0.25,0.5,0.75,1.]).percent().quick("M 12 2 C 9 7 4 12 4 16 C 4 24 20 24 20 16 C 20 12 15 7 12 2 Z")]
    }
    pub fn validate(&self)->Result<()>{
        if !self.width.is_finite()||self.width<=0.||!self.opacity.is_finite()||!(0.01..=1.).contains(&self.opacity){return Err("invalid outline style".into());}
        Ok(())
    }
    pub fn apply(&self,paths:&mut [Primitive]){
        for p in paths{
            if let Primitive::Path{stroke:Some(stroke),..}=p{
                stroke.color=Color(self.color[0],self.color[1],self.color[2]);stroke.width=self.width;stroke.opacity=self.opacity;
            }
        }
    }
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
fn radial_layout_uses_current_tool_parameters_and_validates_custom_layouts()->Result<()>{
    let panel=ParameterPanel::new(vec![
        Parameter::number("width","Width",1.,0.1,100.,&[]).quick("M 0 0 L 1 1"),
        Parameter::toggle("lock","Lock",true),
        Parameter::color("color","Color",[1,2,3]),
    ],&Value::Null)?.unwrap();
    let auto=RadialLayout::Automatic.resolve(&panel)?.unwrap();
    assert_eq!(auto.sectors.len(),1);
    assert_eq!(auto.sectors[0].parameter.key,"width");
    assert_eq!(auto.palette.unwrap().key,"color");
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
fn radial_family_reserves_sector_without_changing_normal_slider_angles()->Result<()>{
    let panel=ParameterPanel::new(vec![
        Parameter::number("width","Width",1.,0.1,100.,&[]).quick("M 0 0 L 1 1"),
        Parameter::color("color","Color",[1,2,3]),
    ],&Value::Null)?.unwrap();
    let mut radial=RadialLayout::Automatic.resolve(&panel)?.unwrap();
    radial.add_family("Pens",vec![
        RadialVariant{id:"example.pen",label:"Pen",icon:None},
        RadialVariant{id:"example.pencil",label:"Pencil",icon:None},
    ]);
    assert_eq!(radial.sectors[0].end,30.);
    assert_eq!(radial.palette_start,30.);
    let family=radial.family.unwrap();
    assert_eq!((family.start,family.end),(330.,360.));
    assert_eq!(family.members.len(),2);
    let mut dense=RadialLayout::Custom{controls:vec![RadialControl::new("width",180.),RadialControl::new("other",180.)],palette:None}
        .resolve(&ParameterPanel::new(vec![Parameter::number("width","Width",1.,0.1,100.,&[]),Parameter::number("other","Other",1.,0.,2.,&[])],&Value::Null)?.unwrap())?.unwrap();
    dense.add_family("Pens",family.members);
    assert_eq!(dense.sectors[1].end,330.);
    assert_eq!(dense.palette_start,330.);
    Ok(())
}

//! Declarative, tool-owned parameter values. UI vocabulary is intentionally
//! closed; plugin behavior and parameter names are open.
use super::*;
use serde_json::json;

#[derive(Clone,Serialize)]
pub struct Parameter {
    pub key:&'static str,pub label:&'static str,pub default:Value,pub kind:ParameterKind,
    pub quick:bool,
    pub icon:Option<&'static str>,
    pub logarithmic:bool,
    pub percentage:bool,
    /// Discrete whole-number input, rendered as a stepper by clients.
    pub integer:bool,
}
#[derive(Clone,Serialize)]
#[serde(tag="type",rename_all="snake_case")]
pub enum ParameterKind {
    Number{min:f64,max:f64,choices:Vec<f64>},
    Color{choices:Vec<(&'static str,[u8;3])>},
    Choice{choices:Vec<(&'static str,Value)>},
}
impl Parameter{
    pub fn toggle(key:&'static str,label:&'static str,default:bool)->Self{
        Self{key,label,default:json!(default),kind:ParameterKind::Choice{choices:vec![("Off",json!(false)),("On",json!(true))]},quick:false,icon:None,logarithmic:false,percentage:false,integer:false}
    }
    pub fn number(key:&'static str,label:&'static str,default:f64,min:f64,max:f64,choices:&[f64])->Self{
        Self{key,label,default:json!(default),kind:ParameterKind::Number{min,max,choices:choices.to_vec()},quick:false,icon:None,logarithmic:false,percentage:false,integer:false}
    }
    pub fn color(key:&'static str,label:&'static str,default:[u8;3])->Self{
        Self{key,label,default:json!(default),quick:false,icon:None,logarithmic:false,percentage:false,integer:false,kind:ParameterKind::Color{choices:vec![
            ("Black",[25,25,25]),("Blue",[39,72,108]),("Red",[185,45,45]),("Green",[36,107,93]),("Purple",[112,65,150]),("Yellow",[244,207,45]),("Gray",[90,90,90]),("White",[255,255,255])
        ]}}
    }
    pub fn quick(mut self,icon:&'static str)->Self{self.quick=true;self.icon=Some(icon);self}
    pub fn logarithmic(mut self)->Self{self.logarithmic=true;self}
    pub fn percent(mut self)->Self{self.percentage=true;self}
    pub fn integer(mut self)->Self{self.integer=true;self}
    fn valid(&self,v:&Value)->bool{
        match &self.kind{
            ParameterKind::Number{min,max,..}=>v.as_f64().is_some_and(|n|n.is_finite()&&n>=*min&&n<=*max&&(!self.integer||n.fract()==0.)),
            ParameterKind::Color{..}=>serde_json::from_value::<[u8;3]>(v.clone()).is_ok(),
            ParameterKind::Choice{choices}=>choices.iter().any(|(_,x)|x==v),
        }
    }
    fn choices(&self)->Vec<(String,Value)>{
        match &self.kind{
            ParameterKind::Number{choices,..}=>choices.iter().map(|n|(n.to_string(),json!(n))).collect(),
            ParameterKind::Color{choices}=>choices.iter().map(|(l,c)|(l.to_string(),json!(c))).collect(),
            ParameterKind::Choice{choices}=>choices.iter().map(|(l,v)|(l.to_string(),v.clone())).collect(),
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
#[derive(Serialize)]
pub struct ParameterPanel{pub parameters:Vec<Parameter>,pub values:Value}
impl ParameterPanel{
    pub fn new(parameters:Vec<Parameter>,current:&Value)->Result<Option<Self>>{
        if parameters.is_empty(){return Ok(None);}
        let values=resolve_parameters(&parameters,current)?;
        Ok(Some(Self{parameters,values}))
    }
}
pub fn parameter_choices(spec:&[Parameter],current:&Value)->Result<Vec<MenuChoice>>{
    let current=resolve_parameters(spec,current)?;
    let mut result=vec![];
    for p in spec{
        for (label,value) in p.choices(){
            let mut next=current.clone();
            let checked=next[p.key]==value;
            next[p.key]=value;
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

//! Run the scenario matrix of the bundled composition. Each declared cell
//! must have a passing fixture; exact normalized aliases are counted separately.
use canvas_core::{Document,Editor,Result,run_tool_scenario,scenario_replay_groups};
use std::{collections::{BTreeMap,BTreeSet},io::Write};
fn main()->Result<()>{
    let composition=canvas_standard::contributions()?;
    let mut out=std::io::BufWriter::new(std::io::stdout().lock());
    writeln!(out,"tool\tmethod\tdevice\tstatus\tdetail")?;
    let (mut passed,mut missing,mut failed)=(0,0,0);
    let (mut executed,mut aliases)=(0,0);
    for tool in composition.tools(){
        let id=tool.id();
        let methods=tool.scenario_methods()?;
        let cases=tool.scenarios()?;
        let mut expected=BTreeSet::new();
        let mut supplied=BTreeMap::new();
        for m in methods{
            for d in m.devices{
                if !expected.insert((m.id.clone(),d)){return Err(format!("duplicate matrix cell {id}/{}",m.id).into());}
            }
        }
        for (index,case) in cases.iter().enumerate(){
            let key=(case.method.clone(),case.device.clone());
            if !expected.contains(&key){return Err(format!("undeclared scenario {id}/{key:?}").into());}
            supplied.entry(key).or_insert_with(Vec::new).push(index);
        }
        let mut outcomes=vec![None;cases.len()];
        let mut representatives=vec![0;cases.len()];
        for group in scenario_replay_groups(&cases){
            let first=group[0];
            let result=(||->Result<()>{
                let mut editor=Editor::new(Document::default(),canvas_standard::contributions()?)?;
                run_tool_scenario(&mut editor,id,&cases[first])
            })().map_err(|e|e.to_string());
            executed+=1;aliases+=group.len()-1;
            for index in group{
                outcomes[index]=Some(result.clone());representatives[index]=first;
            }
        }
        for (method,device) in expected{
            let key=(method.clone(),device.clone());
            let (status,detail)=match supplied.get(&key){
                None=>{missing+=1;("missing","no plugin fixture".into())}
                Some(indices)=>{
                    let error=indices.iter().find_map(|&i|outcomes[i].as_ref().expect("grouped replay").as_ref().err());
                    let shared=indices.iter().filter(|&&i|representatives[i]!=i).count();
                    match error{None=>{passed+=1;("pass",format!("{} scenario(s), {shared} shared normalized replay(s)",indices.len()))},
                        Some(e)=>{failed+=1;("fail",e.clone())}}
                }
            };
            writeln!(out,"{}\t{}\t{}\t{}\t{}",id,method,device,status,detail.replace(['\t','\n','\r']," "))?;
        }
    }
    out.flush()?;
    eprintln!("scenario matrix: {passed} passed, {missing} missing, {failed} failed");
    eprintln!("normalized replays: {executed} executed, {aliases} identical aliases");
    if missing>0||failed>0{return Err(format!("{missing} missing and {failed} failed scenario cells").into());}
    Ok(())
}

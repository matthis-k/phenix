//! Run the scenario matrix of the resolved composition. Missing coverage is
//! advisory; bad declarations or failing executable scenarios fail CI.
use canvas_core::{Document,Editor,Result,run_tool_scenario};
use std::{collections::{BTreeMap,BTreeSet},io::Write};
fn main()->Result<()>{
    let composition=canvas_standard::contributions()?;
    let mut out=std::io::BufWriter::new(std::io::stdout().lock());
    writeln!(out,"tool\tmethod\tdevice\tstatus\tdetail")?;
    let (mut passed,mut missing,mut failed)=(0,0,0);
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
        for case in &cases{
            let key=(case.method.clone(),case.device.clone());
            if !expected.contains(&key){return Err(format!("undeclared scenario {id}/{key:?}").into());}
            supplied.entry(key).or_insert_with(Vec::new).push(case);
        }
        for (method,device) in expected{
            let key=(method.clone(),device.clone());
            let (status,detail)=match supplied.get(&key){
                None=>{missing+=1;("missing","no plugin fixture".into())}
                Some(cases)=>{
                    let result:Result<()>=cases.iter().try_for_each(|case|{
                        let mut editor=Editor::new(Document::default(),canvas_standard::contributions()?)?;
                        run_tool_scenario(&mut editor,id,case)
                    });
                    match result{Ok(())=>{passed+=1;("pass",format!("{} scenario(s)",cases.len()))},
                        Err(e)=>{failed+=1;("fail",e.to_string())}}
                }
            };
            writeln!(out,"{}\t{}\t{}\t{}\t{}",id,method,device,status,detail.replace(['\t','\n','\r']," "))?;
        }
    }
    out.flush()?;
    eprintln!("scenario matrix: {passed} passed, {missing} missing (advisory), {failed} failed");
    if failed>0{return Err(format!("{failed} scenario cells failed").into());}
    Ok(())
}

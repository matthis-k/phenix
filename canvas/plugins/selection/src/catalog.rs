use crate::{DELETE,SELECT};
use canvas_core::ToolCatalog;
use canvas_input::{Binding,Mode,COMMAND_MODIFIERS};
use serde_json::json;

pub fn catalog()->ToolCatalog{
    let context=|name:&str|json!({"context":name});
    let mut bindings=vec![
        Binding::shortcut(&["key.v"],Mode::Select,SELECT,10),
        Binding::shortcut(&["key.l"],Mode::Select,SELECT,10).with_input(json!({"settings":{"strategy":"lasso"}})),
        Binding::shortcut(&["key.delete"],Mode::Action,DELETE,30),
        // Escape also clears the selection when there is nothing else to cancel.
        Binding{allow_during_gesture:true,..Binding::shortcut(&["key.escape"],Mode::Action,"app.cancel",31)}
            .with_input(json!({"target":SELECT,"input":context("clear")})),
    ];
    let hold=|chord:&[&str],priority|Binding{exact_modifiers:true,
        ..Binding::new(chord,&["mouse","pen","trackpad","touch"],Mode::Hold,SELECT,priority)};
    bindings.push(hold(&["key.q"],20));
    for (signal,operation) in [("mod.shift","add"),("mod.ctrl","subtract"),("mod.meta","subtract"),("mod.alt","subtract")]{
        let input=json!({"settings":{"operation":operation}});
        // Limited to this tool, so Shift keeps its meaning in brushes and construction.
        bindings.push(Binding{tools:vec![SELECT.into()],..hold(&[signal],10)}.with_input(input.clone()));
        // Temporary selection takes the same modifiers from any tool.
        bindings.push(hold(&["key.q",signal],21).with_input(input));
    }
    for modifier in COMMAND_MODIFIERS{
        bindings.push(Binding::shortcut(&[modifier,"key.v"],Mode::Action,"app.paste",40)
            .with_input(json!({"target":SELECT,"input":context("paste")})));
        for (key,command) in [("key.a","all"),("key.c","copy"),("key.x","cut"),("key.d","duplicate")]{
            bindings.push(Binding::shortcut(&[modifier,key],Mode::Action,SELECT,40).with_input(context(command)));
        }
    }
    ToolCatalog{id:"selection",tools:&[SELECT,DELETE],pinned:&[SELECT],bindings,..ToolCatalog::default()}
}

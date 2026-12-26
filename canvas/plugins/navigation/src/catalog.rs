use crate::{PAN,ZOOM};
use canvas_core::ToolCatalog;
use canvas_input::{Binding,Mode};

pub fn catalog()->ToolCatalog{
    let hold=|chord:&[&str],devices:&[&str],tool,priority|Binding::new(chord,devices,Mode::Hold,tool,priority);
    let any=&["mouse","pen","trackpad","touch"];
    ToolCatalog{
        id:"navigation",
        tools:&[PAN,ZOOM],
        compact_labels:&[("phenix.navigation.tools","View")],
        bindings:vec![
            hold(&["mouse.middle"],&["mouse","trackpad"],PAN,80),
            Binding{exact_modifiers:true,..hold(&["key.space"],any,PAN,20)},
            Binding{exact_modifiers:true,..hold(&["key.z"],any,ZOOM,20)},
        ],
        ..ToolCatalog::default()
    }
}

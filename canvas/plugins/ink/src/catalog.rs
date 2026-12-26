//! Which brushes are offered, and the bindings that reach them.
use crate::{ERASE,FINELINER,HIGHLIGHT,PENCIL,SPLIT,TOOL};
use canvas_core::ToolCatalog;
use canvas_input::{Binding,Mode};

pub fn catalog()->ToolCatalog{
    ToolCatalog{
        id:"ink",
        // From a constant fine line to pressure and textured ink.
        tools:&[FINELINER,HIGHLIGHT,TOOL,PENCIL,ERASE],
        // A multi-color test brush.
        deferred:&[SPLIT],
        approved:&[TOOL,HIGHLIGHT,FINELINER],
        pinned:&[TOOL,ERASE],
        bindings:vec![
            Binding::new(&["stylus.inverted"],&["pen"],Mode::Hold,ERASE,100),
            Binding::new(&["stylus.primary"],&["pen"],Mode::Hold,ERASE,90),
            Binding::shortcut(&["key.p"],Mode::Select,TOOL,10),
            Binding::shortcut(&["key.e"],Mode::Select,ERASE,10),
        ],
        ..ToolCatalog::default()
    }
}

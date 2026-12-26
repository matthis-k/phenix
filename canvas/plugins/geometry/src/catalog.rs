//! Families, presets and order of the construction and shape tools.
use crate::*;
use canvas_core::{no_axes,no_sides,GroupMode,PresetAxis,SideVariant,ToolCatalog,ToolFamily,ToolGroup};

const LINE:&str="phenix.geometry.construct.line";
const CIRCLE:&str="phenix.geometry.construct.circle";
const ELLIPSE:&str="phenix.geometry.construct.ellipse";
const OVAL:&str="phenix.geometry.construct.oval";
const ARC:&str=arcs::CIRCULAR_TOOL;
const ELLIPTICAL_ARC:&str=arcs::ELLIPTICAL_TOOL;
const RECTANGLE:&str="phenix.geometry.construct.rectangle";
const SQUARE:&str="phenix.geometry.construct.square";
const PARALLELOGRAM:&str="phenix.geometry.construct.parallelogram";
const QUADRILATERAL:&str="phenix.geometry.construct.quadrilateral";
const CUBIC:&str="phenix.geometry.construct.cubic";

/// Both kinds of geometry tools, shown as two modes of one group.
pub const GROUP:ToolGroup=ToolGroup{id:"phenix.geometry.tools",label:"Geometry"};

pub fn catalog()->ToolCatalog{
    ToolCatalog{
        id:"geometry",
        tools:&[
            // Construction: primitives first; tools operating on existing guides last.
            POINT_TOOL,LINE,straight::RAY_TOOL,straight::INFINITE_LINE_TOOL,ANGLE_TOOL,
            ELLIPSE,CIRCLE,ARC,ELLIPTICAL_ARC,OVAL,
            RECTANGLE,SQUARE,PARALLELOGRAM,QUADRILATERAL,
            POLYGON_FREE_TOOL,REGULAR_POLYGON_TOOL,EQUAL_POLYGON_TOOL,
            CUBIC,SEGMENT_TOOL,AREA_TOOL,SYMMETRY_TOOL,
            // Artwork shapes and the operations that reuse them.
            straight::LINE_TOOL,rounded::ELLIPSE_TOOL,TOOL,rounded::OVAL_TOOL,straight::RECT_TOOL,
            BEZIER_TOOL,"phenix.geometry.fit-bezier",OUTLINE_TOOL,FILL_TOOL,
        ],
        deferred:&[calibration::FRAME_TOOL,calibration::CALIBRATE],
        pinned:&[LINE],
        library_labels:&[(OVAL,"Stadium"),(CUBIC,"Bézier")],
        families:FAMILIES,
        modes:&[
            GroupMode{group:"canvas.construction.references",shown_as:GROUP,mode:"construct"},
            GroupMode{group:"phenix.geometry.shapes",shown_as:GROUP,mode:"draw"},
        ],
        ..ToolCatalog::default()
    }
}

const FAMILIES:&[ToolFamily]=&[
    ToolFamily{id:"line",label:"Line",selector:"Bounds",members:&[
        (LINE,"Segment"),(straight::RAY_TOOL,"Ray"),(straight::INFINITE_LINE_TOOL,"Infinite"),
    ],shared_parameters:&["line_method","curve_angle","arrow_start","arrow_end"],axes:no_axes,sides:no_sides},
    ToolFamily{id:"conic",label:"Ellipse",selector:"",members:&[
        (ELLIPSE,"Ellipse"),(CIRCLE,"Circle"),(ARC,"Arc"),(ELLIPTICAL_ARC,"Elliptical arc"),
    ],shared_parameters:&["start","end","sweep_direction"],axes:conic_axes,sides:no_sides},
    ToolFamily{id:"art-conic",label:"Ellipse",selector:"",members:&[
        (rounded::ELLIPSE_TOOL,"Ellipse"),(TOOL,"Circle"),
    ],shared_parameters:&["color","width","opacity","solid_fill"],
        axes:|_|vec![radii([rounded::ELLIPSE_TOOL,TOOL],[rounded::ELLIPSE_TOOL,TOOL])],sides:no_sides},
    ToolFamily{id:"polygon",label:"Polygon",selector:"Constraint",members:&[
        (RECTANGLE,"Rectangle"),(SQUARE,"Square"),(PARALLELOGRAM,"Parallelogram"),(QUADRILATERAL,"Free 4-sided"),
        (POLYGON_FREE_TOOL,"Free"),(REGULAR_POLYGON_TOOL,"Regular"),(EQUAL_POLYGON_TOOL,"Equal angles"),
    ],shared_parameters:&[],axes:no_axes,sides:polygon_sides},
    ToolFamily{id:"extract",label:"Extract",selector:"Target",members:&[
        (SEGMENT_TOOL,"Curve segments"),(AREA_TOOL,"Area segments"),
    ],shared_parameters:&[],axes:no_axes,sides:no_sides},
];

fn radii([free,equal]:[&'static str;2],[free_icon,equal_icon]:[&'static str;2])->PresetAxis{
    PresetAxis{key:"__preset_radii",label:"Radii",options:[("Free",free,free_icon),("Equal",equal,equal_icon)]}
}
/// Rows change bounds, columns change radii. Moving on one axis preserves the
/// setting on the other, even from a named shortcut.
fn conic_axes(id:&str)->Vec<PresetAxis>{
    let conics=[[ELLIPSE,CIRCLE],[ELLIPTICAL_ARC,ARC]];
    let Some((row,col))=conics.iter().enumerate().find_map(|(row,group)|
        group.iter().position(|&member|member==id).map(|col|(row,col)))
        else{return vec![]};
    let [full,arc]=[conics[0][col],conics[1][col]];
    vec![radii(conics[row],conics[0]),
        PresetAxis{key:"__preset_bounds",label:"Bounds",options:[("Full",full,full),("Arc",arc,arc)]}]
}
fn polygon_sides(id:&str)->Option<SideVariant>{
    use {EQUAL_POLYGON_TOOL as EQUAL,POLYGON_FREE_TOOL as FREE,REGULAR_POLYGON_TOOL as REGULAR};
    const LIMITS:[u8;2]=[3,16];
    let (sides,alias_for,default_fallback,side_fallbacks):(_,_,_,&[_])=match id{
        FREE|REGULAR=>(LIMITS,None,None,&[]),
        EQUAL=>([5,LIMITS[1]],None,None,&[(3,REGULAR),(4,RECTANGLE)]),
        RECTANGLE|PARALLELOGRAM=>([4,4],None,Some(FREE),&[]),
        SQUARE=>([4,4],Some(REGULAR),Some(REGULAR),&[]),
        QUADRILATERAL=>([4,4],Some(FREE),Some(FREE),&[]),
        _=>return None,
    };
    Some(SideVariant{sides,limits:LIMITS,alias_for,default_fallback,side_fallbacks})
}

use canvas_app::{canvas_free_string,canvas_open,canvas_tools};
use serde_json::Value;
use std::ffi::{CStr,CString};

#[test]
fn shared_ui_catalog_publishes_simple_to_complex_families()->canvas_core::Result<()>{
    let dir=std::env::temp_dir().join(format!("canvas-catalog-order-{}",std::process::id()));
    std::fs::create_dir(&dir)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    let dir=Cleanup(dir);
    let file=dir.0.join("catalog.canvas");
    let file=CString::new(file.to_str().unwrap())?;
    assert!(unsafe {
        // SAFETY: The local `file` CString holds the path until copied.
        canvas_open(file.as_ptr())
    });
    let catalog=canvas_tools();
    assert!(!catalog.is_null());
    // SAFETY: The checked catalog is an owned native CString. Parsing precedes its single
    // release.
    let json:Value=unsafe{
        let result=serde_json::from_slice(CStr::from_ptr(catalog).to_bytes());
        canvas_free_string(catalog);
        result?
    };
    let tools=json["tools"].as_array().unwrap();
    let family=|mode:&str|tools.iter().filter(|t|t["group"]["id"]==canvas_standard::GEOMETRY_GROUP && t["group"]["mode"]==mode)
        .map(|t|t["id"].as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(family("construct"),[
        "phenix.geometry.construct.point",
        "phenix.geometry.construct.line","phenix.geometry.construct.ray","phenix.geometry.construct.infinite-line",
        "phenix.geometry.construct.angle",
        "phenix.geometry.construct.ellipse","phenix.geometry.construct.circle",
        "phenix.geometry.construct.arc","phenix.geometry.construct.elliptical-arc","phenix.geometry.construct.oval",
        "phenix.geometry.construct.rectangle","phenix.geometry.construct.square",
        "phenix.geometry.construct.parallelogram","phenix.geometry.construct.quadrilateral",
        "phenix.geometry.construct.polygon","phenix.geometry.construct.regular-polygon","phenix.geometry.construct.equiangular-polygon",
        "phenix.paths.construct.cubic",
        "phenix.geometry.construct.segment","phenix.geometry.construct.area","phenix.geometry.symmetry",
    ]);
    let grouped=tools.iter().filter(|t|t["group"]["id"]==canvas_standard::GEOMETRY_GROUP && t["group"]["mode"]=="construct")
        .filter(|t|t["variant"].is_null()||t["variant"]["primary"]==t["id"]).count();
    assert_eq!(grouped,9,"Construct keeps one catalog entry per family");
    let polygon=tools.iter().filter(|t|t["variant"]["family"]=="polygon").collect::<Vec<_>>();
    assert_eq!(polygon.len(),7);
    for t in &polygon {
        assert_eq!(t["variant"]["family_label"],"Polygon");
        assert_eq!(t["variant"]["primary"],"phenix.geometry.construct.rectangle");
    }
    let choices=|n:u64|polygon.iter().filter(|t|{
        let p=&t["variant"]["polygon"];
        p["alias_for"].is_null()&&p["sides"][0].as_u64().unwrap()<=n&&n<=p["sides"][1].as_u64().unwrap()
    }).map(|t|t["variant"]["label"].as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(choices(3),["Free","Regular"]);
    assert_eq!(choices(4),["Rectangle","Parallelogram","Free","Regular"]);
    assert_eq!(choices(6),["Free","Regular","Equal angles"]);
    assert_eq!(family("draw"),[
        "phenix.geometry.line-tool","phenix.geometry.ellipse-tool","phenix.geometry.circle-tool","phenix.geometry.oval-tool",
        "phenix.geometry.rectangle-tool","phenix.paths.cubic-tool",
        "phenix.geometry.outline","phenix.geometry.fill",
    ]);
    let preset=|id:&str| &tools.iter().find(|t|t["id"]==id).unwrap()["variant"];
    let key_route=|id:&str,key:&str,index:usize| {
        let options=preset(id)["axes"].as_array().unwrap().iter().find(|a|a["key"]==key).unwrap();
        options["choices"][index][1].as_str().unwrap()
    };
    let ellipse="phenix.geometry.construct.ellipse";
    let c="phenix.geometry.construct.circle";
    let arc="phenix.geometry.construct.arc";
    let ea="phenix.geometry.construct.elliptical-arc";
    for id in [ellipse,c,arc,ea] {
        assert_eq!(preset(id)["primary"],ellipse);
        assert_eq!(preset(id)["family_label"],"Ellipse");
    }
    assert_eq!(key_route(ellipse,"__preset_radii",1),c);
    assert_eq!(key_route(c,"__preset_bounds",1),arc);
    assert_eq!(key_route(arc,"__preset_radii",0),ea);
    assert_eq!(key_route(ea,"__preset_bounds",0),ellipse);
    assert_eq!(key_route(ellipse,"__preset_bounds",1),ea);
    assert_eq!(key_route(ea,"__preset_radii",1),arc);
    let art_circle="phenix.geometry.circle-tool";
    let art_ellipse="phenix.geometry.ellipse-tool";
    assert_eq!(preset(art_circle)["primary"],art_ellipse);
    assert_eq!(key_route(art_ellipse,"__preset_radii",1),art_circle);
    assert_eq!(preset(art_circle)["axes"].as_array().unwrap().len(),1);
    assert_eq!(preset("phenix.geometry.construct.line")["selector"],"Bounds");
    assert_eq!(preset("phenix.geometry.construct.polygon")["selector"],"Constraint");
    let brushes:Vec<_>=tools.iter().filter(|t|t["id"].as_str().unwrap().starts_with("phenix.ink.")&&t["id"]!="phenix.ink.eraser")
        .map(|t|t["id"].as_str().unwrap()).collect();
    assert_eq!(brushes,[canvas_ink::FINELINER,canvas_ink::HIGHLIGHT,canvas_ink::TOOL,canvas_ink::PENCIL]);
    Ok(())
}

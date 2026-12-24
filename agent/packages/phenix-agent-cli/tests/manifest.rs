//! Plugin manifest format. The unit tests of `phenix-launcher` cover loading.
#[path = "../build/manifest.rs"]
mod manifest;
use manifest::generate;

#[test]
fn an_empty_manifest_is_valid() {
    assert_eq!(generate("{}").unwrap(), "&[\n]\n");
}

#[test]
fn an_entry_can_name_any_crate_and_take_options() {
    let code = generate(
        r#"{
            "x": {"package": "out-of-tree", "entry": "out_of_tree::definition"},
            "y": {"package": "a", "entry": "a::b", "options": {"id": "y"}}
        }"#,
    )
    .unwrap();
    for expected in [
        r#"("x", || Ok(Box::new(::out_of_tree::definition()?)))"#,
        r#"("y", || Ok(Box::new(::a::b("{\"id\":\"y\"}")?)))"#,
    ] {
        assert!(code.contains(expected), "{code}");
    }
}

#[test]
fn malformed_plugins_are_rejected() {
    for (plugin, reason) in [
        (r#"{"entry": "a::b"}"#, "missing field `package`"),
        (
            r#"{"package": "a", "entry": "a::b", "id": "x"}"#,
            "unknown field `id`",
        ),
        (
            r#"{"package": "a", "entry": "a::b(), evil"}"#,
            "crate::function",
        ),
    ] {
        let error = generate(&format!(r#"{{"p": {plugin}}}"#)).unwrap_err();
        assert!(error.contains(reason), "{plugin}: {error}");
    }
}

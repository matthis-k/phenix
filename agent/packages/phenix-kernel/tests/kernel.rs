mod support;
use phenix_graph::{
    compose::{Edit, NetworkPatch},
    process::{LocalProcessDispatcher, ProcessDispatcher},
};
use phenix_kernel::{BuildOptions, CandidateArtifacts, Contribution, Kernel, Key};
use phenix_plugin::{Failure, PluginCatalog, PluginInstance, Registrar};
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<String>>>;
struct Mark(String, Log);
impl Drop for Mark {
    fn drop(&mut self) {
        self.1.lock().unwrap().push(self.0.clone());
    }
}
struct Plugin {
    name: String,
    requires: Vec<Key>,
    log: Log,
    compile_fail: bool,
}
impl Drop for Plugin {
    fn drop(&mut self) {
        self.log
            .lock()
            .unwrap()
            .push(format!("plugin:{}", self.name));
    }
}
impl PluginInstance for Plugin {
    fn contribute(&self, r: &mut Registrar) -> Result<(), Failure> {
        let name = self.name.clone();
        let log = self.log.clone();
        let compile_fail = self.compile_fail;
        Contribution::new("main", NetworkPatch::new([]))
            .after(self.requires.clone())
            .prepare(move |_| {
                let mut context = CandidateArtifacts::default();
                log.lock().unwrap().push(format!("compose:{name}"));
                let mark = Mark(format!("engine:{name}"), log.clone());
                let n = support::sink(move |_: i64| {
                    mark.1.lock().unwrap().push(format!("execute:{}", mark.0));
                });
                context.patch = Some(NetworkPatch::new([
                    Edit::Add {
                        path: name.clone(),
                        definition: n,
                    },
                    Edit::ExposeInput {
                        name: name.clone(),
                        targets: vec![support::path(
                            if compile_fail { "missing" } else { &name },
                            "run",
                        )],
                        capacity: support::capacity(),
                    },
                ]));
                Ok(context)
            })
            .register(r)
    }
}
fn build(
    name: &str,
    (snapshots, options): (Vec<phenix_plugin::PluginSnapshot>, BuildOptions),
    dispatcher: Arc<dyn ProcessDispatcher>,
) -> Result<Kernel, phenix_kernel::ResolutionError> {
    Kernel::build_with_options(name, snapshots, options.with_dispatcher(dispatcher))
}
fn snapshots(
    a: Vec<Key>,
    b: Vec<Key>,
    compile_fail: bool,
    log: &Log,
) -> (Vec<phenix_plugin::PluginSnapshot>, BuildOptions) {
    let options = BuildOptions::default();
    let mut catalog = PluginCatalog::new();
    let key = catalog.register("alpha", |p: Plugin| Ok(p)).unwrap();
    let other = catalog.register("beta", |p: Plugin| Ok(p)).unwrap();
    let mut set = catalog.instance();
    let first = set
        .load(
            &key,
            Plugin {
                name: "alpha".into(),
                requires: a,
                log: log.clone(),
                compile_fail,
            },
        )
        .unwrap();
    let second = set
        .load(
            &other,
            Plugin {
                name: "beta".into(),
                requires: b,
                log: log.clone(),
                compile_fail: false,
            },
        )
        .unwrap();
    (vec![second, first], options)
}
#[test]
fn loader_order_execution_and_lifetimes() {
    let log = Log::default();
    let kernel = build(
        "test",
        snapshots(vec![Key::new("beta", "main")], vec![], false, &log),
        Arc::new(LocalProcessDispatcher),
    )
    .unwrap();
    assert_eq!(*log.lock().unwrap(), ["compose:beta", "compose:alpha"]);
    support::run(&kernel, "alpha", 4);
    assert_eq!(log.lock().unwrap().last().unwrap(), "execute:engine:alpha");
    drop(kernel);
    let log = log.lock().unwrap();
    let position = |event: String| log.iter().position(|entry| *entry == event).unwrap();
    for name in ["alpha", "beta"] {
        for other in ["alpha", "beta"] {
            assert!(position(format!("engine:{name}")) < position(format!("plugin:{other}")));
        }
    }
}
#[test]
fn dependencies_fail_before_composition() {
    for (a, b, expected) in [
        (vec![Key::new("absent", "main")], vec![], "missing"),
        (
            vec![Key::new("beta", "main")],
            vec![Key::new("alpha", "main")],
            "cycle",
        ),
        (vec![Key::new("alpha", "main")], vec![], "cycle"),
        (
            vec![Key::new("beta", "main"); 2],
            vec![],
            "duplicate dependency",
        ),
    ] {
        let log = Log::default();
        let error = build(
            "test",
            snapshots(a, b, false, &log),
            Arc::new(LocalProcessDispatcher),
        )
        .err()
        .unwrap();
        assert!(error.to_string().contains(expected), "{error}");
        assert!(
            !log.lock()
                .unwrap()
                .iter()
                .any(|s| s.starts_with("compose:"))
        );
    }
    let log = Log::default();
    let (mut selected, options) = snapshots(vec![], vec![], false, &log);
    selected.push(selected[0].clone());
    assert!(
        build(
            "test",
            (selected, options),
            Arc::new(LocalProcessDispatcher)
        )
        .err()
        .unwrap()
        .to_string()
        .contains("duplicate snapshot owner")
    );
}
#[test]
fn compile_failure_releases_every_plugin() {
    let log = Log::default();
    assert!(
        build(
            "test",
            snapshots(vec![], vec![], true, &log),
            Arc::new(LocalProcessDispatcher)
        )
        .is_err()
    );
    let log = log.lock().unwrap();
    for name in ["alpha", "beta"] {
        assert!(log.contains(&format!("plugin:{name}")), "{log:?}");
    }
}

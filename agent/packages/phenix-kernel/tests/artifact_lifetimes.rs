mod support;
use phenix_graph::{
    compose::{Edit, NetworkPatch},
    process::LocalProcessDispatcher,
};
use phenix_kernel::{BuildOptions, CandidateArtifacts, Contribution, Kernel, Key};
use phenix_plugin::{Failure, PluginInstance, Registrar};
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<String>>>;

struct Mark(String, Log);
impl Mark {
    fn touch(&self) {
        assert!(!self.0.is_empty());
    }
}
impl Drop for Mark {
    fn drop(&mut self) {
        self.1.lock().unwrap().push(self.0.clone());
    }
}

struct Plugin {
    log: Log,
    failure: &'static str,
}
impl Drop for Plugin {
    fn drop(&mut self) {
        self.log.lock().unwrap().push("lease".into());
    }
}
impl PluginInstance for Plugin {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        for name in ["a", "b"] {
            let log = self.log.clone();
            let failure = self.failure;
            Contribution::new(name, NetworkPatch::new([]))
                .after((name == "b").then(|| Key::new("plugin", "a")))
                .prepare(move |_| {
                    let mut artifacts = CandidateArtifacts::default();
                    artifacts.export(Mark(format!("export:{name}"), log.clone()))?;
                    let engine = Mark(format!("engine:{name}"), log.clone());
                    let definition = support::function(move |value: i64| {
                        engine.touch();
                        value
                    });
                    let mut edits = vec![Edit::Add {
                        path: name.into(),
                        definition,
                    }];
                    if failure == "compile" && name == "a" {
                        edits.push(Edit::AddSource("missing".into()));
                    }
                    artifacts.patch = Some(NetworkPatch::new(edits));
                    if failure == "compose" {
                        return Err("composition failed".into());
                    }
                    Ok(artifacts)
                })
                .register(registrar)?;
        }
        Ok(())
    }
}

#[test]
fn artifacts_and_engine_drop_before_plugin_leases_on_success_and_build_failure() {
    for failure in ["", "compose", "compile"] {
        let log = Log::default();
        let snapshot = support::snapshot(
            "plugin",
            Plugin {
                log: log.clone(),
                failure,
            },
        );
        let result = Kernel::build_with_options(
            "drop-order",
            [snapshot],
            BuildOptions::default().with_dispatcher(Arc::new(LocalProcessDispatcher)),
        );
        if failure.is_empty() {
            let kernel = result.unwrap();
            assert!(log.lock().unwrap().is_empty());
            drop(kernel);
        } else {
            drop(result.err().expect(failure));
        }
        let events = log.lock().unwrap();
        assert_eq!(
            events.last().map(String::as_str),
            Some("lease"),
            "{failure}: {events:?}"
        );
        assert!(events.iter().any(|event| event.starts_with("export:")));
        assert!(events.iter().any(|event| event.starts_with("engine:")));
    }
}

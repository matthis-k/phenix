use phenix_graph::{compose::NetworkPatch, process::LocalProcessDispatcher};
use phenix_kernel::{Contribution, Kernel, Key, ResolutionError};
use phenix_plugin::{Failure, PluginCatalog, PluginInstance, Registrar};
use std::{error::Error, fmt, sync::Arc};

#[derive(Debug)]
struct Cause(Arc<()>);
impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("original callback cause")
    }
}
impl Error for Cause {}

struct Plugin {
    panics: bool,
    identity: Arc<()>,
}
impl PluginInstance for Plugin {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        let panics = self.panics;
        let identity = self.identity.clone();
        Contribution::new("callback", NetworkPatch::new([]))
            .prepare(move |_| {
                assert!(!panics, "deliberate preparation panic");
                Err(Box::new(Cause(identity.clone())))
            })
            .register(registrar)
    }
}

fn assert_cause(error: &dyn Error, identity: &Arc<()>) {
    let mut source = error.source();
    while let Some(error) = source {
        if let Some(cause) = error.downcast_ref::<Cause>() {
            assert!(Arc::ptr_eq(&cause.0, identity));
            return;
        }
        source = error.source();
    }
    panic!("original typed callback cause missing from source chain");
}

fn build(panics: bool, identity: &Arc<()>) -> ResolutionError {
    let mut catalog = PluginCatalog::new();
    let key = catalog
        .register("plugin", |plugin: Plugin| Ok(plugin))
        .unwrap();
    let mut plugins = catalog.instance();
    let identity = identity.clone();
    let snapshot = plugins.load(&key, Plugin { panics, identity }).unwrap();
    let error = Kernel::build("callback", [snapshot], Arc::new(LocalProcessDispatcher))
        .err()
        .unwrap();
    assert!(
        matches!(&error, ResolutionError::Composition { contribution, .. }
        if *contribution == Key::new("plugin", "callback"))
    );
    error
}

#[test]
fn a_preparation_error_keeps_its_source_and_contribution() {
    let identity = Arc::new(());
    assert_cause(&build(false, &identity), &identity);
}

#[test]
fn a_panicking_preparation_fails_the_build() {
    let error = build(true, &Arc::new(()));
    assert!(
        error.to_string().contains("plugin preparation panicked"),
        "{error}"
    );
}

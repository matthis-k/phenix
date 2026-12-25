//! Paired public-API Kernel fixtures. Includes real preparation and self-imports.
use phenix_graph::{
    ComponentDef, Contract, Value,
    compose::{Edit, NetworkPatch},
    network::PortPath,
    process::LocalProcessDispatcher,
};
use phenix_kernel::{
    BuildOptions, CandidateArtifacts, ContractDefinition, Contribution, Kernel, Key,
};
use phenix_plugin::{Failure, PluginCatalog, PluginInstance, PluginSnapshot, Registrar};
use std::{
    num::NonZeroUsize,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

#[derive(Default)]
pub struct Counts {
    pub prepared: AtomicUsize,
    pub dropped: AtomicUsize,
}
struct Artifact(Arc<Counts>);
impl Drop for Artifact {
    fn drop(&mut self) {
        self.0.dropped.fetch_add(1, Ordering::SeqCst);
    }
}
pub struct Plugin {
    pub n: usize,
    pub previews: bool,
    pub revision: i64,
    pub counts: Arc<Counts>,
}
fn contract() -> Contract {
    Contract::new(
        "q3/identity",
        ComponentDef::map(|n: i64| n).interface().clone(),
    )
    .unwrap()
}
fn port(process: &str, port: &str) -> PortPath {
    PortPath {
        process: process.into(),
        port: port.into(),
    }
}
fn patch(i: usize, increment: i64) -> NetworkPatch {
    let path = format!("unit{i:04}");
    let input = format!("in{i:04}");
    let output = format!("out{i:04}");
    NetworkPatch::new([
        Edit::Add {
            path: path.clone(),
            definition: Arc::new(
                ComponentDef::map(move |n: i64| n + increment)
                    .claim(&contract())
                    .unwrap(),
            ),
        },
        Edit::ExposeInput {
            name: input,
            targets: vec![port(&path, "input")],
            capacity: NonZeroUsize::new(1).unwrap(),
        },
        Edit::ExposeOutput {
            name: output,
            from: port(&path, "output"),
        },
    ])
}
impl PluginInstance for Plugin {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        registrar.add(ContractDefinition {
            id: "identity".into(),
            contract: contract(),
        })?;
        for i in 0..self.n {
            let id = format!("c{i:04}");
            let mut contribution = Contribution::new(&id, patch(i, self.revision));
            if i != 0 {
                contribution = contribution.after([Key::new("q3", format!("c{:04}", i - 1))]);
            }
            if self.previews {
                contribution = contribution
                    .offer(
                        format!("offer{i:04}"),
                        format!("unit{i:04}"),
                        Key::new("q3", "identity"),
                    )
                    .import(format!("self{i:04}"), Key::new("q3", "identity"));
                // Select this exact self offer through the host policy.
            }
            let previews = self.previews;
            let revision = self.revision;
            let counts = self.counts.clone();
            contribution
                .prepare(move |context| {
                    counts.prepared.fetch_add(1, Ordering::SeqCst);
                    let expected = i + usize::from(previews);
                    assert_eq!(context.inspect_network()?.processes().len(), expected);
                    if previews {
                        assert_eq!(
                            context.bind_import(&format!("self{i:04}"))?.path(),
                            format!("unit{i:04}")
                        );
                    }
                    let mut artifacts = CandidateArtifacts::default();
                    artifacts.export(Artifact(counts.clone()))?;
                    // The final payload is intentionally not the preview payload.
                    artifacts.patch = Some(patch(i, revision + 1));
                    Ok(artifacts)
                })
                .register(registrar)?;
        }
        Ok(())
    }
}

pub fn options(n: usize, previews: bool) -> BuildOptions {
    let mut options = BuildOptions::default();
    for i in 0..n {
        let key = Key::new("q3", format!("c{i:04}"));
        options.inspect_network.insert(key);
        if previews {
            options.imports.selections.insert(
                Key::new("q3", format!("self{i:04}")),
                Key::new("q3", format!("offer{i:04}")),
            );
        }
    }
    options
}

pub fn snapshot(plugin: Plugin) -> PluginSnapshot {
    let mut catalog = PluginCatalog::new();
    let key = catalog.register("q3", |plugin: Plugin| Ok(plugin)).unwrap();
    catalog.instance().load(&key, plugin).unwrap()
}

pub fn build(n: usize, previews: bool, configure: fn(&mut BuildOptions)) {
    let counts = Arc::new(Counts::default());
    let snapshots = [snapshot(Plugin {
        n,
        previews,
        revision: 1,
        counts: counts.clone(),
    })];
    let mut options = options(n, previews);
    configure(&mut options);
    let kernel = Kernel::build_with_options(
        "q3",
        snapshots,
        options.with_dispatcher(Arc::new(LocalProcessDispatcher)),
    )
    .unwrap();
    assert_eq!(counts.prepared.load(Ordering::SeqCst), n);
    assert_eq!(kernel.compiled().processes().len(), n);
    let input = format!("in{:04}", n - 1);
    let output = format!("out{:04}", n - 1);
    kernel.inject(&input, Value::local(1_i64)).unwrap();
    kernel.run_steps(10_000).unwrap();
    kernel
        .with_session(|session| {
            assert_eq!(
                session
                    .take_output(&output)
                    .unwrap()
                    .unwrap()
                    .value()
                    .borrow::<i64>(),
                Some(&3)
            );
        })
        .unwrap();
    drop(kernel);
    assert_eq!(counts.dropped.load(Ordering::SeqCst), n);
}

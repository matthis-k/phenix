#![allow(unexpected_cfgs)]
mod support;
use phenix_graph::{
    ContractValue, Interface, PortDef, Schema, Value,
    component::ComponentDef,
    compose::{Edit, NetworkPatch},
    contract::Contract,
    network::NetworkBuilder,
    process::{LocalProcessDispatcher, Process, ProcessContext, ProcessEmission, Step},
    runtime::Readiness,
};
use phenix_kernel::{BuildOptions, ContractDefinition, Contribution, Kernel, Key, ResolutionError};
use phenix_plugin::{Failure, PluginInstance, Registrar};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

#[cfg(not(feature = "independently-compiled-consumer"))]
#[path = "fixtures/host_portable_consumer.rs"]
mod consumer;
#[cfg(feature = "independently-compiled-consumer")]
use host_portable_consumer as consumer;

macro_rules! portable {
    ($name:ident, $schema:literal, $codec:literal) => {
        struct $name(i64);
        impl ContractValue for $name {
            fn schema() -> Schema {
                Schema {
                    name: $schema.into(),
                    revision: 1,
                    structure: "record{value:i64}".into(),
                    codec: $codec.into(),
                }
            }
            fn encode(&self) -> Vec<u8> {
                self.0.to_le_bytes().to_vec()
            }
            fn decode(bytes: &[u8]) -> Result<Self, phenix_graph::Failure> {
                Ok(Self(i64::from_le_bytes(bytes.try_into().map_err(
                    |cause| phenix_graph::Failure::external("invalid i64", cause),
                )?)))
            }
        }
    };
}
mod definition {
    use super::*;
    portable!(Request, "host-portable/request", "i64-le-v1");
    portable!(Response, "host-portable/response", "i64-le-v1");
    pub fn contract() -> Contract {
        Contract::new(
            "host-portable/transform@1",
            Arc::new(
                Interface::new(
                    [
                        PortDef::wire::<Request>("left").unwrap(),
                        PortDef::wire::<Request>("right").unwrap(),
                    ],
                    [PortDef::wire::<Response>("value").unwrap()],
                )
                .unwrap(),
            ),
        )
        .unwrap()
    }
    pub struct Plugin;
    impl PluginInstance for Plugin {
        fn contribute(&self, into: &mut Registrar) -> Result<(), Failure> {
            into.add(ContractDefinition {
                id: "transform".into(),
                contract: contract(),
            })
        }
    }
}
mod provider {
    use super::*;
    portable!(Request, "host-portable/request", "i64-le-v1");
    portable!(Response, "host-portable/response", "i64-le-v1");
    portable!(WrongCodec, "host-portable/request", "incompatible-codec");
    #[derive(Clone, Copy, Debug)]
    pub enum Fault {
        None,
        MissingClaim,
        Codec,
        MissingInput,
    }
    #[derive(Clone)]
    pub struct Plugin {
        pub path: &'static str,
        pub nested: bool,
        pub increment: i64,
        pub fault: Fault,
    }
    struct Worker {
        increment: i64,
        emitted: bool,
    }
    impl Process for Worker {
        fn step(&mut self, context: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
            if self.emitted {
                self.emitted = false;
                return Ok(Step::Complete);
            }
            if context.is_closed("left") || context.is_closed("right") {
                return Ok(Step::Finished);
            }
            let left = Request::decode(
                context
                    .take("left")
                    .ok_or_else(|| {
                        phenix_graph::Failure::application_message("missing left input")
                    })?
                    .bytes(),
            )?
            .0;
            let right = Request::decode(
                context
                    .take("right")
                    .ok_or_else(|| {
                        phenix_graph::Failure::application_message("missing right input")
                    })?
                    .bytes(),
            )?
            .0;
            self.emitted = true;
            Ok(Step::Emit(ProcessEmission::new(
                "value",
                Value::of(Response(left * 10 + right + self.increment)),
            )))
        }
    }
    impl PluginInstance for Plugin {
        fn contribute(&self, into: &mut Registrar) -> Result<(), Failure> {
            let left = if matches!(self.fault, Fault::Codec) {
                PortDef::wire::<WrongCodec>("left").unwrap()
            } else {
                PortDef::wire::<Request>("left").unwrap()
            };
            let mut inputs = vec![left];
            if !matches!(self.fault, Fault::MissingInput) {
                inputs.push(PortDef::wire::<Request>("right").unwrap());
            }
            let interface = Arc::new(
                Interface::new(inputs, [PortDef::wire::<Response>("value").unwrap()]).unwrap(),
            );
            let increment = self.increment;
            let mut component = ComponentDef::primitive(
                interface.clone(),
                Arc::new(move || Worker {
                    increment,
                    emitted: false,
                }),
            );
            if !matches!(self.fault, Fault::MissingClaim) {
                // A malformed advertised definition is independently rejected by
                // the host's contract catalog, not by sharing A's Rust types.
                let claim = Contract::new(definition::contract().id(), interface).unwrap();
                component = component.claim(&claim).unwrap();
            }
            if self.nested {
                for name in ["worker", "inside"] {
                    let mut child = NetworkBuilder::new();
                    let claims = component.claims().to_vec();
                    let node = child.add(name, Arc::new(component)).unwrap();
                    child
                        .expose_input_dynamic(
                            "left",
                            &node.input_endpoint("left").unwrap(),
                            support::capacity(),
                        )
                        .unwrap();
                    if !matches!(self.fault, Fault::MissingInput) {
                        child
                            .expose_input(
                                "right",
                                node.wire_input::<Request>("right").unwrap(),
                                support::capacity(),
                            )
                            .unwrap();
                    }
                    child
                        .expose_output("value", node.wire_output::<Response>("value").unwrap())
                        .unwrap();
                    for claim in claims {
                        child.claim(&claim).unwrap();
                    }
                    component = ComponentDef::composite(child.build().unwrap());
                }
            }
            Contribution::new(
                "main",
                NetworkPatch::new([Edit::Add {
                    path: self.path.into(),
                    definition: Arc::new(component),
                }]),
            )
            .offer("service", self.path, Key::new("definition", "transform"))
            .register(into)
        }
    }
}

fn options(providers: &BTreeMap<&str, provider::Plugin>, owner: &str) -> BuildOptions {
    let mut options = BuildOptions::default();
    options.imports.selections.insert(
        Key::new("consumer", "transform"),
        Key::new(owner, "service"),
    );
    for config in providers.values() {
        let physical = if config.nested {
            format!("{}/inside/worker", config.path)
        } else {
            config.path.into()
        };
        options.execution.readiness.insert(physical, Readiness::ALL);
    }
    options
}
type Observed = Arc<Mutex<Vec<i64>>>;
fn build(
    owner: &str,
    providers: &BTreeMap<&'static str, provider::Plugin>,
    observed: &Observed,
) -> Result<Kernel, ResolutionError> {
    let snapshots = [
        support::snapshot("consumer", consumer::Plugin(observed.clone())),
        support::snapshot("definition", definition::Plugin),
    ]
    .into_iter()
    .chain(
        providers
            .iter()
            .map(|(owner, plugin)| support::snapshot(owner, plugin.clone())),
    );
    Kernel::build_with_options(
        "portable",
        snapshots,
        options(providers, owner).with_dispatcher(Arc::new(LocalProcessDispatcher)),
    )
}
fn execute(kernel: &Kernel, left: i64, right: i64) {
    kernel
        .inject("left", Value::of(consumer::Request(left)))
        .unwrap();
    kernel
        .inject("right", Value::of(consumer::Request(right)))
        .unwrap();
    kernel.run_steps(100).unwrap();
    let failure = kernel
        .with_session(|session| {
            session
                .failure()
                .map(phenix_graph::Failure::summary)
                .map(str::to_owned)
        })
        .unwrap();
    assert!(failure.is_none(), "{failure:?}");
}
#[test]
fn host_selects_portable_node_or_nested_module_and_rejects_bad_providers() {
    let providers = BTreeMap::from([
        (
            "node-provider",
            provider::Plugin {
                path: "initial-node",
                nested: false,
                increment: 100,
                fault: provider::Fault::None,
            },
        ),
        (
            "module-provider",
            provider::Plugin {
                path: "initial-module",
                nested: true,
                increment: 200,
                fault: provider::Fault::None,
            },
        ),
    ]);
    let observed = Observed::default();
    for (owner, expected) in [("node-provider", 123), ("module-provider", 223)] {
        let kernel = build(owner, &providers, &observed).unwrap();
        execute(&kernel, 2, 3);
        assert_eq!(observed.lock().unwrap().pop(), Some(expected));
        for fault in [
            provider::Fault::MissingClaim,
            provider::Fault::Codec,
            provider::Fault::MissingInput,
        ] {
            let mut broken = providers.clone();
            broken.get_mut(owner).unwrap().fault = fault;
            assert!(build(owner, &broken, &observed).is_err(), "{fault:?}");
        }
        // A provider's private path is not part of the contract.
        let mut renamed = providers.clone();
        renamed.get_mut(owner).unwrap().path = "renamed";
        let kernel = build(owner, &renamed, &observed).unwrap();
        execute(&kernel, 2, 3);
        assert_eq!(observed.lock().unwrap().pop(), Some(expected));
    }
}
#[cfg(not(feature = "independently-compiled-consumer"))]
#[test]
fn independently_compiled_consumer_executes() {
    let output_dir = tempfile::tempdir().unwrap();
    let source = std::path::Path::new(file!());
    let fixtures = if source.is_absolute() {
        source.parent().unwrap().join("fixtures")
    } else {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
    };
    let output = std::process::Command::new(env!("CARGO"))
        .args(["test", "--offline", "--manifest-path"])
        .arg(fixtures.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(output_dir.path())
        .args(["--test", "host_portable_contracts"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

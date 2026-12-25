mod support;
use phenix_graph::{compose::NetworkPatch, process::LocalProcessDispatcher};
use phenix_kernel::{BuildOptions, ContractDefinition, Kernel, Key};
use phenix_plugin::{Failure, PluginInstance, Registrar};
use std::sync::Arc;

#[derive(Clone, Copy)]
struct Plugin {
    claim: bool,
    missing_path: bool,
}
impl PluginInstance for Plugin {
    fn contribute(&self, into: &mut Registrar) -> Result<(), Failure> {
        into.add(ContractDefinition {
            id: "definition".into(),
            contract: support::contract("example/service@1"),
        })?;
        support::contribution("consumer", NetworkPatch::new([]))
            .import("request", Key::new("provider", "definition"))
            .register(into)?;
        support::contribution(
            "main",
            support::patch("service", self.claim, 1, "example/service@1"),
        )
        .offer(
            "offer",
            if self.missing_path {
                "absent"
            } else {
                "service"
            },
            Key::new("provider", "definition"),
        )
        .register(into)?;
        Ok(())
    }
}

#[test]
fn offers_require_a_claimed_component_and_a_valid_host_selection() {
    for failure in [None, Some("claim"), Some("path"), Some("selection")] {
        let mut options = BuildOptions::default();
        let snapshot = support::snapshot(
            "provider",
            Plugin {
                claim: failure != Some("claim"),
                missing_path: failure == Some("path"),
            },
        );
        if failure == Some("selection") {
            options.imports.selections.insert(
                Key::new("provider", "request"),
                Key::new("provider", "absent"),
            );
        }
        let result = Kernel::build_with_options(
            [snapshot],
            options.with_dispatcher(Arc::new(LocalProcessDispatcher)),
        );
        let Some(failure) = failure else {
            result.unwrap();
            continue;
        };
        let error = result.err().unwrap();
        if failure == "claim" {
            let phenix_kernel::ResolutionError::Interface { cause, .. } = &error else {
                panic!("{error}");
            };
            let phenix_graph::NetworkError::Interface(cause) = cause.as_ref() else {
                panic!("{error}");
            };
            assert!(matches!(
                cause.reason.as_ref(),
                phenix_graph::interface::InterfaceReason::MissingExplicitClaim { contract }
                    if contract.as_ref() == "example/service@1"
            ));
        }
        let expected = if failure == "claim" {
            "claim"
        } else {
            "absent"
        };
        assert!(error.to_string().contains(expected), "{failure}: {error}");
    }
}

struct Thief;
impl PluginInstance for Thief {
    fn contribute(&self, into: &mut Registrar) -> Result<(), Failure> {
        support::contribution("thief", NetworkPatch::new([]))
            .after([Key::new("provider", "main")])
            .offer("stolen", "service", Key::new("provider", "definition"))
            .register(into)
    }
}
#[test]
fn a_contribution_cannot_offer_a_component_that_another_one_added() {
    let provider = Plugin {
        claim: true,
        missing_path: false,
    };
    let mut options = BuildOptions::default();
    options.imports.selections.insert(
        Key::new("provider", "request"),
        Key::new("provider", "offer"),
    );
    let error = Kernel::build_with_options(
        [
            support::snapshot("provider", provider),
            support::snapshot("foreign", Thief),
        ],
        options.with_dispatcher(Arc::new(LocalProcessDispatcher)),
    )
    .err()
    .unwrap();
    assert!(error.to_string().contains("origin mismatch"), "{error}");
}

#[test]
fn placement_requires_an_enabled_single_definition() {
    use phenix_kernel::{ConfigurationError, Contribution, ResolutionError};
    struct Provider;
    impl PluginInstance for Provider {
        fn contribute(&self, into: &mut Registrar) -> Result<(), Failure> {
            let contract = support::contract("example/service@1");
            into.add(ContractDefinition {
                id: "contract".into(),
                contract: contract.clone(),
            })?;
            let component = |id| {
                Contribution::offered_component(
                    id,
                    id,
                    id,
                    Key::new("provider", "contract"),
                    &contract,
                    (*support::definition(false, 1, "example/service@1")).clone(),
                )
            };
            component("movable")?.register(into)?;
            component("prepared")?
                .prepare(|_| panic!("fixed preparation must not run"))
                .register(into)
        }
    }
    let snapshot = support::snapshot("provider", Provider);
    let build = |enable: &str, place: &str| {
        let options = BuildOptions {
            enabled_contributions: Some([Key::new("provider", enable)].into()),
            component_placements: [(Key::new("provider", place), "target".into())].into(),
            ..Default::default()
        };
        Kernel::build_with_options([snapshot.clone()], options)
    };
    let kernel = build("movable", "movable").unwrap();
    assert!(kernel.compiled().inspect("target").is_ok());
    assert!(kernel.compiled().inspect("movable").is_err());
    assert!(
        matches!(build("movable", "prepared"), Err(ResolutionError::Invalid(cause)) if matches!(*cause, ConfigurationError::UnknownOffer { .. }))
    );
    assert!(
        matches!(build("prepared", "prepared"), Err(ResolutionError::Invalid(cause)) if matches!(*cause, ConfigurationError::FixedPlacement { .. }))
    );
}

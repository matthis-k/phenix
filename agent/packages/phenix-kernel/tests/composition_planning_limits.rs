#[path = "../benches/support/composition_cases.rs"]
mod cases;
mod support;
use phenix_graph::{
    compose::{ComposeError, PlanningLimits},
    process::LocalProcessDispatcher,
};
use phenix_kernel::{Kernel, ResolutionError};
use std::{
    error::Error,
    sync::{Arc, atomic::Ordering},
};

fn attempt(
    n: usize,
    previews: bool,
    limit: usize,
) -> (Result<Kernel, ResolutionError>, Arc<cases::Counts>) {
    let counts = Arc::new(cases::Counts::default());
    let snapshot = cases::snapshot(cases::Plugin {
        n,
        previews,
        revision: 1,
        counts: counts.clone(),
    });
    let mut options = cases::options(n, previews);
    options.planning_limits = PlanningLimits { max_units: limit };
    (
        Kernel::build_with_options(
            "planning-limit",
            [snapshot],
            options.with_dispatcher(Arc::new(LocalProcessDispatcher)),
        ),
        counts,
    )
}

fn minimum(n: usize, previews: bool) -> usize {
    let (mut low, mut high) = (0, 1_000_000);
    assert!(attempt(n, previews, high).0.is_ok());
    while low < high {
        let middle = low + (high - low) / 2;
        match attempt(n, previews, middle).0 {
            Ok(_) => high = middle,
            Err(error) => {
                assert_eq!(
                    error.source().unwrap().downcast_ref::<ComposeError>(),
                    Some(&ComposeError::PlanningBudgetExceeded { limit: middle })
                );
                low = middle + 1;
            }
        }
    }
    low
}

#[test]
fn default_success_envelope_real_prefixes_and_previews() {
    for n in [16, 32] {
        cases::build(n, false, |_| {});
        cases::build(n, true, |_| {});
    }
    let preview32 = minimum(32, true);
    println!(
        "default success envelope: Kernel32 real-write prefixes+previews exact_planning_units={preview32}"
    );
    let (result, _) = attempt(64, true, 1_000_000);
    assert!(matches!(
        result
            .err()
            .unwrap()
            .source()
            .unwrap()
            .downcast_ref::<ComposeError>(),
        Some(ComposeError::PlanningBudgetExceeded { limit: 1_000_000 })
    ));
    assert!(attempt(64, true, 50_000_000).0.is_ok());
}

#[test]
fn cumulative_counter_covers_every_prefix_and_preview_with_exact_retry_and_cleanup() {
    let plain = minimum(4, false);
    let previews = minimum(4, true);
    assert!(previews > plain);
    let single = minimum(1, true);
    assert!(previews > 4 * single);
    for (preview, total) in [(false, plain), (true, previews)] {
        for limit in [0, single, total - 1] {
            let (result, counts) = attempt(4, preview, limit);
            let error = result.err().expect("whole build must exhaust");
            assert_eq!(
                error.source().unwrap().downcast_ref::<ComposeError>(),
                Some(&ComposeError::PlanningBudgetExceeded { limit })
            );
            assert_eq!(
                counts.dropped.load(Ordering::SeqCst),
                counts.prepared.load(Ordering::SeqCst)
            );
            if limit == 0 && preview {
                assert_eq!(counts.prepared.load(Ordering::SeqCst), 0);
            }
        }
        let (result, counts) = attempt(4, preview, total);
        drop(result.unwrap());
        assert_eq!(counts.prepared.load(Ordering::SeqCst), 4);
        assert_eq!(counts.dropped.load(Ordering::SeqCst), 4);
    }
    println!(
        "Kernel4 exact planning units: main_only={plain} with_previews={previews}; single_preview={single}"
    );
}

#[test]
fn later_valid_batch_cannot_repair_a_rejected_kernel_prefix() {
    use phenix_graph::{
        ComponentDef, GraphOrigin, NetworkBuilder,
        compose::{Composer, Edit, NetworkPatch, Registration},
    };
    use phenix_kernel::{BuildOptions, CandidateArtifacts, Contribution};
    use phenix_plugin::{Failure, PluginInstance, Registrar};
    use std::sync::atomic::AtomicUsize;
    fn patches() -> [NetworkPatch; 2] {
        [
            NetworkPatch::new([Edit::AddSource("future".into())]),
            NetworkPatch::new([Edit::Add {
                path: "future".into(),
                definition: Arc::new(ComponentDef::source(|| [1_i64].into_iter())),
            }]),
        ]
    }
    struct Prefix(Arc<AtomicUsize>);
    impl PluginInstance for Prefix {
        fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
            for (i, patch) in patches().into_iter().enumerate() {
                let called = self.0.clone();
                Contribution::new(format!("c{i}"), patch)
                    .prepare(move |_| {
                        called.fetch_add(1, Ordering::SeqCst);
                        Ok(CandidateArtifacts::default())
                    })
                    .register(registrar)?;
            }
            Ok(())
        }
    }
    let called = Arc::new(AtomicUsize::new(0));
    let snapshot = support::snapshot("prefix", Prefix(called.clone()));
    let options = BuildOptions::default();
    assert!(matches!(
        Kernel::build_with_options(
            "prefix",
            [snapshot],
            options.with_dispatcher(Arc::new(LocalProcessDispatcher))
        ),
        Err(ResolutionError::Compilation { .. })
    ));
    assert_eq!(called.load(Ordering::SeqCst), 1);
    let mut batch = Composer::new(NetworkBuilder::new().build().unwrap()).unwrap();
    batch
        .register(
            patches().into_iter().enumerate().map(|(i, patch)| {
                Registration::new(i.to_string(), [], GraphOrigin::default(), patch)
            }),
        )
        .unwrap();
    assert_eq!(batch.current().compiled().processes().len(), 1);
}

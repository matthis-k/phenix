//! Terminal outcomes are final: cancellation cannot rewrite a failure or
//! completion, nor discard captures retained for inspection after failure.
use phenix_graph::{
    Value,
    interface::{Interface, PortDef},
    network::NetworkBuilder,
    process::{Process, ProcessContext, ProcessEmission, Step},
    runtime::SessionState,
};
use std::{num::NonZeroUsize, sync::Arc};

#[test]
fn cancellation_cannot_overwrite_completed_session() {
    let graph = NetworkBuilder::new().build().unwrap().compile().unwrap();
    let mut session = graph.start();
    assert_eq!(session.state(), SessionState::Completed);

    session.cancel();
    assert_eq!(session.state(), SessionState::Completed);
}

struct FailAfterCapture {
    emitted: bool,
}

impl Process for FailAfterCapture {
    fn step(&mut self, _: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
        if self.emitted {
            return Err(phenix_graph::Failure::application_message(
                "deliberate failure after accepted capture",
            ));
        }
        self.emitted = true;
        Ok(Step::Emit(ProcessEmission::new("out", Value::local(7_i64))))
    }
}

#[test]
fn failed_session_keeps_committed_capture_after_cancellation() {
    let mut builder = NetworkBuilder::new();
    let source = builder
        .node(
            "source",
            Arc::new(
                Interface::new(
                    [PortDef::local::<()>("run")],
                    [PortDef::local::<i64>("out")],
                )
                .unwrap(),
            ),
            Arc::new(|| FailAfterCapture { emitted: false }),
        )
        .unwrap();
    builder
        .expose_output("captured", source.output::<i64>("out").unwrap())
        .unwrap();
    builder
        .expose_input(
            "run",
            source.input::<()>("run").unwrap(),
            NonZeroUsize::new(1).unwrap(),
        )
        .unwrap();
    let graph = builder.build().unwrap().compile().unwrap();
    let mut session = graph.start();
    session.inject_local("run", ()).unwrap();

    let report = session.run_until_idle(12);
    assert_eq!(report.state, SessionState::Failed);
    assert!(
        session
            .failure()
            .map(phenix_graph::Failure::summary)
            .unwrap()
            .contains("deliberate failure")
    );
    let failure = session
        .failure()
        .map(phenix_graph::Failure::summary)
        .unwrap()
        .to_owned();

    session.cancel();
    assert_eq!(session.state(), SessionState::Failed);
    assert_eq!(
        session.failure().map(phenix_graph::Failure::summary),
        Some(failure.as_str())
    );
    let packet = session.take_output("captured").unwrap().unwrap();
    assert_eq!(packet.value().borrow::<i64>().copied(), Some(7));
}

#[test]
fn a_process_without_inputs_never_runs() {
    let mut builder = NetworkBuilder::new();
    let idle = builder
        .node(
            "idle",
            Arc::new(Interface::new([], [PortDef::local::<i64>("out")]).unwrap()),
            Arc::new(|| FailAfterCapture { emitted: false }),
        )
        .unwrap();
    builder
        .expose_output("out", idle.output::<i64>("out").unwrap())
        .unwrap();
    let mut session = builder.build().unwrap().compile().unwrap().start();
    assert_eq!(session.run_until_idle(8).steps, 0);
    assert_eq!(session.state(), SessionState::Completed);
    assert!(session.output_closed("out").unwrap());
}

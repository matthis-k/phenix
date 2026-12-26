use phenix_graph::{
    Value,
    connection::ConnectionError,
    interface::{Interface, PortDef},
    network::{CompiledNetwork, NetworkBuilder},
    process::{Process, ProcessContext, ProcessEmission, Step},
    runtime::{Readiness, RequestError, RequestStatus, SessionOptions, SessionState},
};
use std::{
    num::NonZeroUsize,
    sync::{Arc, Mutex},
};

#[path = "support/correlated.rs"]
mod correlated;
#[path = "support/ready.rs"]
mod ready;
use correlated::correlated_all;
use ready::Ready;

fn one() -> NonZeroUsize {
    NonZeroUsize::new(1).unwrap()
}

fn small_options() -> SessionOptions {
    SessionOptions {
        max_requests: NonZeroUsize::new(2).unwrap(),
        capture_capacity: one(),
        ..Default::default()
    }
}

#[test]
fn capture_retry_and_end_of_stream_propagate() {
    use phenix_graph::ComponentDef;

    let mut builder = NetworkBuilder::new();
    let first = builder
        .add("first", Arc::new(ComponentDef::map(|value: i64| value + 1)))
        .unwrap();
    let second = builder
        .add(
            "second",
            Arc::new(ComponentDef::map(|value: i64| value + 1)),
        )
        .unwrap();
    builder
        .expose_input("input", first.input::<i64>("input").unwrap(), one())
        .unwrap();
    builder
        .connect(
            first.output::<i64>("output").unwrap(),
            second.input::<i64>("input").unwrap(),
            one(),
        )
        .unwrap();
    builder
        .expose_output("output", second.output::<i64>("output").unwrap())
        .unwrap();
    for index in 0..8 {
        let idle = builder
            .add(
                format!("idle-{index}"),
                Arc::new(ComponentDef::sink(|_: &i64| {})),
            )
            .unwrap();
        builder
            .expose_input(
                format!("idle-{index}"),
                idle.input::<i64>("input").unwrap(),
                one(),
            )
            .unwrap();
    }
    let mut session = builder
        .build()
        .unwrap()
        .compile()
        .unwrap()
        .start_with_options(small_options());
    let request = session.begin_request(None).unwrap();
    session
        .inject_request_local(request, "input", 10_i64)
        .unwrap();
    assert_eq!(session.run_until_idle(32).publications, 2);
    session
        .inject_request_local(request, "input", 20_i64)
        .unwrap();
    assert_eq!(session.run_until_idle(32).publications, 1);
    assert_eq!(
        session.request_work(request).unwrap().capture_backpressure,
        1
    );
    session.close_request(request).unwrap();
    session.close_input("input").unwrap();
    let first = session
        .take_request_output(request, "output")
        .unwrap()
        .unwrap();
    assert_eq!(first.value().borrow::<i64>(), Some(&12));
    assert_eq!(session.run_until_idle(32).publications, 1);
    let second = session
        .take_request_output(request, "output")
        .unwrap()
        .unwrap();
    assert_eq!(second.value().borrow::<i64>(), Some(&22));
    session.run_until_idle(32);
    assert!(session.output_closed("output").unwrap());
    assert_eq!(session.state(), SessionState::Quiescent);
    assert_eq!(
        session.request_status(request).unwrap(),
        RequestStatus::Settled { captures: 2 }
    );
    assert_eq!(session.request_work(request).unwrap().queued, 0);
    session.release_request(request).unwrap();
    assert!(
        session
            .failure()
            .map(phenix_graph::Failure::summary)
            .is_none()
    );
}

struct Echo(bool);
impl Process for Echo {
    fn step(&mut self, cx: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
        if self.0 {
            self.0 = false;
            return Ok(Step::Complete);
        }
        let Some(value) = cx.take("in") else {
            return Ok(Step::Finished);
        };
        if value.borrow::<i64>() == Some(&-1) {
            return Err(phenix_graph::Failure::application_message(
                "deliberate request failure",
            ));
        }
        self.0 = true;
        Ok(Step::Emit(ProcessEmission::new("out", value)))
    }
}

fn echo_network() -> CompiledNetwork {
    let mut builder = NetworkBuilder::new();
    let echo = builder
        .node(
            "echo",
            Arc::new(
                Interface::new(
                    [PortDef::local::<i64>("in")],
                    [PortDef::local::<i64>("out")],
                )
                .unwrap(),
            ),
            Arc::new(|| Echo(false)),
        )
        .unwrap();
    builder
        .expose_input("input", echo.input::<i64>("in").unwrap(), one())
        .unwrap();
    builder
        .expose_output("output", echo.output::<i64>("out").unwrap())
        .unwrap();
    builder.build().unwrap().compile().unwrap()
}

#[test]
fn close_input_applies_to_open_and_later_requests() {
    let mut session = echo_network().start_with_options(small_options());
    let existing = session.begin_request(Some("output")).unwrap();
    session
        .inject_request(existing, "input", Value::local(7_i64))
        .unwrap();
    session.close_input("input").unwrap();
    let later = session.begin_request(None).unwrap();

    for (request, value) in [(existing, 8_i64), (later, 9)] {
        let error = session
            .inject_request(request, "input", Value::local(value))
            .unwrap_err();
        assert_eq!(
            error.reason,
            RequestError::Transport(ConnectionError::WriterClosed)
        );
        assert_eq!(error.value.borrow::<i64>(), Some(&value));
    }
    let error = session.inject("input", Value::local(10_i64)).unwrap_err();
    assert_eq!(error.reason, ConnectionError::WriterClosed);
    assert_eq!(error.value.borrow::<i64>(), Some(&10));
    session.close_request(existing).unwrap();
    session.close_request(later).unwrap();
    assert_ne!(session.run_until_idle(16).state, SessionState::Failed);
    let packet = session
        .take_request_output(existing, "output")
        .unwrap()
        .expect("closing a writer must preserve previously accepted input");
    assert_eq!(packet.value().borrow::<i64>(), Some(&7));
    assert_eq!(packet.metadata().unwrap().request(), Some(existing));
    assert!(
        session
            .take_request_output(later, "output")
            .unwrap()
            .is_none()
    );
    session.release_request(existing).unwrap();
    session.release_request(later).unwrap();
}

#[test]
fn finished_reader_stays_closed_for_later_requests() {
    struct Finish(Arc<Mutex<usize>>);
    impl Process for Finish {
        fn step(&mut self, cx: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
            assert_eq!(cx.take("in").unwrap().borrow::<i64>(), Some(&17));
            *self.0.lock().unwrap() += 1;
            Ok(Step::Finished)
        }
    }
    let calls = Arc::new(Mutex::new(0));
    let shared = calls.clone();
    let mut builder = NetworkBuilder::new();
    let finish = builder
        .node(
            "finish",
            Arc::new(Interface::new([PortDef::local::<i64>("in")], []).unwrap()),
            Arc::new(move || Finish(shared.clone())),
        )
        .unwrap();
    builder
        .expose_input("input", finish.input::<i64>("in").unwrap(), one())
        .unwrap();
    let mut session = builder
        .build()
        .unwrap()
        .compile()
        .unwrap()
        .start_with_options(small_options());
    let existing = session.begin_request(None).unwrap();
    session
        .inject_request(existing, "input", Value::local(17_i64))
        .unwrap();
    assert_eq!(session.run_until_idle(8).steps, 1);
    let error = session
        .inject_request(existing, "input", Value::local(18_i64))
        .unwrap_err();
    assert_eq!(
        error.reason,
        RequestError::Transport(ConnectionError::ReaderClosed)
    );
    assert_eq!(error.value.borrow::<i64>(), Some(&18));
    session.close_request(existing).unwrap();
    assert_eq!(
        session.request_status(existing).unwrap(),
        RequestStatus::Settled { captures: 0 }
    );
    session.release_request(existing).unwrap();

    let reused = session.begin_request(None).unwrap();
    let new = session.begin_request(None).unwrap();
    assert_ne!(existing, reused);
    assert_ne!(reused, new);
    for (request, value) in [(reused, 19_i64), (new, 20)] {
        let error = session
            .inject_request(request, "input", Value::local(value))
            .unwrap_err();
        assert_eq!(
            error.reason,
            RequestError::Transport(ConnectionError::ReaderClosed)
        );
        assert_eq!(error.value.borrow::<i64>(), Some(&value));
        assert_eq!(session.request_work(request).unwrap().queued, 0);
        session.close_request(request).unwrap();
        session.release_request(request).unwrap();
    }
    assert_eq!(session.run_until_idle(8).steps, 0);
    assert_eq!(*calls.lock().unwrap(), 1);
    assert!(
        session
            .failure()
            .map(phenix_graph::Failure::summary)
            .is_none()
    );
}

type Records = Arc<Mutex<Vec<i64>>>;

struct Record(Records);
impl Process for Record {
    fn step(&mut self, cx: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
        let Some(value) = cx.take("in") else {
            return Ok(Step::Finished);
        };
        self.0.lock().unwrap().push(*value.borrow::<i64>().unwrap());
        Ok(Step::Complete)
    }
}

fn record_network(names: &[&str], capacity: NonZeroUsize, records: Records) -> CompiledNetwork {
    let mut builder = NetworkBuilder::new();
    let record = builder
        .node(
            "record",
            Arc::new(Interface::new([PortDef::local::<i64>("in")], []).unwrap()),
            Arc::new(move || Record(records.clone())),
        )
        .unwrap();
    for name in names {
        builder
            .expose_input(*name, record.input::<i64>("in").unwrap(), capacity)
            .unwrap();
    }
    builder.build().unwrap().compile().unwrap()
}

#[test]
fn shared_fifo_rotates_queues_on_the_same_port_across_requests() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let options = SessionOptions::default();
    let mut session = record_network(
        &["left", "right"],
        NonZeroUsize::new(3).unwrap(),
        seen.clone(),
    )
    .start_with_options(options);
    let a = session.begin_request(None).unwrap();
    let b = session.begin_request(None).unwrap();
    for (request, input, values) in [(a, "left", [10_i64, 11, 12]), (b, "right", [20, 21, 22])] {
        for value in values {
            session
                .inject_request(request, input, Value::local(value))
                .unwrap();
        }
        session.close_request(request).unwrap();
    }
    assert_eq!(session.run_until_idle(6).steps, 6);
    assert_eq!(*seen.lock().unwrap(), [10, 20, 11, 21, 12, 22]);
    assert_eq!(session.run_until_idle(8).steps, 0);
    assert!(
        session
            .failure()
            .map(phenix_graph::Failure::summary)
            .is_none()
    );
    for request in [a, b] {
        assert_eq!(
            session.request_status(request).unwrap(),
            RequestStatus::Settled { captures: 0 }
        );
        session.release_request(request).unwrap();
    }
}

#[test]
fn a_correlated_input_round_robins_continuously_ready_requests() {
    for (readiness, expect_fair) in [(Readiness::All, false), (correlated_all(), true)] {
        let mut builder = NetworkBuilder::new();
        let echo = builder
            .node(
                "echo",
                Arc::new(
                    Interface::new(
                        [PortDef::local::<i64>("in")],
                        [PortDef::local::<i64>("out")],
                    )
                    .unwrap(),
                ),
                Arc::new(Ready(readiness, || Echo(false))),
            )
            .unwrap();
        builder
            .expose_input(
                "input",
                echo.input::<i64>("in").unwrap(),
                NonZeroUsize::new(8).unwrap(),
            )
            .unwrap();
        builder
            .expose_output("output", echo.output::<i64>("out").unwrap())
            .unwrap();
        let compiled = builder.build().unwrap().compile().unwrap();

        let options = SessionOptions {
            max_requests: NonZeroUsize::new(2).unwrap(),
            capture_capacity: NonZeroUsize::new(16).unwrap(),
            ..Default::default()
        };
        let mut session = compiled.start_with_options(options);
        let a = session.begin_request(None).unwrap();
        let b = session.begin_request(None).unwrap();
        for value in [10_i64, 11, 12] {
            session.inject_request_local(a, "input", value).unwrap();
        }
        for value in [20_i64, 21, 22] {
            session.inject_request_local(b, "input", value).unwrap();
        }
        session.run_until_idle(128);
        let mut sequence = Vec::new();
        let mut values = Vec::new();
        while let Some(packet) = session.take_output("output").unwrap() {
            sequence.push(packet.metadata().unwrap().request().unwrap());
            values.push(*packet.value().borrow::<i64>().unwrap());
        }
        assert_eq!(values.len(), 6);
        if expect_fair {
            assert_eq!(sequence, [a, b, a, b, a, b]);
            assert_eq!(values, [10, 20, 11, 21, 12, 22]);
        } else {
            assert_eq!(sequence, [a, a, a, b, b, b]);
            assert_eq!(values, [10, 11, 12, 20, 21, 22]);
        }
        session.close_request(a).unwrap();
        session.close_request(b).unwrap();
        session.run_until_idle(64);
        assert_eq!(
            session.request_status(a).unwrap(),
            RequestStatus::Settled { captures: 3 }
        );
        assert_eq!(
            session.request_status(b).unwrap(),
            RequestStatus::Settled { captures: 3 }
        );
        session.release_request(a).unwrap();
        session.release_request(b).unwrap();
        assert!(session.failure().is_none());
    }
}

#[test]
fn a_request_waits_for_the_process_another_request_occupies() {
    use phenix_graph::process::{Process, ProcessContext, Step};

    struct WaitWakeOnce(bool);
    impl Process for WaitWakeOnce {
        fn step(&mut self, context: &mut ProcessContext) -> Result<Step, phenix_graph::Failure> {
            if self.0 {
                self.0 = false;
                return Ok(Step::Complete);
            }
            context
                .take("in")
                .ok_or_else(|| phenix_graph::Failure::application_message("missing input"))?
                .get::<i64>()?;
            self.0 = true;
            Ok(Step::WaitWake)
        }
    }

    let mut builder = NetworkBuilder::new();
    let node = builder
        .node(
            "worker",
            Arc::new(Interface::new([PortDef::wire::<i64>("in").unwrap()], []).unwrap()),
            Arc::new(|| WaitWakeOnce(false)),
        )
        .unwrap();
    builder
        .expose_input("input", node.wire_input::<i64>("in").unwrap(), one())
        .unwrap();
    let compiled = builder.build().unwrap().compile().unwrap();

    let mut session = compiled.start_with_options(SessionOptions {
        max_requests: NonZeroUsize::new(2).unwrap(),
        ..Default::default()
    });
    let a = session.begin_request(None).unwrap();
    let b = session.begin_request(None).unwrap();
    session
        .inject_request(a, "input", Value::of(7_i64))
        .unwrap();
    session.close_request(a).unwrap();
    assert_eq!(session.run_until_idle(16).steps, 1);
    assert_eq!(session.request_work(a).unwrap().waiting_wake, 1);
    session
        .inject_request(b, "input", Value::of(8_i64))
        .unwrap();
    session.close_request(b).unwrap();
    assert_eq!(session.request_status(a).unwrap(), RequestStatus::Pending);
    assert_eq!(session.request_status(b).unwrap(), RequestStatus::Pending);
    let b_work = session.request_work(b).unwrap();
    assert_eq!(b_work.queued, 1);
    assert_eq!(b_work.capture_backpressure, 0);
    assert_eq!(session.run_until_idle(16).steps, 0);

    assert!(session.wake_handle("worker").unwrap().wake());
    assert_eq!(session.run_until_idle(16).steps, 2);
    assert_eq!(session.request_work(b).unwrap().waiting_wake, 1);
    assert!(session.wake_handle("worker").unwrap().wake());
    assert_eq!(session.run_until_idle(16).steps, 1);
    assert_eq!(
        session.request_status(a).unwrap(),
        RequestStatus::Settled { captures: 0 }
    );
    assert_eq!(
        session.request_status(b).unwrap(),
        RequestStatus::Settled { captures: 0 }
    );
    session.release_request(a).unwrap();
    session.release_request(b).unwrap();
    assert!(session.failure().is_none());
}

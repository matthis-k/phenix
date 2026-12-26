//! A factory with a chosen readiness.
use phenix_graph::{Process, ProcessFactory, runtime::Readiness};

pub struct Ready<F>(pub Readiness, pub F);

impl<F: ProcessFactory> ProcessFactory for Ready<F> {
    fn spawn(&self) -> Box<dyn Process> {
        self.1.spawn()
    }
    fn readiness(&self) -> Readiness {
        self.0.clone()
    }
}

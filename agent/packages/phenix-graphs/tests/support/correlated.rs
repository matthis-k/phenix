//! One packet for every input, all of the same request.
use phenix_graph::runtime::{Readiness, ReadinessPolicy, ReadinessSnapshot};

struct CorrelatedAll;
impl ReadinessPolicy for CorrelatedAll {
    fn correlated(&self) -> bool {
        true
    }
    fn select(&self, snapshot: &ReadinessSnapshot) -> Vec<String> {
        if snapshot.heads.iter().all(|head| head.available) {
            let ports = snapshot.heads.iter().map(|head| head.port.clone());
            ports.collect()
        } else {
            vec![]
        }
    }
}

pub fn correlated_all() -> Readiness {
    Readiness::from_policy(CorrelatedAll)
}

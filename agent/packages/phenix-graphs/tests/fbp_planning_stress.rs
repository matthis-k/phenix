#[path = "../benches/support/composition_cases.rs"]
mod cases;

#[test]
fn default_success_envelope_splices_and_hierarchy() {
    for n in [16, 32] {
        cases::splices(n, |_| {});
        cases::hierarchical(n, |_| {});
    }
}

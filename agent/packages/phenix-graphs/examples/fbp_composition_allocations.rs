#[path = "../benches/support/allocation.rs"]
mod allocation;
#[path = "../benches/support/composition_cases.rs"]
mod cases;
#[path = "../benches/support/planning_policy.rs"]
mod policy;

fn main() {
    let filter = std::env::args().nth(1).unwrap_or_default();
    for n in [32, 64, 128] {
        for kind in ["splices", "hierarchical"] {
            let name = format!("q3_{kind}{n}");
            if !name.contains(&filter) {
                continue;
            }
            allocation::measure(&name, || match kind {
                "splices" => cases::splices(n, policy::configure),
                _ => cases::hierarchical(n, policy::configure),
            });
        }
    }
}

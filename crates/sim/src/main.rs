//! Placeholder binary; see docs/plans/features.json for the feature that fills it.

fn main() {
    println!(
        "Root Cause sim front end (rules v{}): not built yet.",
        root_cause_core::RULES_VERSION
    );
}

// Throwaway: deliberate clippy warning to prove CI fails (p0-ci-rust). Do not merge.
#[allow(dead_code)]
fn needless() -> i32 {
    let x = 1;
    return x;
}

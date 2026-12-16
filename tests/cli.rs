use serde_json::{Value, json};
use std::process::Command;
fn report(args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_builder-os"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
#[test]
fn revision_and_invoice_have_different_effects() {
    let v = report(&[]);
    assert_eq!(
        v["packs"],
        json!({"required":12,"eligible":10,"additional":2})
    );
    assert_eq!(v["accepted"], 1577800);
    assert_eq!(v["proposal"], 1800800);
    assert_eq!(v["additional_floor_cost"], 110000);
    assert_eq!(v["accepted_balance"], 282800);
    assert_eq!(v["accepted_balance_after_invoice_correction"], 262800);
}
#[test]
fn stress_never_changes_the_accepted_price() {
    let v = report(&["2", "10"]);
    assert_eq!(v["stress_before_correction"]["material"], 11000);
    assert_eq!(v["stress_before_correction"]["accepted_balance"], 201800);
    assert_eq!(v["accepted"], 1577800);
}
#[test]
fn invalid_scenarios_emit_no_figures() {
    for args in [
        vec!["1"],
        vec!["81", "0"],
        vec!["0", "101"],
        vec!["-1", "20"],
        vec!["1.5", "10"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_builder-os"))
            .args(args)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
}

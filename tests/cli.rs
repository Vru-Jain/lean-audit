use lean_audit::model::{Audit, Severity};
use std::path::Path;
use std::process::Command;

#[test]
fn analyze_writes_an_audit_for_the_fixture() {
    let dir = Path::new("fixtures/slop");
    let built = dir.join(".lake/build/lib/lean/Slop.ilean");
    if !built.exists() {
        std::fs::create_dir_all(built.parent().unwrap()).unwrap();
        std::fs::copy("tests/fixtures/slop/Slop.ilean", &built).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_lean-audit"))
        .args(["analyze", "fixtures/slop", "--paper-text", "fixtures/slop/paper.txt"])
        .args(["--export", "tests/fixtures/slop/export.ndjson"])
        .output()
        .unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let audit: Audit =
        serde_json::from_str(&std::fs::read_to_string(dir.join(".lake/lean-audit/audit.json")).unwrap()).unwrap();
    assert!(audit.flags.iter().any(|f| f.severity == Severity::Critical));
    let stages: Vec<&str> = audit.resources.iter().map(|r| r.stage.as_str()).collect();
    for s in ["source", "kernel", "index", "graph", "paper", "align"] {
        assert!(stages.contains(&s), "missing stage {s} in {stages:?}");
    }
    assert_eq!(audit.alignment.len(), 4);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Critical"), "summary printed: {stdout}");
}

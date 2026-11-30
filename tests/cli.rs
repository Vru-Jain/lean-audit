use lean_audit::model::{Audit, Severity};
use std::path::Path;
use std::process::Command;

#[test]
fn analyze_writes_an_audit_for_the_fixture() {
    let dir = Path::new("fixtures/slop");
    common::place_built("slop", "Slop.ilean");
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

#[test]
fn report_renders_an_audit_file() {
    common::place_built("slop", "Slop.ilean");
    let bin = env!("CARGO_BIN_EXE_lean-audit");
    let ok = Command::new(bin)
        .args([
            "analyze",
            "fixtures/slop",
            "--paper-text",
            "fixtures/slop/paper.txt",
            "--export",
            "tests/fixtures/slop/export.ndjson",
        ])
        .status()
        .unwrap();
    assert!(ok.success());
    let out = std::env::temp_dir().join("lean-audit-report-test.html");
    let st = Command::new(bin)
        .args(["report", "fixtures/slop/.lake/lean-audit/audit.json", "-o"])
        .arg(&out)
        .status()
        .unwrap();
    assert!(st.success());
    let html = std::fs::read_to_string(&out).unwrap();
    assert!(html.starts_with("<!DOCTYPE html>") && html.contains("slop: what the Lean code claims"));
    std::fs::remove_file(out).ok();
}

mod common;

#[test]
fn analyze_works_without_a_comparator_file_or_a_paper() {
    let dir = common::plain_dir();
    let out = Command::new(env!("CARGO_BIN_EXE_lean-audit"))
        .args(["analyze", "fixtures/plain", "--export", "tests/fixtures/plain/export.ndjson"])
        .output()
        .unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let audit: Audit =
        serde_json::from_str(&std::fs::read_to_string(dir.join(".lake/lean-audit/audit.json")).unwrap()).unwrap();
    // Automatic main theorems: those no other main theorem reaches, the widest-reaching first.
    let roots = &audit.project.roots;
    assert_eq!(roots[0], "Plain.uses_all", "{roots:?}");
    let pos = |n: &str| roots.iter().position(|r| r == n).unwrap_or_else(|| panic!("{n} not a root: {roots:?}"));
    assert!(pos("Plain.main") < pos("Plain.double_eq"), "{roots:?}");
    assert!(audit.paper.is_none() && audit.statements.is_empty() && audit.alignment.is_empty());
    assert!(audit.flags.iter().all(|f| f.statement.is_none()), "{:?}", audit.flags);
}

#[test]
fn a_failed_write_leaves_no_temporary_file() {
    let dir = std::env::temp_dir().join("lean-audit-write-whole");
    let target = dir.join("report.html");
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&target).unwrap();
    assert!(lean_audit::cli::write_whole(&target, "x").is_err(), "the target is a directory");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "only the directory itself is left");
}

#[cfg(unix)]
#[test]
fn a_symlinked_output_is_written_through() {
    let dir = std::env::temp_dir().join("lean-audit-write-link");
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    let (real, link) = (dir.join("real.html"), dir.join("link.html"));
    std::fs::write(&real, "old").unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    lean_audit::cli::write_whole(&link, "new").unwrap();
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "new");
}

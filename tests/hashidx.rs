use lean_audit::hashidx::{index_theorem_types, read_index, write_index};
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

fn idx() -> &'static HashMap<String, u64> {
    static I: OnceLock<HashMap<String, u64>> = OnceLock::new();
    I.get_or_init(|| index_theorem_types(Path::new("tests/fixtures/slop/export.ndjson")).expect("index fixture"))
}

#[test]
fn dup_matches() {
    assert_eq!(idx()["Slop.my_add_comm"], idx()["Nat.add_comm"]);
}

#[test]
fn distinct_differs() {
    assert_ne!(idx()["Slop.lem_base"], idx()["Slop.deadLemma"]);
}

#[test]
fn binder_names_ignored() {
    assert_eq!(idx()["Slop.etaProof"], idx()["Nat.add_comm"]);
}

#[test]
fn only_theorems() {
    assert!(!idx().contains_key("Slop.matchy"), "definitions are not indexed");
    assert!(!idx().contains_key("Slop.extraAxiom"), "axioms are not indexed");
}

#[test]
fn roundtrip() {
    let path = std::env::temp_dir().join("lean-audit-hashidx-roundtrip.idx");
    write_index(idx(), &path).unwrap();
    assert_eq!(&read_index(&path).unwrap(), idx());
    std::fs::remove_file(path).ok();
}

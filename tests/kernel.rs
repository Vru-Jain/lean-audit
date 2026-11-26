use lean_audit::kernel::{load_export, DeclKind, KDecl, Use};
use std::path::Path;
use std::sync::OnceLock;

fn decls() -> &'static Vec<KDecl> {
    static D: OnceLock<Vec<KDecl>> = OnceLock::new();
    D.get_or_init(|| load_export(Path::new("tests/fixtures/slop/export.ndjson")).expect("load fixture export"))
}

fn get(name: &str) -> &'static KDecl {
    decls().iter().find(|d| d.name == name).unwrap_or_else(|| panic!("{name} not in export"))
}

#[test]
fn kinds() {
    assert_eq!(get("Slop.extraAxiom").kind, DeclKind::Axiom);
    assert_eq!(get("Slop.thm_main").kind, DeclKind::Theorem);
    assert_eq!(get("Slop.StandingHyp").kind, DeclKind::Definition);
}

#[test]
fn deps() {
    let main = &get("Slop.thm_main").value_consts;
    for n in ["Slop.lem_base", "Slop.usesAxiom", "Slop.my_add_comm"] {
        assert!(main.contains(n), "thm_main should use {n}");
    }
    assert!(get("Slop.usesAxiom").value_consts.contains("Slop.extraAxiom"));
}

#[test]
fn unused_hypothesis() {
    let b = &get("Slop.unusedHyp").binders;
    assert_eq!(b.len(), 2);
    assert_eq!((b[0].name.as_str(), b[0].used), ("n", Use::Used));
    assert_eq!((b[1].name.as_str(), b[1].used), ("h", Use::Unused));
    assert_eq!(b[1].is_prop, Some(true));
}

#[test]
fn eta_is_unknown() {
    let b = &get("Slop.etaProof").binders;
    assert!(!b.is_empty());
    assert!(b.iter().all(|x| x.used == Use::Unknown), "{b:?}");
}

#[test]
fn nat_lits() {
    assert!(get("Slop.lem_bound").type_nat_lits.contains(&14));
}

#[test]
fn size() {
    assert!(get("Slop.thm_main").value_size > get("Slop.lem_base").value_size);
}

#[test]
fn binder_type_heads() {
    let b = &get("Slop.prop_standing").binders;
    assert_eq!(b[0].type_head.as_deref(), Some("Slop.StandingHyp"));
    assert_eq!(b[1].type_head.as_deref(), Some("Nat"));
}

#[test]
fn returns_prop() {
    assert!(get("Slop.StandingHyp").returns_prop);
    assert!(!get("Slop.matchy").returns_prop);
}

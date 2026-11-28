use lean_audit::model::{Audit, Flag, FlagKind, Severity};
use lean_audit::project::ProjectInfo;
use std::path::PathBuf;

#[test]
fn severity_follows_the_spec_table() {
    use FlagKind::*;
    let table = [
        (NonStandardAxiom, Severity::Critical),
        (OpaqueOnRoute, Severity::Critical),
        (ImplementedBy, Severity::Critical),
        (Extern, Severity::Critical),
        (NoLeanCounterpart, Severity::High),
        (Misquote, Severity::High),
        (TrustedDefOutsideStatement, Severity::High),
        (UnmatchedLeanTag, Severity::High),
        (HeaderNameMismatch, Severity::High),
        (DeadCode, Severity::Medium),
        (OffRoutePaper, Severity::Medium),
        (Duplicate, Severity::Medium),
        (UnusedHypothesis, Severity::Medium),
        (RouteCitedUnused, Severity::Medium),
        (RouteUsedUncited, Severity::Medium),
        (StandingHypothesis, Severity::Medium),
        (UniverseRestricted, Severity::Medium),
        (ConstantMismatch, Severity::Low),
        (LargeProof, Severity::Low),
    ];
    for (kind, sev) in table {
        let f = Flag::new(kind, None, None, String::new());
        assert_eq!(f.severity, sev, "{kind:?}");
        assert_eq!(f.heuristic, matches!(kind, ConstantMismatch | LargeProof), "{kind:?}");
    }
    assert!(Severity::Critical < Severity::Low, "Critical sorts first");
}

#[test]
fn audit_round_trips_through_json() {
    let a = Audit {
        project: ProjectInfo {
            dir: PathBuf::from("x"),
            toolchain: "t".into(),
            libs: vec!["L".into()],
            challenge_module: "C".into(),
            solution_module: "S".into(),
            roots: vec!["S.main".into()],
            permitted_axioms: vec!["propext".into()],
        },
        decls: vec![],
        paper: None,
        statements: vec![],
        alignment: vec![],
        flags: vec![Flag::new(FlagKind::DeadCode, Some("L.x".into()), None, "unreachable".into())],
        route_edges: vec![("L.a".into(), "L.b".into())],
        axioms: [("S.main".to_string(), vec!["propext".to_string()])].into_iter().collect(),
        trusted_surface: vec!["C.def".into()],
        trusted_lines: 12,
        resources: vec![],
        library: vec![],
        bench: None,
    };
    let s = serde_json::to_string(&a).unwrap();
    let b: Audit = serde_json::from_str(&s).unwrap();
    assert_eq!(serde_json::to_string(&b).unwrap(), s);
}

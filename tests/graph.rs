use lean_audit::graph::{analyze_lean, paper_tag, LeanAnalysis};
use lean_audit::hashidx::index_theorem_types;
use lean_audit::kernel::{load_export, Binder, Use};
use lean_audit::model::{Flag, FlagKind, TagRole};

#[test]
fn paper_tags_in_the_forms_vpvnp_uses() {
    let t = |doc: &str| {
        let t = paper_tag(Some(doc)).unwrap();
        (t.role, t.refers_to.map(|(k, l)| format!("{k} {l}")))
    };
    let s = |x: &str| Some(x.to_string());
    assert_eq!(t("**Paper: Lemma lem:toolkit (a).** \"(a) For x\""), (TagRole::Statement, s("Lemma lem:toolkit")));
    assert_eq!(t("**Paper: Proposition prop:tower(b).**"), (TagRole::Statement, s("Proposition prop:tower")));
    assert_eq!(t("**Paper: Lemma lem:fkl-perm**"), (TagRole::Statement, s("Lemma lem:fkl-perm")));
    assert_eq!(t("**Paper: Lemma A.1.**"), (TagRole::Statement, s("Lemma A.1")));
    assert_eq!(t("**Paper: display eq:Q.**"), (TagRole::Statement, s("Display eq:Q")));
    assert_eq!(t("**Paper: Theorem thm:cut, composition of cuts.**"), (TagRole::Part, s("Theorem thm:cut")));
    assert_eq!(t("**Paper: proof of Lemma lem:circuit, the names.**"), (TagRole::Proof, s("Lemma lem:circuit")));
    assert_eq!(t("**Paper: Units.**"), (TagRole::Other, None));
    assert_eq!(t("**Paper: the definition of an approximate accelerator.**"), (TagRole::Other, None));
    assert_eq!(paper_tag(Some("**Paper: Units.**")).unwrap().text, "Units.");
    assert!(paper_tag(Some("A plain docstring.")).is_none());
}
use lean_audit::project::load_project;
use lean_audit::source::read_project_decls;
use std::path::Path;
use std::sync::OnceLock;

fn analysis() -> &'static LeanAnalysis {
    static A: OnceLock<LeanAnalysis> = OnceLock::new();
    A.get_or_init(|| {
        let dir = Path::new("fixtures/slop");
        common::place_built("slop", "Slop.ilean");
        let export = Path::new("tests/fixtures/slop/export.ndjson");
        let p = load_project(dir, &[]).unwrap();
        let k = load_export(export).unwrap();
        let s = read_project_decls(&p).unwrap();
        let idx = index_theorem_types(export).unwrap();
        analyze_lean(&p, &k, &s, &idx, Some(&idx), "Paper.")
    })
}

fn flags(kind: FlagKind, decl: &str) -> Vec<&'static Flag> {
    analysis().flags.iter().filter(|f| f.kind == kind && f.decl.as_deref() == Some(decl)).collect()
}

#[test]
fn non_standard_axioms_reach_the_root() {
    let ax = &analysis().axioms["Slop.thm_main"];
    assert!(ax.contains(&"Slop.extraAxiom".to_string()));
    assert!(ax.contains(&"sorryAx".to_string()));
    let native = ax.iter().find(|a| a.contains("._native.native_decide.")).expect("native_decide axiom");
    for a in ["Slop.extraAxiom", "sorryAx", native.as_str()] {
        assert_eq!(flags(FlagKind::NonStandardAxiom, a).len(), 1, "{a}");
    }
    assert!(flags(FlagKind::NonStandardAxiom, "propext").is_empty());
}

#[test]
fn dead_code_and_off_route_paper() {
    assert_eq!(flags(FlagKind::DeadCode, "Slop.deadLemma").len(), 1);
    assert_eq!(flags(FlagKind::OffRoutePaper, "Slop.lem_quote").len(), 1);
    assert!(flags(FlagKind::DeadCode, "Slop.lem_quote").is_empty());
}

#[test]
fn no_dead_code_for_private_or_auxiliary_names() {
    let dead: Vec<_> =
        analysis().flags.iter().filter(|f| f.kind == FlagKind::DeadCode).filter_map(|f| f.decl.clone()).collect();
    assert_eq!(dead, vec!["Slop.deadLemma".to_string()]);
}

#[test]
fn unused_hypothesis_but_not_for_eta_proofs() {
    let f = flags(FlagKind::UnusedHypothesis, "Slop.unusedHyp");
    assert_eq!(f.len(), 1);
    assert!(f[0].detail.contains('h'));
    assert!(flags(FlagKind::UnusedHypothesis, "Slop.etaProof").is_empty());
}

#[test]
fn standing_hypothesis_with_supplier() {
    let f = flags(FlagKind::StandingHypothesis, "Slop.prop_standing");
    assert_eq!(f.len(), 1);
    assert!(f[0].detail.contains("Slop.StandingHyp"));
    assert!(f[0].detail.contains("Slop.thm_main"));
}

#[test]
fn duplicate_of_a_library_theorem() {
    let f = flags(FlagKind::Duplicate, "Slop.my_add_comm");
    assert_eq!(f.len(), 1);
    assert!(f[0].detail.contains("Nat.add_comm"));
}

#[test]
fn contracted_route_edges() {
    let e = &analysis().route_edges;
    assert!(e.contains(&("Slop.thm_main".into(), "Slop.lem_bound".into())));
    assert!(e.contains(&("Slop.thm_main".into(), "Slop.prop_standing".into())));
    assert!(!e.iter().any(|(_, b)| b == "Slop.lem_quote"));
}

#[test]
fn trusted_surface() {
    assert_eq!(analysis().trusted_surface, vec!["Slop.matchy".to_string()]);
    assert!(analysis().flags.iter().all(|f| f.kind != FlagKind::TrustedDefOutsideStatement));
    assert!(analysis().trusted_lines >= 3);
}

#[test]
fn records_carry_reachability_and_tags() {
    let r = analysis().records.iter().find(|r| r.src.name == "Slop.lem_bound").unwrap();
    assert!(r.reachable);
    let tag = r.paper_tag.as_ref().unwrap();
    assert_eq!((tag.role, tag.refers_to.clone()), (TagRole::Statement, Some(("Lemma".into(), "lem:bound".into()))));
    assert!(r.used_by.contains(&"Slop.thm_main".to_string()));
    let d = analysis().records.iter().find(|r| r.src.name == "Slop.deadLemma").unwrap();
    assert!(!d.reachable);
}

#[test]
fn trusted_surface_records_carry_full_source() {
    let r = analysis().records.iter().find(|r| r.src.name == "Slop.matchy").unwrap();
    let src = r.source.as_deref().expect("trusted surface source kept");
    assert!(src.contains("| 0 => 1") && src.contains("def matchy"), "{src}");
    let other = analysis().records.iter().find(|r| r.src.name == "Slop.lem_base").unwrap();
    assert!(other.source.is_none(), "only the trusted surface keeps full source");
}

#[test]
fn unnamed_and_underscored_binders_are_not_unused_hypotheses() {
    let dir = Path::new("fixtures/slop");
    let export = Path::new("tests/fixtures/slop/export.ndjson");
    let p = load_project(dir, &[]).unwrap();
    let mut k = load_export(export).unwrap();
    let d = k.iter_mut().find(|d| d.name == "Slop.unusedHyp").unwrap();
    for name in ["inst._@.Slop.12._hygCtx._hyg.3", "_hX"] {
        d.binders.push(Binder { name: name.into(), used: Use::Unused, is_prop: None, type_head: None });
    }
    let idx = index_theorem_types(export).unwrap();
    let a = analyze_lean(&p, &k, &read_project_decls(&p).unwrap(), &idx, Some(&idx), "Paper.");
    let f =
        a.flags.iter().find(|f| f.kind == FlagKind::UnusedHypothesis && f.decl.as_deref() == Some("Slop.unusedHyp"));
    assert_eq!(f.unwrap().detail, "unused: h");
}

/// The plain fixture: a lakefile.lean, no Comparator file, no paper and no Paper tags.
fn plain() -> LeanAnalysis {
    let dir = Path::new("fixtures/plain");
    common::plain_dir();
    let export = Path::new("tests/fixtures/plain/export.ndjson");
    let mut p = load_project(dir, &[]).unwrap();
    lean_audit::source::resolve_roots(&mut p).unwrap();
    let idx = index_theorem_types(export).unwrap();
    analyze_lean(&p, &load_export(export).unwrap(), &read_project_decls(&p).unwrap(), &idx, None, "Paper.")
}

#[test]
fn without_paper_tags_the_route_runs_through_documented_theorems() {
    let a = plain();
    // Plain.main uses double_le (documented) and step (undocumented, so the route passes through it).
    assert!(a.route_edges.contains(&("Plain.main".into(), "Plain.double_le".into())), "{:?}", a.route_edges);
    assert!(!a.route_edges.iter().any(|(_, b)| b == "Plain.step"));
}

#[test]
fn without_a_statement_module_no_definition_is_outside_it() {
    let a = plain();
    assert!(a.trusted_surface.contains(&"Plain.double".to_string()), "{:?}", a.trusted_surface);
    assert!(a.flags.iter().all(|f| f.kind != FlagKind::TrustedDefOutsideStatement), "{:?}", a.flags);
}

#[test]
fn opaque_swapped_and_external_code_on_the_route_is_flagged() {
    let a = plain();
    let has = |k: FlagKind, d: &str| a.flags.iter().any(|f| f.kind == k && f.decl.as_deref() == Some(d));
    assert!(has(FlagKind::OpaqueOnRoute, "Plain.secret"), "{:?}", a.flags);
    assert!(has(FlagKind::ImplementedBy, "Plain.slowId"));
    assert!(has(FlagKind::ImplementedBy, "Plain.slowId2"), "a separate `attribute [implemented_by]` command counts");
    assert!(has(FlagKind::Extern, "Plain.extFn"));
}

#[test]
fn a_definition_used_only_in_a_constructor_is_in_the_trusted_surface() {
    let a = plain();
    for d in ["Plain.Box", "Plain.Weight"] {
        assert!(a.trusted_surface.contains(&d.to_string()), "{d} missing from {:?}", a.trusted_surface);
    }
}

#[test]
fn same_named_private_theorems_are_judged_apart() {
    let a = plain();
    let dead = |d: &str| a.flags.iter().any(|f| f.kind == FlagKind::DeadCode && f.decl.as_deref() == Some(d));
    assert!(dead("_private.Plain.Basic.0.Plain.aux"), "{:?}", a.flags);
    assert!(!dead("_private.Plain.Shapes.0.Plain.aux"), "the one uses_all uses is live");
    assert!(
        !a.flags.iter().any(|f| f.decl.as_deref().is_some_and(|d| d.starts_with("Plain.Pt."))),
        "fields are part of Pt"
    );
}

#[test]
fn a_module_lake_never_built_is_flagged() {
    let a = plain();
    let f = a.flags.iter().find(|f| f.kind == FlagKind::UnbuiltModule).expect("an unbuilt-module flag");
    assert!(f.detail.contains("Plain.Orphan"), "{}", f.detail);
    assert!(!f.detail.contains("imports"), "a default-target list can be the cause instead: {}", f.detail);
}

#[test]
fn a_private_main_theorem_named_by_its_short_name_is_followed() {
    let dir = Path::new("fixtures/plain");
    plain();
    let mut p = load_project(dir, &["Plain.unusedHelper".to_string()]).unwrap();
    lean_audit::source::resolve_roots(&mut p).unwrap();
    let k = lean_audit::kernel::load_export(Path::new("tests/fixtures/plain/export.ndjson")).unwrap();
    let s = lean_audit::source::read_project_decls(&p).unwrap();
    let a = analyze_lean(&p, &k, &s, &Default::default(), None, "Paper.");
    let dead = a.flags.iter().any(|f| f.kind == FlagKind::DeadCode && f.decl.as_deref() == Some("Plain.unusedHelper"));
    assert!(!dead, "the main theorem itself is reached: {:?}", a.flags);
    assert!(a.axioms.contains_key("Plain.unusedHelper"), "{:?}", a.axioms);
}

mod common;

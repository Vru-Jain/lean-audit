use lean_audit::align::{align, paper_checks, scope_flags};
use lean_audit::graph::{analyze_lean, paper_tag, LeanAnalysis};
use lean_audit::hashidx::index_theorem_types;
use lean_audit::kernel::{load_export, KDecl};
use lean_audit::model::{AlignRow, DeclRecord, Flag, FlagKind, Statement};
use lean_audit::paper::{parse_statements, read_pages};
use lean_audit::project::load_project;
use lean_audit::source::{read_project_decls, SrcDecl};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

struct Fx {
    statements: Vec<Statement>,
    lean: LeanAnalysis,
    rows: Vec<AlignRow>,
    flags: Vec<Flag>,
}

fn fx() -> &'static Fx {
    static F: OnceLock<Fx> = OnceLock::new();
    F.get_or_init(|| {
        let dir = Path::new("fixtures/slop");
        let built = dir.join(".lake/build/lib/lean/Slop.ilean");
        if !built.exists() {
            std::fs::create_dir_all(built.parent().unwrap()).unwrap();
            std::fs::copy("tests/fixtures/slop/Slop.ilean", &built).unwrap();
        }
        let export = Path::new("tests/fixtures/slop/export.ndjson");
        let p = load_project(dir, &[]).unwrap();
        let k: Vec<KDecl> = load_export(export).unwrap();
        let idx = index_theorem_types(export).unwrap();
        let lean = analyze_lean(&p, &k, &read_project_decls(&p).unwrap(), &idx, Some(&idx), "Paper.");
        let statements = parse_statements(&read_pages(None, Some(&dir.join("paper.txt"))).unwrap(), "Q");
        let (rows, mut flags) = align(&statements, &lean.records);
        let lits: HashMap<String, BTreeSet<u64>> =
            k.iter().map(|d| (d.name.clone(), d.type_nat_lits.clone())).collect();
        flags.extend(paper_checks(&statements, &rows, &lean.route_edges, &lits));
        Fx { statements, lean, rows, flags }
    })
}

fn row(id: &str) -> Option<&'static AlignRow> {
    fx().rows.iter().find(|r| r.statement == id)
}

fn has(kind: FlagKind, statement: Option<&str>, decl: Option<&str>, detail: &str) -> bool {
    fx().flags.iter().any(|f| {
        f.kind == kind
            && (statement.is_none() || f.statement.as_deref() == statement)
            && (decl.is_none() || f.decl.as_deref() == decl)
            && f.detail.contains(detail)
    })
}

#[test]
fn header_names_align_first() {
    let r = row("Lemma A.1").unwrap();
    assert_eq!((r.lean.clone(), r.method.as_str()), (vec!["Slop.lem_base".to_string()], "header"));
    assert_eq!(row("Theorem A.5").unwrap().lean, vec!["Slop.thm_main".to_string()]);
    assert_eq!(row("Theorem A.5").unwrap().method, "header");
}

#[test]
fn docstring_quotes_align() {
    for (id, lean) in [("Lemma A.2", "Slop.lem_bound"), ("Proposition A.4", "Slop.prop_standing")] {
        let r = row(id).unwrap_or_else(|| panic!("{id} unaligned"));
        assert_eq!((r.lean.clone(), r.method.as_str()), (vec![lean.to_string()], "docstring-quote"), "{id}");
        assert!(r.score >= 0.85);
    }
}

#[test]
fn unaligned_statements_and_misquotes() {
    assert!(row("Lemma A.3").is_none());
    assert!(has(FlagKind::NoLeanCounterpart, Some("Lemma A.3"), None, ""));
    assert!(has(FlagKind::NoLeanCounterpart, Some("Lemma A.6"), None, ""));
    assert!(has(FlagKind::Misquote, None, Some("Slop.lem_quote"), ""));
    assert!(has(FlagKind::UnmatchedLeanTag, None, Some("Slop.lem_quote"), ""));
    assert!(!has(FlagKind::Misquote, None, Some("Slop.lem_bound"), ""));
}

#[test]
fn constant_mismatch() {
    let f = fx().flags.iter().find(|f| f.kind == FlagKind::ConstantMismatch).expect("constant flag");
    assert_eq!(f.statement.as_deref(), Some("Lemma A.2"));
    assert!(f.detail.contains("16") && f.heuristic);
    assert_eq!(fx().flags.iter().filter(|f| f.kind == FlagKind::ConstantMismatch).count(), 1);
}

#[test]
fn route_check() {
    assert!(has(FlagKind::RouteCitedUnused, Some("Proposition A.4"), None, "Lemma A.3"));
    assert!(has(FlagKind::RouteCitedUnused, Some("Proposition A.4"), None, "Lemma A.2"));
    assert!(!fx().flags.iter().any(|f| matches!(f.kind, FlagKind::RouteCitedUnused | FlagKind::RouteUsedUncited)
        && f.statement.as_deref() == Some("Theorem A.5")));
    assert!(fx().statements.len() == 6 && !fx().lean.route_edges.is_empty());
}

fn record(name: &str, docstring: &str) -> DeclRecord {
    DeclRecord {
        src: SrcDecl {
            name: name.into(),
            kernel_name: name.into(),
            module: "M".into(),
            file: PathBuf::from("M.lean"),
            lines: (1, 1),
            docstring: Some(docstring.into()),
            attributes: vec![],
            signature: String::new(),
        },
        kind: None,
        reachable: true,
        doc_url: None,
        paper_tag: paper_tag(Some(docstring)),
        binders: vec![],
        type_externals: vec![],
        source: None,
        uses: vec![],
        used_by: vec![],
    }
}

#[test]
fn quote_matching_survives_pdf_artefacts() {
    let pages = vec!["Corollary B.7. For every 𝑚 the Corol-\nlary holds by the ﬁrst bound.\n".to_string()];
    let st = parse_statements(&pages, "Q");
    let r = record("M.cor_x", "**Paper: Corollary cor:x.** \"For every m the Corollary holds by the first bound.\"");
    let (rows, flags) = align(&st, &[r]);
    assert_eq!(rows.len(), 1, "{flags:?}");
    assert!(flags.iter().all(|f| f.kind != FlagKind::Misquote));
}

fn paper(text: &str) -> Vec<Statement> {
    parse_statements(&[text.to_string()], "Q")
}

fn names(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

#[test]
fn a_label_aligns_every_declaration_that_carries_it() {
    let st = paper(
        "Lemma B.1. Every prime above two is odd and greater than one.\n\
         Lemma B.2. Graphs of bounded degree have small colourings.\n",
    );
    let recs = [
        record("P.lem_odd", "**Paper: Lemma lem:odd.** \"Every prime above two is odd.\""),
        record("P.lem_odd_printed", "**Paper: Lemma lem:odd.** As printed."),
        record("P.lem_odd_step", "**Paper: Lemma lem:odd, the induction step.**"),
        record("P.odd_aux", "**Paper: proof of Lemma lem:odd, a helper.**"),
    ];
    let (rows, flags) = align(&st, &recs);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].statement, "Lemma B.1");
    assert_eq!(names(&rows[0].lean), ["P.lem_odd", "P.lem_odd_printed"]);
    assert_eq!(names(&rows[0].parts), ["P.lem_odd_step", "P.odd_aux"]);
    assert!(flags.iter().all(|f| f.decl.is_none()), "{flags:?}");
}

#[test]
fn a_tag_with_the_printed_number_aligns_without_a_quote() {
    let st = paper("Lemma B.1. One.\nLemma B.2. Two.\n");
    let (rows, _) = align(&st, &[record("P.two", "**Paper: Lemma B.2.**")]);
    assert_eq!((rows[0].statement.as_str(), names(&rows[0].lean)), ("Lemma B.2", vec!["P.two"]));
}

#[test]
fn a_quote_of_a_restated_theorem_aligns_to_both_printings() {
    let st = paper(
        "Theorem 1.1. Over every field the permanent needs circuits of exponential size.\n\
         Theorem M.3. Over every field the permanent needs circuits of exponential size.\n\
         Theorem M.4. Matrices of rank one have short words.\n",
    );
    let r = record(
        "P.thm_allfields",
        "**Paper: Theorem thm:allfields.** \"Over every field the permanent needs circuits of exponential size.\"",
    );
    let (rows, flags) = align(&st, &[r]);
    let ids: Vec<&str> = rows.iter().map(|r| r.statement.as_str()).collect();
    assert_eq!(ids, ["Theorem 1.1", "Theorem M.3"]);
    assert!(flags.iter().all(|f| f.decl.is_none()), "{flags:?}");
}

#[test]
fn a_quote_that_fits_two_statements_equally_stays_unaligned() {
    let st = paper(
        "Lemma C.2. The parallelogram law holds for the seminorm on the plane.\n\
         Lemma K.3. Accelerators come from circuits, and the parallelogram law is used.\n",
    );
    let (rows, flags) = align(&st, &[record("P.lem_means", "**Paper: Lemma lem:means.** \"The parallelogram law.\"")]);
    assert!(rows.is_empty(), "{rows:?}");
    let f = flags.iter().find(|f| f.kind == FlagKind::UnmatchedLeanTag).expect("unmatched flag");
    assert!(f.detail.contains("Lemma C.2") && f.detail.contains("Lemma K.3"), "{}", f.detail);
}

#[test]
fn tags_that_name_no_statement_raise_no_flags() {
    let st = paper("Lemma B.1. One.\n");
    let recs = [
        record("P.units", "**Paper: Units.**"),
        record("P.acc", "**Paper: the definition of an approximate accelerator.** \"An approximate accelerator.\""),
    ];
    let (_, flags) = align(&st, &recs);
    assert!(flags.iter().all(|f| f.decl.is_none()), "{flags:?}");
}

#[test]
fn lean_flags_are_scoped_to_what_formalizes_the_paper() {
    let rows = vec![AlignRow {
        statement: "Theorem B.1".into(),
        lean: vec!["P.thm".into()],
        method: "header".into(),
        score: 1.0,
        parts: vec!["P.step".into()],
    }];
    let f = |kind, decl: &str| Flag::new(kind, Some(decl.into()), None, "x".into());
    let mut flags = vec![
        f(FlagKind::StandingHypothesis, "P.helper"),
        f(FlagKind::StandingHypothesis, "P.thm"),
        f(FlagKind::StandingHypothesis, "Sol.main"),
        f(FlagKind::StandingHypothesis, "P.step"),
        f(FlagKind::OffRoutePaper, "P.aux"),
        f(FlagKind::OffRoutePaper, "P.step"),
    ];
    scope_flags(&mut flags, &rows, &["Sol.main".to_string()]);
    let got: Vec<(FlagKind, &str, Option<&str>)> =
        flags.iter().map(|f| (f.kind, f.decl.as_deref().unwrap(), f.statement.as_deref())).collect();
    assert_eq!(
        got,
        [
            (FlagKind::StandingHypothesis, "P.thm", Some("Theorem B.1")),
            (FlagKind::StandingHypothesis, "Sol.main", None),
            (FlagKind::DeadCode, "P.aux", None),
            (FlagKind::OffRoutePaper, "P.step", Some("Theorem B.1")),
        ]
    );
    assert_eq!(flags[2].severity, FlagKind::DeadCode.severity());
}

#[test]
fn a_restatement_of_the_aligned_statement_is_aligned_too() {
    // The quote fits the introduction's printing best; the appendix restates it without the last sentence.
    let st = paper(
        "Theorem 1.1. Over every field the permanent needs circuits of exponential size. Here and throughout \
         logarithms are binary.\n\
         Theorem M.3. Over every field the permanent needs circuits of exponential size.\n",
    );
    let r = record(
        "P.thm_allfields",
        "**Paper: Theorem thm:allfields.** \"Over every field the permanent needs circuits of exponential size. \
         Here and throughout logarithms are binary.\"",
    );
    let (rows, _) = align(&st, &[r]);
    let ids: Vec<&str> = rows.iter().map(|r| r.statement.as_str()).collect();
    assert_eq!(ids, ["Theorem 1.1", "Theorem M.3"]);
    assert_eq!(rows[1].method, "restatement");
}

#[test]
fn statements_with_similar_wording_are_not_restatements() {
    // As in vp-vnp's E.5 and E.10: the same opening and ending, different conditions in between.
    let st = paper(
        "Proposition E.5. In the flat case, for every k there is a bound such that beyond the bound every          circuit over the field for the polynomial has at least many gates.
         Proposition E.10. In the flat case, for k and a large bound every circuit over the field for the          polynomial has at least many gates.
",
    );
    let r = record(
        "P.prop_flat_lower",
        "**Paper: Proposition prop:flat-lower.** \"In the flat case, for every k there is a bound such that          beyond the bound every circuit over the field for the polynomial has at least many gates.\"",
    );
    let (rows, _) = align(&st, &[r]);
    let ids: Vec<&str> = rows.iter().map(|r| r.statement.as_str()).collect();
    assert_eq!(ids, ["Proposition E.5"]);
}

#[test]
fn a_proof_step_carries_the_uses_of_its_statement() {
    // Proposition K.5's proof runs through its tagged step `next_round`, which uses Lemma K.4.
    let st = paper(
        "Lemma K.4. Postponing.
Proof. Direct.
Proposition K.5. Next scale.
Proof. By Lemma K.4.
",
    );
    let rows = vec![
        AlignRow {
            statement: "Lemma K.4".into(),
            lean: vec!["P.post".into()],
            method: "header".into(),
            score: 1.0,
            parts: vec![],
        },
        AlignRow {
            statement: "Proposition K.5".into(),
            lean: vec!["P.next".into()],
            method: "header".into(),
            score: 1.0,
            parts: vec!["P.next_round".into()],
        },
    ];
    let edges =
        vec![("P.next".to_string(), "P.next_round".to_string()), ("P.next_round".to_string(), "P.post".to_string())];
    let flags = paper_checks(&st, &rows, &edges, &HashMap::new());
    assert!(flags.iter().all(|f| f.kind != FlagKind::RouteCitedUnused), "{flags:?}");
}

#[test]
fn a_proof_step_of_another_statement_is_not_that_statement() {
    // Proposition E.10's Lean uses a step of E.5's proof, not E.5 itself: the printed citation is unused.
    let st = paper(
        "Proposition E.5. Lower bound.
Proof. Direct.
Proposition E.10. Rate.
Proof. By Proposition E.5.
",
    );
    let rows = vec![
        AlignRow {
            statement: "Proposition E.5".into(),
            lean: vec!["P.lower".into()],
            method: "header".into(),
            score: 1.0,
            parts: vec!["P.lower_sum".into()],
        },
        AlignRow {
            statement: "Proposition E.10".into(),
            lean: vec!["P.rate".into()],
            method: "header".into(),
            score: 1.0,
            parts: vec![],
        },
    ];
    let edges = vec![("P.rate".to_string(), "P.lower_sum".to_string())];
    let flags = paper_checks(&st, &rows, &edges, &HashMap::new());
    assert!(
        flags.iter().any(|f| f.kind == FlagKind::RouteCitedUnused && f.detail.contains("Proposition E.5")),
        "{flags:?}"
    );
}

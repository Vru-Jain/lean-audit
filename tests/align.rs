use lean_audit::align::{align, paper_checks};
use lean_audit::graph::{analyze_lean, LeanAnalysis};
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
        let p = load_project(dir).unwrap();
        let k: Vec<KDecl> = load_export(export).unwrap();
        let idx = index_theorem_types(export).unwrap();
        let lean = analyze_lean(&p, &k, &read_project_decls(&p).unwrap(), &idx, Some(&idx), "Paper.");
        let statements = parse_statements(&read_pages(None, Some(&dir.join("paper.txt"))).unwrap(), "Q");
        let (rows, mut flags) = align(&statements, &lean.records);
        let lits: HashMap<String, BTreeSet<u64>> =
            k.iter().map(|d| (d.name.clone(), d.type_nat_lits.clone())).collect();
        flags.extend(paper_checks(&statements, &rows, &lean.records, &lean.route_edges, &lits));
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
        paper_tag: Some(("Corollary".into(), "cor:x".into())),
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

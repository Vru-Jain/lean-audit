use lean_audit::bench::score;
use lean_audit::cli::{analyze, summary, AnalyzeArgs};
use lean_audit::model::{AlignRow, Audit, Flag, FlagKind, Severity};
use lean_audit::project::ProjectInfo;
use std::path::{Path, PathBuf};

fn audit(alignment: Vec<AlignRow>, flags: Vec<Flag>) -> Audit {
    Audit {
        project: ProjectInfo {
            dir: PathBuf::from("x"),
            toolchain: String::new(),
            libs: vec![],
            challenge_module: String::new(),
            solution_module: String::new(),
            roots: vec![],
            permitted_axioms: vec![],
        },
        decls: vec![],
        paper: None,
        statements: vec![],
        alignment,
        flags,
        route_edges: vec![],
        axioms: Default::default(),
        trusted_surface: vec![],
        trusted_lines: 0,
        resources: vec![],
        library: vec![],
        bench: None,
    }
}

fn row(statement: &str, lean: &[&str]) -> AlignRow {
    AlignRow {
        statement: statement.into(),
        lean: lean.iter().map(|s| s.to_string()).collect(),
        method: "header".into(),
        score: 1.0,
        parts: vec![],
    }
}

const KEY: &str = r#"
off_route = ["Lemma A.3"]
[[table3]]
statement = "Lemma A.1"
lean = ["x"]
[[table3]]
statement = "Lemma A.2"
lean = ["y"]
[[table3]]
statement = "Lemma A.3"
lean = ["w"]
[[difference]]
id = "D1"
text = "constant"
statements = ["Lemma A.2"]
catchable = true
check = "constant"
[[difference]]
id = "D2"
text = "semantic"
statements = ["Lemma A.1"]
catchable = false
check = "none"
[[difference]]
id = "D3"
text = "standing hypothesis, flagged by declaration"
statements = ["Lemma A.1"]
catchable = true
check = "standing_hypothesis"
[[route]]
id = "R1"
text = "route"
statements = ["Theorem 9.9"]
catchable = true
expect = [{ flag = "cited_unused", at = "Theorem 9.9", other = "Lemma A.1" }]
[[route]]
id = "R2"
text = "a different citation of the same statement"
statements = ["Theorem 9.9"]
catchable = true
expect = [{ flag = "cited_unused", at = "Theorem 9.9", other = "Lemma A.2" }]
"#;

#[test]
fn scores_against_a_small_key() {
    let path = std::env::temp_dir().join("lean-audit-bench-key.toml");
    std::fs::write(&path, KEY).unwrap();
    let a = audit(
        vec![
            row("Lemma A.1", &["Paper.x"]),
            row("Lemma A.2", &["Paper.y", "Paper.z"]),
            row("Theorem 9.9", &["Paper.q"]),
        ],
        vec![
            Flag::new(FlagKind::ConstantMismatch, Some("Paper.y".into()), Some("Lemma A.2".into()), "16".into()),
            Flag::new(FlagKind::StandingHypothesis, Some("Paper.x".into()), None, "assumes H".into()),
            Flag::new(
                FlagKind::RouteCitedUnused,
                Some("Paper.q".into()),
                Some("Theorem 9.9".into()),
                "cites Lemma A.1".into(),
            ),
            Flag::new(FlagKind::OffRoutePaper, Some("Paper.w".into()), None, String::new()),
        ],
    );
    let s = score(&a, &path).unwrap();
    // Tool pairs on key statements: (A.1,x) (A.2,y) (A.2,z); key pairs: (A.1,x) (A.2,y) (A.3,w).
    assert!((s.align_precision - 2.0 / 3.0).abs() < 1e-9, "{}", s.align_precision);
    assert!((s.align_recall - 2.0 / 3.0).abs() < 1e-9, "{}", s.align_recall);
    assert_eq!(s.differences_caught, (2, 2));
    assert_eq!(s.routes_caught, (1, 2), "only a flag on the expected pair counts, not any route flag on the statement");
    assert_eq!(s.off_route_found, (0, 1), "Paper.w is not aligned to Lemma A.3 by the tool");
    assert_eq!(s.uncatchable, ["D2"]);
    std::fs::remove_file(path).ok();
}

#[test]
#[ignore = "needs vp-vnp prepared at C:\\Users\\vrush\\Projects\\formal-math\\vp-vnp"]
fn vpvnp_end_to_end() {
    let dir = PathBuf::from(r"C:\Users\vrush\Projects\formal-math\vp-vnp");
    let rev = "0df444a360eaa60ab8c11dca51a86af692955474";
    let idx = dirs::data_local_dir().unwrap().join(format!("lean-audit/mathlib-{rev}.idx"));
    let a = analyze(&AnalyzeArgs {
        dir: dir.clone(),
        paper_pdf: Some(dir.join("paper.pdf")),
        library_index: idx.exists().then_some(idx),
        answer_key: Some(Path::new("tests/fixtures/vpvnp/answer_key.toml").to_path_buf()),
        ..Default::default()
    })
    .unwrap();
    eprintln!("{}", summary(&a));
    eprintln!("{:#?}", a.bench);
    let critical: Vec<_> = a.flags.iter().filter(|f| f.severity == Severity::Critical).collect();
    assert!(critical.is_empty(), "Appendix Q states standard axioms only and no native_decide: {critical:#?}");
    let b = a.bench.as_ref().expect("bench populated");
    assert_eq!(b.off_route_found, (4, 4), "L.2, L.3, E.5, E.6 are off the main route");
    let outside: Vec<_> = a
        .trusted_surface
        .iter()
        .filter(|n| a.decls.iter().any(|d| &d.src.name == *n && d.src.module != "Statement"))
        .collect();
    assert!(outside.is_empty(), "trusted surface outside Statement.lean: {outside:?}");
    assert!(!a.trusted_surface.is_empty());
}

#[test]
fn an_answer_key_names_the_appendix_it_was_taken_from() {
    let path = std::env::temp_dir().join("lean-audit-bench-appendix.toml");
    std::fs::write(&path, "appendix = \"Q\"\n").unwrap();
    assert_eq!(lean_audit::bench::answer_key_appendix(&path).unwrap().as_deref(), Some("Q"));
    std::fs::write(&path, KEY).unwrap();
    assert_eq!(lean_audit::bench::answer_key_appendix(&path).unwrap(), None);
}

use lean_audit::project::load_project;
use lean_audit::source::{
    mathlib_doc_url, module_header, normalize_decl_name, project_imports, read_project_decls, resolve_roots,
    statement_modules, top_theorems, unbuilt_modules, SrcDecl,
};
use std::path::Path;

/// The fixture's `.ilean` is committed under tests/; put it where `lake build` would.
fn fixture() -> lean_audit::project::ProjectInfo {
    let dir = Path::new("fixtures/slop");
    common::place_built("slop", "Slop.ilean");
    load_project(dir, &[]).unwrap()
}

fn decl<'a>(ds: &'a [SrcDecl], name: &str) -> &'a SrcDecl {
    ds.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("{name} not read"))
}

#[test]
fn project_metadata() {
    let p = fixture();
    assert_eq!(p.roots, vec!["Slop.thm_main".to_string()]);
    assert_eq!(p.libs, vec!["Slop".to_string()]);
    assert_eq!(p.toolchain, "leanprover/lean4:v4.33.1");
    assert_eq!(p.challenge_module, "Slop");
}

#[test]
fn docstring_and_signature() {
    let ds = read_project_decls(&fixture()).unwrap();
    let b = decl(&ds, "Slop.lem_bound");
    assert!(b.docstring.as_deref().unwrap().starts_with("**Paper: Lemma lem:bound.**"));
    assert_eq!(b.signature, "theorem lem_bound : 14 ≤ 14");
    assert_eq!(b.module, "Slop");
    assert_eq!(b.lines, (11, 12));
}

#[test]
fn declarations_missing_from_ilean_decls_are_still_read() {
    let ds = read_project_decls(&fixture()).unwrap();
    let n = decl(&ds, "Slop.usesNative");
    assert_eq!(n.signature, "theorem usesNative : 10 < 20");
    assert_eq!(n.lines.0, 26);
    assert!(n.docstring.is_none());
}

#[test]
fn private_names_resolve_to_plain_names() {
    let ds = read_project_decls(&fixture()).unwrap();
    assert_eq!(decl(&ds, "Slop.privateHelper").kernel_name, "_private.Slop.0.Slop.privateHelper");
    assert_eq!(normalize_decl_name("_private.Slop.0.Slop.privateHelper"), "Slop.privateHelper");
    assert_eq!(normalize_decl_name("_private.Paper.Prices.0.Paper.foo"), "Paper.foo");
    assert_eq!(normalize_decl_name("Slop.lem_base"), "Slop.lem_base");
}

#[test]
fn pattern_matching_signature_stops_at_first_arm() {
    let ds = read_project_decls(&fixture()).unwrap();
    assert_eq!(decl(&ds, "Slop.matchy").signature, "def matchy : Nat → Nat");
}

#[test]
fn header_and_imports() {
    let p = fixture();
    assert!(module_header(&p, "Slop").unwrap().unwrap().contains("Slop fixture"));
    assert!(project_imports(&p, "Slop").unwrap().is_empty());
}

#[test]
fn doc_url() {
    assert_eq!(
        mathlib_doc_url("Mathlib.NumberTheory.LSeries.RiemannZeta", "riemannZeta"),
        "https://leanprover-community.github.io/mathlib4_docs/Mathlib/NumberTheory/LSeries/RiemannZeta.html#riemannZeta"
    );
}

#[test]
fn library_reader_keeps_only_requested_names() {
    let p = fixture();
    let names = [("Slop".to_string(), ["Slop.lem_base".to_string()].into_iter().collect())].into_iter().collect();
    let ds = lean_audit::source::read_library_decls(&p.dir, &names).unwrap();
    assert_eq!(ds.len(), 1);
    assert_eq!(ds[0].name, "Slop.lem_base");
    assert_eq!(ds[0].signature, "theorem lem_base (n : Nat) : n = n");
}

#[test]
fn external_constants_carry_their_modules() {
    let m = lean_audit::source::external_modules(&fixture()).unwrap();
    assert_eq!(m.get("Nat.add_comm").map(String::as_str), Some("Init.Data.Nat.Basic"));
    assert!(!m.contains_key("Slop.lem_base"), "project names are not external");
}

#[test]
fn top_theorems_are_those_no_other_declaration_uses() {
    assert_eq!(top_theorems(&fixture()).unwrap(), ["Slop.lem_quote", "Slop.deadLemma", "Slop.thm_main"]);
}

#[test]
fn roots_default_to_the_top_theorems_and_named_ones_must_exist() {
    let mut p = fixture();
    p.roots.clear();
    resolve_roots(&mut p).unwrap();
    assert_eq!(p.roots, ["Slop.lem_quote", "Slop.deadLemma", "Slop.thm_main"]);
    let mut p = fixture();
    p.roots = vec!["Slop.thm_main".into(), "Slop.nope".into()];
    let e = resolve_roots(&mut p).unwrap_err().to_string();
    assert!(e.contains("Slop.nope") && !e.contains("Slop.thm_main"), "{e}");
}

mod common;

#[test]
fn a_conclusion_line_starting_with_a_bar_stays_in_the_signature() {
    let p = load_project(&common::plain_dir(), &[]).unwrap();
    let ds = read_project_decls(&p).unwrap();
    let d = decl(&ds, "Plain.natAbs_two");
    assert!(d.signature.ends_with("|a| ≤ 2"), "{}", d.signature);
    assert_eq!(decl(&ds, "Plain.Box").signature, "inductive Box", "an inductive still stops before its constructors");
}

#[test]
fn fields_and_constructors_belong_to_their_type() {
    let p = load_project(&common::plain_dir(), &[]).unwrap();
    let names: Vec<String> = read_project_decls(&p).unwrap().into_iter().map(|d| d.name).collect();
    for n in ["Plain.Pt", "Plain.Box", "Plain.Weight"] {
        assert!(names.contains(&n.to_string()), "{n} missing");
    }
    for n in ["Plain.Pt.x", "Plain.Pt.y", "Plain.Box.mk"] {
        assert!(!names.contains(&n.to_string()), "{n} read as a declaration of its own");
    }
}

#[test]
fn attribute_commands_count_as_attributes() {
    let p = load_project(&common::plain_dir(), &[]).unwrap();
    let ds = read_project_decls(&p).unwrap();
    assert!(decl(&ds, "Plain.slowId2").attributes.iter().any(|a| a == "implemented_by fastId"));
}

#[test]
fn same_named_private_theorems_keep_their_kernel_names() {
    let p = load_project(&common::plain_dir(), &[]).unwrap();
    let ds = read_project_decls(&p).unwrap();
    decl(&ds, "_private.Plain.Basic.0.Plain.aux");
    decl(&ds, "_private.Plain.Shapes.0.Plain.aux");
    // A private name that is unique keeps its plain name.
    decl(&ds, "Plain.unusedHelper");
}

#[test]
fn statement_modules_follow_imports_all_the_way_down() {
    let dir = std::env::temp_dir().join("lean-audit-statement-modules");
    std::fs::create_dir_all(dir.join("Lib")).unwrap();
    std::fs::write(dir.join("Challenge.lean"), "import Lib.A\n").unwrap();
    std::fs::write(dir.join("Lib/A.lean"), "import Lib.B\nimport Mathlib.Data.Nat\n").unwrap();
    std::fs::write(dir.join("Lib/B.lean"), "def b := 1\n").unwrap();
    let p = lean_audit::project::ProjectInfo {
        dir,
        toolchain: String::new(),
        libs: vec!["Lib".into()],
        challenge_module: "Challenge".into(),
        solution_module: String::new(),
        roots: vec![],
        permitted_axioms: vec![],
    };
    assert_eq!(statement_modules(&p), ["Challenge", "Lib.A", "Lib.B"]);
}

#[test]
fn modules_lake_never_built_are_listed() {
    let dir = common::plain_dir();
    let p = load_project(&dir, &[]).unwrap();
    assert_eq!(unbuilt_modules(&p).unwrap(), ["Plain.Orphan"]);
}

#[test]
fn a_private_theorem_named_by_its_kernel_name_resolves_to_its_source_name() {
    let dir = common::plain_dir();
    let mut p = load_project(&dir, &["_private.Plain.Basic.0.Plain.unusedHelper".to_string()]).unwrap();
    resolve_roots(&mut p).unwrap();
    assert_eq!(p.roots, ["Plain.unusedHelper"], "one name per declaration inside the audit");
}

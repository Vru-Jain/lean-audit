use lean_audit::hashidx::INDEX_VERSION;
use lean_audit::hashidx::{index_theorem_types, read_index};
use lean_audit::prepare::{
    build_type_hasher, export_command, export_modules, export_names, export_to, lean4export_tags, mathlib_index_path,
    type_hash_command,
};
use lean_audit::project::load_project;
use lean_audit::source::SrcDecl;
use std::path::{Path, PathBuf};

fn src(name: &str, kernel_name: &str, docstring: Option<&str>) -> SrcDecl {
    SrcDecl {
        name: name.into(),
        kernel_name: kernel_name.into(),
        module: "Paper.Identity".into(),
        file: PathBuf::from("Paper/Identity.lean"),
        lines: (1, 1),
        docstring: docstring.map(String::from),
        attributes: vec![],
        signature: String::new(),
    }
}

#[test]
fn private_paper_declarations_export_by_kernel_name() {
    let decls = [
        src("Paper.tele", "_private.Paper.Identity.0.Paper.tele", None),
        src("Aux.helper", "_private.Paper.Identity.0.Aux.helper", Some("**Paper: Lemma A.1.** x")),
        src("Aux.plain", "Aux.plain", None),
    ];
    assert_eq!(
        export_names(&["Solution.mainTheorem".into()], &decls),
        ["Solution.mainTheorem", "_private.Paper.Identity.0.Paper.tele", "_private.Paper.Identity.0.Aux.helper"]
    );
}

#[test]
fn tags_fall_back_for_stable_patch_releases_only() {
    assert_eq!(lean4export_tags("leanprover/lean4:v4.33.1"), ["v4.33.1", "v4.33.0"]);
    assert_eq!(lean4export_tags("leanprover/lean4:v4.33.0"), ["v4.33.0"]);
    assert_eq!(lean4export_tags("leanprover/lean4:v4.34.0-rc1"), ["v4.34.0-rc1"]);
}

#[test]
fn awkward_paths_stay_one_argument() {
    let tool = Path::new(r"C:\Users\vrush\Projects\Sana & Co\tools\lean4export.exe");
    let cmd = export_command(tool, &["Solution".into()], &["Solution.main".into()]).unwrap();
    let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
    assert_eq!(args, ["env", tool.to_str().unwrap(), "Solution", "--", "Solution.main"]);
}

#[test]
fn over_long_command_lines_are_refused() {
    let names: Vec<String> = (0..2000).map(|i| format!("Paper.name_{i:08}xxxx")).collect();
    let err = export_command(Path::new("lean4export"), &["Solution".into()], &names).unwrap_err();
    assert!(err.to_string().contains("too long") && err.to_string().contains("--theorem"), "{err}");
    assert!(!err.to_string().contains("  "), "no runs of spaces in the message: {err}");
}

#[test]
fn export_modules_are_those_defining_the_names() {
    let decls = [
        src("Solution.main", "Solution.main", None),
        src("Paper.tele", "_private.Paper.Identity.0.Paper.tele", None),
        src("Paper.other", "Paper.other", None),
    ];
    let mut decls = decls.to_vec();
    decls[0].module = "Solution".into();
    let mut challenge = decls[0].clone();
    challenge.module = "Challenge".into();
    decls.push(challenge);
    let mut p = load_project(Path::new("fixtures/slop"), &[]).unwrap();
    (p.challenge_module, p.solution_module) = ("Challenge".into(), "Solution".into());
    let names = ["Solution.main".to_string(), "_private.Paper.Identity.0.Paper.tele".to_string()];
    // A separate Comparator challenge restates the solution's theorems under the same names; importing both clashes.
    assert_eq!(export_modules(&p, &decls, &names), ["Solution", "Paper.Identity"]);
}

#[test]
fn lean_threads_cap_the_build() {
    let p = load_project(Path::new("fixtures/slop"), &[]).unwrap();
    let c = lean_audit::prepare::lake_command(&p, &["build"], Some(1));
    let env: Vec<_> = c.get_envs().map(|(k, v)| (k.to_os_string(), v.map(|v| v.to_os_string()))).collect();
    assert!(env.contains(&("LEAN_NUM_THREADS".into(), Some("1".into()))), "{env:?}");
    let c = lean_audit::prepare::lake_command(&p, &["build"], None);
    assert_eq!(c.get_envs().count(), 0, "no override unless asked");
}

#[test]
#[ignore = "needs elan and a built fixtures/slop"]
fn type_hasher_agrees_with_the_export_index() {
    let p = load_project(Path::new("fixtures/slop"), &[]).unwrap();
    let tool = build_type_hasher(&p.toolchain).unwrap();
    let out = std::env::temp_dir().join("lean-audit-slop-typehash.idx");
    let ok = type_hash_command(&tool, &out, &["Slop".into()]).current_dir(&p.dir).status().unwrap().success();
    assert!(ok, "typehash failed");
    let lean = read_index(&out).unwrap();
    let rust = index_theorem_types(Path::new("tests/fixtures/slop/export.ndjson")).unwrap();
    let common: Vec<&String> = rust.keys().filter(|n| lean.contains_key(*n)).collect();
    assert!(common.len() > 20, "only {} theorems in both indexes", common.len());
    for n in common {
        assert_eq!(lean[n], rust[n], "{n}");
    }
    assert!(lean.contains_key("Slop.my_add_comm"));
    std::fs::remove_file(out).ok();
}

#[test]
fn the_mathlib_index_name_carries_the_hash_version() {
    let p = mathlib_index_path("0df444a").unwrap();
    assert_eq!(p.file_name().unwrap().to_str().unwrap(), format!("mathlib-0df444a-v{INDEX_VERSION}.idx"));
}

#[test]
fn a_failed_export_leaves_no_file_behind() {
    let out = std::env::temp_dir().join("lean-audit-export-to.ndjson");
    std::fs::write(&out, "an earlier export").unwrap();
    let mut bad = std::process::Command::new("rustc");
    bad.arg("--no-such-flag");
    assert!(export_to(bad, Path::new("."), &out).is_err());
    assert!(!out.exists(), "neither a cut-off nor an earlier export may be left for analyze to read");
    let mut good = std::process::Command::new("rustc");
    good.arg("--version");
    export_to(good, Path::new("."), &out).unwrap();
    assert!(std::fs::read_to_string(&out).unwrap().starts_with("rustc"));
    std::fs::remove_file(&out).ok();
}

#[test]
fn a_private_main_theorem_exports_by_its_kernel_name() {
    let decls = [src("Plain.helper", "_private.Plain.Basic.0.Plain.helper", None)];
    assert_eq!(export_names(&["Plain.helper".into()], &decls), ["_private.Plain.Basic.0.Plain.helper"]);
}

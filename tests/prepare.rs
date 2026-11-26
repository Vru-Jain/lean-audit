use lean_audit::prepare::{export_command, export_modules, lean4export_tags};
use lean_audit::project::load_project;
use std::path::Path;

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
    assert!(err.to_string().contains("too long"), "{err}");
}

#[test]
fn export_modules_skip_the_challenge_and_missing_roots() {
    let p = load_project(Path::new("fixtures/slop")).unwrap();
    // The fixture's challenge and solution are the same module, so it stays.
    assert_eq!(export_modules(&p), ["Slop"]);
}

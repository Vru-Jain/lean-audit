use lean_audit::project::{lean_libs_from_lakefile_lean, load_project};
use std::path::Path;

#[test]
fn lakefile_lean_libraries() {
    let text = r#"import Lake
open Lake DSL

package «my-pkg» where
  leanOptions := #[⟨`autoImplicit, false⟩]

-- lean_lib Commented
@[default_target]
lean_lib «Foo» where
  globs := #[.submodules `Foo]

lean_lib Bar

lean_exe «cli» where
  root := `Main
"#;
    assert_eq!(lean_libs_from_lakefile_lean(text), ["Foo", "Bar"]);
}

#[test]
fn no_comparator_uses_given_theorems() {
    let p = load_project(Path::new("fixtures/plain"), &["Plain.main".into()]).unwrap();
    assert_eq!(p.libs, ["Plain"]);
    assert_eq!(p.roots, ["Plain.main"]);
    assert!(p.challenge_module.is_empty() && p.solution_module.is_empty());
    assert_eq!(p.permitted_axioms, ["propext", "Classical.choice", "Quot.sound"]);
    assert_eq!(p.toolchain, "leanprover/lean4:v4.33.1");
}

#[test]
fn comparator_names_the_roots_unless_theorems_are_given() {
    let p = load_project(Path::new("fixtures/slop"), &[]).unwrap();
    assert_eq!(p.roots, ["Slop.thm_main"]);
    let p = load_project(Path::new("fixtures/slop"), &["Slop.lem_base".into()]).unwrap();
    assert_eq!(p.roots, ["Slop.lem_base"]);
    assert_eq!(p.solution_module, "Slop", "the Comparator modules are still read");
}

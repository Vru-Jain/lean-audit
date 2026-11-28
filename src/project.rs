//! The target project's toolchain, libraries, and main theorems (from a Comparator file when there is one).

use anyhow::{bail, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectInfo {
    pub dir: PathBuf,
    pub toolchain: String,
    pub libs: Vec<String>,
    pub challenge_module: String,
    pub solution_module: String,
    pub roots: Vec<String>,
    pub permitted_axioms: Vec<String>,
}

#[derive(Deserialize)]
struct Lakefile {
    #[serde(default)]
    lean_lib: Vec<LeanLib>,
}

#[derive(Deserialize)]
struct LeanLib {
    name: String,
}

#[derive(Deserialize)]
struct Comparator {
    challenge_module: String,
    solution_module: String,
    theorem_names: Vec<String>,
    permitted_axioms: Vec<String>,
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
}

/// Axioms every Lean development may use; anything else is reported.
const STANDARD_AXIOMS: [&str; 3] = ["propext", "Classical.choice", "Quot.sound"];

static LEAN_LIB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*lean_lib\s+«?([^\s«»]+)»?").unwrap());

/// Library names declared in a `lakefile.lean`: `lean_lib Foo`, `lean_lib «Foo» where`, comments skipped.
pub fn lean_libs_from_lakefile_lean(text: &str) -> Vec<String> {
    LEAN_LIB.captures_iter(text).map(|c| c[1].to_string()).collect()
}

/// Reads `lakefile.toml` or `lakefile.lean`, and `comparator.json` when present. `theorems`, when given, name the
/// main theorems; otherwise the Comparator file does, or `resolve_roots` picks them from the build.
// shortcut: a single `comparator.json` at the root; add `comparator/config*.json` when a target needs it.
pub fn load_project(dir: &Path, theorems: &[String]) -> Result<ProjectInfo> {
    let libs = if dir.join("lakefile.toml").exists() {
        let lake: Lakefile = toml::from_str(&read(&dir.join("lakefile.toml"))?).context("parsing lakefile.toml")?;
        lake.lean_lib.into_iter().map(|l| l.name).collect()
    } else if dir.join("lakefile.lean").exists() {
        lean_libs_from_lakefile_lean(&read(&dir.join("lakefile.lean"))?)
    } else {
        bail!("{} has no lakefile.toml or lakefile.lean; point lean-audit at a Lake project", dir.display())
    };
    let comp = dir.join("comparator.json");
    let comp: Option<Comparator> = match comp.exists() {
        true => Some(serde_json::from_str(&read(&comp)?).context("parsing comparator.json")?),
        false => None,
    };
    let roots = match (&comp, theorems.is_empty()) {
        (_, false) => theorems.to_vec(),
        (Some(c), true) => c.theorem_names.clone(),
        (None, true) => Vec::new(),
    };
    Ok(ProjectInfo {
        dir: dir.to_path_buf(),
        toolchain: read(&dir.join("lean-toolchain"))?.trim().to_string(),
        libs,
        challenge_module: comp.as_ref().map(|c| c.challenge_module.clone()).unwrap_or_default(),
        solution_module: comp.as_ref().map(|c| c.solution_module.clone()).unwrap_or_default(),
        roots,
        permitted_axioms: comp
            .map(|c| c.permitted_axioms)
            .unwrap_or_else(|| STANDARD_AXIOMS.iter().map(|a| a.to_string()).collect()),
    })
}

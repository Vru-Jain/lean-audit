//! The target project's toolchain, libraries and Comparator configuration.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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

// shortcut: only `lakefile.toml` and a single `comparator.json` are read; add `lakefile.lean` and
// `comparator/config*.json` when a target needs them.
pub fn load_project(dir: &Path) -> Result<ProjectInfo> {
    let lake: Lakefile = toml::from_str(&read(&dir.join("lakefile.toml"))?).context("parsing lakefile.toml")?;
    let comp: Comparator =
        serde_json::from_str(&read(&dir.join("comparator.json"))?).context("parsing comparator.json")?;
    Ok(ProjectInfo {
        dir: dir.to_path_buf(),
        toolchain: read(&dir.join("lean-toolchain"))?.trim().to_string(),
        libs: lake.lean_lib.into_iter().map(|l| l.name).collect(),
        challenge_module: comp.challenge_module,
        solution_module: comp.solution_module,
        roots: comp.theorem_names,
        permitted_axioms: comp.permitted_axioms,
    })
}

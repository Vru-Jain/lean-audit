//! Builds the target and writes its kernel exports by shelling out to `lake` and `lean4export`. The one Lean
//! program of ours, `src/lean/TypeHash.lean`, only hashes Mathlib's theorem types; elan is never installed by
//! this tool.

use crate::graph::{paper_tag, DEFAULT_PAPER_NAMESPACE};
use crate::project::ProjectInfo;
use crate::resources::{timed, StageResource};
use crate::source::{read_project_decls, resolve_roots, SrcDecl};
use anyhow::{bail, Context, Result};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;

const LEAN4EXPORT_URL: &str = "https://github.com/leanprover/lean4export.git";
/// Windows caps a command line at 32 767 characters; stay well under it.
const MAX_COMMAND_LINE: usize = 30_000;

#[derive(Debug, Clone)]
pub struct PrepareOut {
    pub project_export: PathBuf,
    pub library_index: Option<PathBuf>,
    pub resources: Vec<StageResource>,
}

/// `v<version>`, then `v<major>.<minor>.0` for a stable patch release (release candidates never fall back).
pub fn lean4export_tags(toolchain: &str) -> Vec<String> {
    let v = toolchain.rsplit(':').next().unwrap_or(toolchain).to_string();
    let mut tags = vec![v.clone()];
    if !v.contains('-') {
        if let Some((major_minor, patch)) = v.rsplit_once('.') {
            if patch != "0" && patch.parse::<u32>().is_ok() {
                tags.push(format!("{major_minor}.0"));
            }
        }
    }
    tags
}

pub fn export_command(lean4export: &Path, modules: &[String], names: &[String]) -> Result<Command> {
    let len = "lake env --".len()
        + lean4export.as_os_str().len()
        + modules.iter().chain(names).map(|s| s.len() + 1).sum::<usize>();
    if len > MAX_COMMAND_LINE {
        bail!(
            "export command line too long ({len} characters, limit {MAX_COMMAND_LINE}) for {} declaration names; name the main theorems with --theorem",
            names.len()
        );
    }
    let mut c = Command::new("lake");
    c.arg("env").arg(lean4export).args(modules);
    if !names.is_empty() {
        c.arg("--").args(names);
    }
    Ok(c)
}

/// The modules that define the exported names, so the export sees them whatever the library layout (vp-vnp's
/// `Nc` library has no root file). A separate Comparator challenge module is left out: it restates the
/// solution's theorems under the same names, and importing both clashes.
pub fn export_modules(p: &ProjectInfo, decls: &[SrcDecl], names: &[String]) -> Vec<String> {
    let separate_challenge =
        |m: &str| !p.challenge_module.is_empty() && m == p.challenge_module && m != p.solution_module;
    let mut out: Vec<String> = Vec::new();
    for n in names {
        for d in decls.iter().filter(|d| &d.kernel_name == n && !separate_challenge(&d.module)) {
            if !out.contains(&d.module) {
                out.push(d.module.clone());
            }
        }
    }
    out
}

fn run(mut c: Command, what: &str) -> Result<()> {
    let status = c.status().with_context(|| format!("starting {what}"))?;
    if !status.success() {
        bail!("{what} failed with {status}");
    }
    Ok(())
}

/// `lake <args>` in the project. `lean_threads` caps Lean's thread pool, and with it how many modules Lake
/// compiles at once: each Lean process importing Mathlib needs several GB of memory.
pub fn lake_command(p: &ProjectInfo, args: &[&str], lean_threads: Option<usize>) -> Command {
    let mut c = Command::new("lake");
    c.args(args).current_dir(&p.dir);
    if let Some(n) = lean_threads {
        c.env("LEAN_NUM_THREADS", n.to_string());
    }
    c
}

fn cache_dir() -> Result<PathBuf> {
    Ok(dirs::data_local_dir().context("no local data directory")?.join("lean-audit"))
}

/// Where the Mathlib index for a revision is cached; the name carries the hash scheme's version.
pub fn mathlib_index_path(rev: &str) -> Result<PathBuf> {
    Ok(cache_dir()?.join(format!("mathlib-{rev}-v{}.idx", crate::hashidx::INDEX_VERSION)))
}

fn mathlib_rev(p: &ProjectInfo) -> Option<String> {
    let m: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(p.dir.join("lake-manifest.json")).ok()?).ok()?;
    m["packages"].as_array()?.iter().find(|x| x["name"] == "mathlib")?["rev"].as_str().map(String::from)
}

fn build_lean4export(toolchain: &str) -> Result<PathBuf> {
    let tags = lean4export_tags(toolchain);
    for tag in &tags {
        let dir = cache_dir()?.join("tools").join(format!("lean4export-{tag}"));
        if !dir.join(".git").exists() {
            let ok = Command::new("git")
                .args(["clone", "--quiet", "--filter=blob:none", "--branch", tag, LEAN4EXPORT_URL])
                .arg(&dir)
                .status()
                .context("starting git")?
                .success();
            if !ok {
                continue;
            }
        }
        let own = std::fs::read_to_string(dir.join("lean-toolchain")).unwrap_or_default();
        let mut c = Command::new("lake");
        if own.trim() != toolchain {
            c.arg(format!("+{toolchain}"));
        }
        c.args(["build", "lean4export"]).current_dir(&dir);
        run(c, "building lean4export")?;
        return Ok(dir.join(".lake/build/bin").join(format!("lean4export{}", std::env::consts::EXE_SUFFIX)));
    }
    bail!("leanprover/lean4export has no release {} for toolchain {toolchain}", tags.join(" or "))
}

const TYPE_HASH_SOURCE: &str = include_str!("lean/TypeHash.lean");

/// Builds `src/lean/TypeHash.lean` with the project's toolchain; it writes the index `hashidx` would build from
/// a lean4export file, without the export.
pub fn build_type_hasher(toolchain: &str) -> Result<PathBuf> {
    let version = toolchain.rsplit(':').next().unwrap_or(toolchain);
    let dir = cache_dir()?.join("tools").join(format!("typehash-{version}"));
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("Main.lean"), TYPE_HASH_SOURCE)?;
    std::fs::write(dir.join("lean-toolchain"), format!("{toolchain}\n"))?;
    std::fs::write(
        dir.join("lakefile.toml"),
        "name = \"typehash\"\n\n[[lean_exe]]\nname = \"typehash\"\nroot = \"Main\"\nsupportInterpreter = true\n",
    )?;
    let mut c = Command::new("lake");
    c.args(["build", "typehash"]).current_dir(&dir);
    run(c, "building the type hasher")?;
    Ok(dir.join(".lake/build/bin").join(format!("typehash{}", std::env::consts::EXE_SUFFIX)))
}

/// `lake env <typehash> <out> <modules>`; run it in the project so Lake supplies the module search path.
pub fn type_hash_command(tool: &Path, out: &Path, modules: &[String]) -> Command {
    let mut c = Command::new("lake");
    c.arg("env").arg(tool).arg(out).args(modules);
    c
}

/// The roots plus every Paper-tagged or `Paper.`-namespaced declaration, by kernel name: lean4export looks
/// private declarations up as `_private.<Module>.0.<Name>`.
pub fn export_names(roots: &[String], decls: &[SrcDecl]) -> Vec<String> {
    // lean4export finds declarations by kernel name; a private root is named by its short name inside the audit.
    let mut names: Vec<String> = roots
        .iter()
        .map(|r| decls.iter().find(|d| d.name == *r).map_or_else(|| r.clone(), |d| d.kernel_name.clone()))
        .collect();
    for d in decls {
        let tagged = paper_tag(d.docstring.as_deref()).is_some() || d.name.starts_with(DEFAULT_PAPER_NAMESPACE);
        if tagged && !names.contains(&d.kernel_name) {
            names.push(d.kernel_name.clone());
        }
    }
    names
}

/// Runs `c` in `dir` with its standard output in `out`. An earlier `out` is removed first and the new one is
/// renamed into place when `c` succeeds, so a failed run leaves neither a stale nor a cut-off export for `analyze`.
pub fn export_to(mut c: Command, dir: &Path, out: &Path) -> Result<()> {
    if out.exists() {
        std::fs::remove_file(out).with_context(|| format!("removing {}", out.display()))?;
    }
    let partial = out.with_extension("partial");
    c.current_dir(dir).stdout(File::create(&partial).with_context(|| format!("creating {}", partial.display()))?);
    if let Err(e) = run(c, "lean4export") {
        std::fs::remove_file(&partial).ok();
        return Err(e);
    }
    std::fs::rename(&partial, out).with_context(|| format!("writing {}", out.display()))
}

pub fn prepare(p: &ProjectInfo, mathlib_index: bool, lean_threads: Option<usize>) -> Result<PrepareOut> {
    if Command::new("elan").arg("--version").output().is_err() {
        bail!("elan is not installed; install it from https://github.com/leanprover/elan (on Windows: winget install Lean.Elan), then rerun");
    }
    crate::resources::track_children();
    let mut res = Vec::new();
    let rev = mathlib_rev(p);
    if rev.is_some() {
        timed("cache", &mut res, || run(lake_command(p, &["exe", "cache", "get"], None), "lake exe cache get"))?;
    }
    timed("build", &mut res, || run(lake_command(p, &["build"], lean_threads), "lake build"))?;
    let tool = timed("lean4export", &mut res, || build_lean4export(&p.toolchain))?;

    let mut p = p.clone();
    resolve_roots(&mut p)?;
    let p = &p;
    let decls = read_project_decls(p)?;
    let names = export_names(&p.roots, &decls);
    let out_dir = p.dir.join(".lake/lean-audit");
    std::fs::create_dir_all(&out_dir)?;
    let project_export = out_dir.join("project.ndjson");
    timed("export", &mut res, || {
        export_to(export_command(&tool, &export_modules(p, &decls, &names), &names)?, &p.dir, &project_export)
    })?;

    let mut library_index = None;
    if mathlib_index {
        let rev = rev.context("--mathlib-index needs mathlib in lake-manifest.json")?;
        let idx = mathlib_index_path(&rev)?;
        if !idx.exists() {
            // Written aside and renamed, so an interrupted run never leaves a partial index to be reused.
            let partial = idx.with_extension("idx.partial");
            timed("mathlib-index", &mut res, || {
                let hasher = build_type_hasher(&p.toolchain)?;
                let mut c = type_hash_command(&hasher, &partial, &["Mathlib".into()]);
                c.current_dir(&p.dir);
                run(c, "hashing Mathlib's theorem types")
            })?;
            std::fs::rename(&partial, &idx)?;
        }
        library_index = Some(idx);
    }
    std::fs::write(out_dir.join("prepare-resources.json"), serde_json::to_string_pretty(&res)?)?;
    Ok(PrepareOut { project_export, library_index, resources: res })
}

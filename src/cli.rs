//! The analyze pipeline and the run summary.

use crate::align::{align, paper_checks, scope_flags};
use crate::graph::{analyze_lean, DEFAULT_PAPER_NAMESPACE};
use crate::hashidx::{index_theorem_types, read_index};
use crate::kernel::{load_export, recheck_export};
use crate::model::{Audit, LibraryDoc, Severity};
use crate::paper::{parse_statements, read_pages};
use crate::project::{load_project, ProjectInfo};
use crate::resources::{timed, StageResource};
use crate::source::{external_modules, mathlib_doc_url, read_library_decls};
use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct AnalyzeArgs {
    pub dir: PathBuf,
    /// Main theorems named on the command line; see `load_project`.
    pub theorems: Vec<String>,
    pub export: Option<PathBuf>,
    pub paper_pdf: Option<PathBuf>,
    pub paper_text: Option<PathBuf>,
    pub library_index: Option<PathBuf>,
    pub answer_key: Option<PathBuf>,
    pub recheck: bool,
}

/// Writes `contents` under a temporary name and renames it into place, so a reader never sees a half-written file.
/// A symlink or a device such as /dev/stdout is written through instead: a rename would replace it.
pub fn write_whole(path: &Path, contents: &str) -> Result<()> {
    if std::fs::symlink_metadata(path).is_ok_and(|m| !m.is_file()) {
        return std::fs::write(path, contents).with_context(|| format!("writing {}", path.display()));
    }
    // Unique per process and per call: two writers of the same file must not share a temporary.
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("{}-{n}.tmp", std::process::id()));
    let done = std::fs::write(&tmp, contents).and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        std::fs::remove_file(&tmp).ok();
    }
    done.with_context(|| format!("writing {}", path.display()))
}

pub fn audit_path(p: &ProjectInfo) -> PathBuf {
    p.dir.join(".lake/lean-audit/audit.json")
}

pub fn analyze(a: &AnalyzeArgs) -> Result<Audit> {
    let mut p = load_project(&a.dir, &a.theorems)?;
    let roots_auto = crate::source::resolve_roots(&mut p)?;
    let mut res: Vec<StageResource> = std::fs::read_to_string(p.dir.join(".lake/lean-audit/prepare-resources.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let export = a.export.clone().unwrap_or_else(|| p.dir.join(".lake/lean-audit/project.ndjson"));

    let src = timed("source", &mut res, || crate::source::read_project_decls(&p))?;
    if a.recheck {
        timed("recheck", &mut res, || recheck_export(&export))?;
    }
    let k = timed("kernel", &mut res, || load_export(&export))?;
    if roots_auto {
        crate::graph::rank_roots(&mut p.roots, &k, &src);
    }
    let project_idx = timed("index", &mut res, || index_theorem_types(&export))?;
    let library_idx = a.library_index.as_deref().map(read_index).transpose()?;
    let lean = timed("graph", &mut res, || {
        analyze_lean(&p, &k, &src, &project_idx, library_idx.as_ref(), DEFAULT_PAPER_NAMESPACE)
    });
    // Without a paper the audit covers the Lean side only.
    let paper = a.paper_pdf.as_deref().or(a.paper_text.as_deref());
    // An answer key transcribed from the paper's own appendix: parsing stops there, so the key does not grade itself.
    let stop_at = a.answer_key.as_deref().map(crate::bench::answer_key_appendix).transpose()?.flatten();
    let statements = match paper {
        Some(_) => timed("paper", &mut res, || {
            read_pages(a.paper_pdf.as_deref(), a.paper_text.as_deref())
                .map(|pages| parse_statements(&pages, stop_at.as_deref()))
        })?,
        None => Vec::new(),
    };
    let (alignment, paper_flags) = if paper.is_none() {
        (Vec::new(), Vec::new())
    } else {
        timed("align", &mut res, || {
            let (rows, mut flags) = align(&statements, &lean.records);
            let lits: HashMap<String, BTreeSet<u64>> =
                k.iter().map(|d| (d.name.clone(), d.type_nat_lits.clone())).collect();
            flags.extend(paper_checks(&statements, &rows, &lean.route_edges, &lits));
            (rows, flags)
        })
    };
    let library = timed("library", &mut res, || library_docs(&p, &lean.records, &lean.trusted_surface))?;

    let mut flags = lean.flags;
    flags.extend(paper_flags);
    scope_flags(&mut flags, &alignment, &p.roots);
    flags.sort_by(|a, b| (a.severity, a.kind, &a.statement, &a.decl).cmp(&(b.severity, b.kind, &b.statement, &b.decl)));
    let mut audit = Audit {
        project: p.clone(),
        paper: paper.and_then(|f| f.file_name()).map(|f| f.to_string_lossy().into_owned()),
        decls: lean.records,
        statements,
        alignment,
        flags,
        route_edges: lean.route_edges,
        axioms: lean.axioms,
        trusted_surface: lean.trusted_surface,
        trusted_lines: lean.trusted_lines,
        resources: res,
        library,
        bench: None,
    };
    if let Some(key) = &a.answer_key {
        audit.bench = Some(crate::bench::score(&audit, key)?);
    }
    let path = audit_path(&p);
    std::fs::create_dir_all(path.parent().unwrap())?;
    write_whole(&path, &serde_json::to_string_pretty(&audit)?)?;
    Ok(audit)
}

/// Doc links for the external constants in the trusted surface and in Paper-tagged statements, with
/// docstrings read from the Mathlib package when its `.ilean` files are present.
fn library_docs(p: &ProjectInfo, records: &[crate::model::DeclRecord], surface: &[String]) -> Result<Vec<LibraryDoc>> {
    let modules = external_modules(p)?;
    let wanted: BTreeSet<&str> = records
        .iter()
        .filter(|r| {
            surface.contains(&r.src.name) || r.paper_tag.is_some() || r.src.name.starts_with(DEFAULT_PAPER_NAMESPACE)
        })
        .flat_map(|r| r.type_externals.iter().map(String::as_str))
        .filter(|n| modules.contains_key(*n))
        .collect();
    let mut by_module: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for n in &wanted {
        by_module.entry(modules[*n].clone()).or_default().insert(n.to_string());
    }
    let mathlib = p.dir.join(".lake/packages/mathlib");
    let docs: HashMap<String, Option<String>> = if mathlib.exists() {
        let only_mathlib =
            by_module.iter().filter(|(m, _)| m.starts_with("Mathlib")).map(|(m, n)| (m.clone(), n.clone())).collect();
        read_library_decls(&mathlib, &only_mathlib)?.into_iter().map(|d| (d.name, d.docstring)).collect()
    } else {
        HashMap::new()
    };
    Ok(wanted
        .into_iter()
        .map(|n| LibraryDoc {
            name: n.to_string(),
            module: modules[n].clone(),
            docstring: docs.get(n).cloned().flatten(),
            doc_url: mathlib_doc_url(&modules[n], n),
        })
        .collect())
}

pub fn summary(a: &Audit) -> String {
    let mut by_sev: BTreeMap<Severity, usize> = BTreeMap::new();
    for f in &a.flags {
        *by_sev.entry(f.severity).or_default() += 1;
    }
    let mut out = String::new();
    out.push_str(&format!(
        "{} declarations, {} paper statements, {} aligned, trusted surface {} ({} lines)\n",
        a.decls.len(),
        a.statements.len(),
        a.alignment.len(),
        match a.trusted_surface.len() {
            1 => "1 declaration".to_string(),
            n => format!("{n} declarations"),
        },
        a.trusted_lines
    ));
    for (s, n) in by_sev {
        out.push_str(&format!("{s:?}: {n}\n"));
    }
    for r in &a.resources {
        let mem = r.peak_rss_bytes.map_or("?".into(), |b| format!("{} MB", b / 1_000_000));
        let child =
            r.children_peak_bytes.map_or(String::new(), |b| format!(", largest process so far {} MB", b / 1_000_000));
        out.push_str(&format!("  {:<15} {:>8} ms  peak {mem}{child}\n", r.stage, r.wall_ms));
    }
    out
}

//! Declaration positions from the build's `.ilean` files, and docstrings, attributes and signatures from the
//! `.lean` sources. Layout of `.ilean` v5 is recorded in docs/notes/toolchain.md.

use crate::project::ProjectInfo;
use anyhow::{bail, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SrcDecl {
    /// Plain name (private names unmangled).
    pub name: String,
    /// The name in the kernel environment, `_private.<Module>.0.<Name>` for private declarations.
    pub kernel_name: String,
    pub module: String,
    pub file: PathBuf,
    /// 1-based, inclusive; starts at the docstring when there is one.
    pub lines: (u32, u32),
    pub docstring: Option<String>,
    pub attributes: Vec<String>,
    pub signature: String,
}

pub fn read_project_decls(p: &ProjectInfo) -> Result<Vec<SrcDecl>> {
    let mut out = Vec::new();
    for ilean in ilean_files(&p.dir.join(".lake/build/lib/lean"))? {
        let f = IleanFile::read(&ilean)?;
        let root = f.module.split('.').next().unwrap_or_default();
        if p.libs.iter().any(|l| l == root) {
            out.extend(f.decls(&p.dir, |_| true)?);
        }
    }
    // Two modules may each have a private `aux`; such a name stays the kernel's, so each is judged on its own.
    let mut count: HashMap<String, usize> = HashMap::new();
    for d in &out {
        *count.entry(d.name.clone()).or_default() += 1;
    }
    for d in out.iter_mut().filter(|d| d.kernel_name.starts_with("_private.") && count[&d.name] > 1) {
        d.name = d.kernel_name.clone();
    }
    Ok(out)
}

/// The same reader over a dependency package (e.g. `.lake/packages/mathlib`), limited to the named declarations
/// of the named modules, so only those modules' `.ilean` files are read.
pub fn read_library_decls(
    package_dir: &Path,
    names_by_module: &BTreeMap<String, BTreeSet<String>>,
) -> Result<Vec<SrcDecl>> {
    let mut out = Vec::new();
    for (module, names) in names_by_module {
        let ilean = package_dir.join(".lake/build/lib/lean").join(format!("{}.ilean", module.replace('.', "/")));
        if !ilean.exists() {
            continue;
        }
        out.extend(IleanFile::read(&ilean)?.decls(package_dir, |n| names.contains(n))?);
    }
    Ok(out)
}

/// External constants (Mathlib, core) the project's sources mention, with the module defining each.
pub fn external_modules(p: &ProjectInfo) -> Result<HashMap<String, String>> {
    let mut out = HashMap::new();
    for ilean in ilean_files(&p.dir.join(".lake/build/lib/lean"))? {
        let f = IleanFile::read(&ilean)?;
        let root = f.module.split('.').next().unwrap_or_default();
        if p.libs.iter().any(|l| l == root) {
            for (n, m) in f.external {
                if !p.libs.iter().any(|l| m.split('.').next() == Some(l.as_str())) {
                    out.insert(n, m);
                }
            }
        }
    }
    Ok(out)
}

/// Kernel names of the project's public theorems that no other declaration of the project uses: the results a
/// development builds up to, used as its main theorems when nothing names them.
pub fn top_theorems(p: &ProjectInfo) -> Result<Vec<String>> {
    let mut decls = Vec::new();
    let mut used = HashSet::new();
    for ilean in ilean_files(&p.dir.join(".lake/build/lib/lean"))? {
        let f = IleanFile::read(&ilean)?;
        let root = f.module.split('.').next().unwrap_or_default();
        if p.libs.iter().any(|l| l == root) {
            decls.extend(f.decls(&p.dir, |_| true)?);
            used.extend(f.used);
        }
    }
    Ok(decls
        .into_iter()
        .filter(|d| {
            is_theorem(&d.signature) && !d.kernel_name.starts_with("_private.") && !used.contains(&d.kernel_name)
        })
        .map(|d| d.kernel_name)
        .collect())
}

/// Fills empty `roots` with the top theorems, and checks that named roots are declared in the built sources,
/// writing each the way the audit names that declaration (a private theorem by its short name unless two share it).
/// True when the roots were found automatically.
pub fn resolve_roots(p: &mut ProjectInfo) -> Result<bool> {
    if p.roots.is_empty() {
        p.roots = top_theorems(p)?;
        if p.roots.is_empty() {
            bail!(
                "found no theorem in {} that the rest of the project leaves unused; name one with --theorem",
                p.dir.display()
            );
        }
        return Ok(true);
    }
    let decls = read_project_decls(p)?;
    let mut missing = Vec::new();
    for r in &mut p.roots {
        match decls.iter().find(|d| d.kernel_name == *r || d.name == *r) {
            Some(d) => *r = d.name.clone(),
            None => missing.push(r.clone()),
        }
    }
    if !missing.is_empty() {
        bail!(
            "not declared in the built sources of {}: {} (is the project built, and the name fully qualified?)",
            p.dir.display(),
            missing.join(", ")
        );
    }
    Ok(false)
}

fn is_theorem(signature: &str) -> bool {
    signature.split_whitespace().find(|w| !MODIFIERS.contains(w)).is_some_and(|w| w == "theorem" || w == "lemma")
}

pub fn mathlib_doc_url(module: &str, name: &str) -> String {
    format!("https://leanprover-community.github.io/mathlib4_docs/{}.html#{name}", module.replace('.', "/"))
}

/// `_private.<Module>.0.<Name>` to `<Name>`.
pub fn normalize_decl_name(kernel_name: &str) -> String {
    match kernel_name.strip_prefix("_private.").and_then(|r| r.split_once(".0.")) {
        Some((_, rest)) => rest.to_string(),
        None => kernel_name.to_string(),
    }
}

pub fn module_header(p: &ProjectInfo, module: &str) -> Result<Option<String>> {
    let text = read_source(&p.dir, module)?;
    Ok(text.find("/-!").and_then(|s| {
        let body = &text[s + 3..];
        body.find("-/").map(|e| body[..e].trim().to_string())
    }))
}

pub fn project_imports(p: &ProjectInfo, module: &str) -> Result<Vec<String>> {
    let text = read_source(&p.dir, module)?;
    Ok(text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("import "))
        .map(|m| m.trim().to_string())
        .filter(|m| p.libs.iter().any(|l| m.split('.').next() == Some(l.as_str())))
        .collect())
}

fn source_path(root: &Path, module: &str) -> PathBuf {
    root.join(format!("{}.lean", module.replace('.', "/")))
}

fn read_source(root: &Path, module: &str) -> Result<String> {
    let path = source_path(root, module);
    std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))
}

/// The statement's own module and every project module it imports, directly or through others. Empty without a
/// Comparator challenge module.
pub fn statement_modules(p: &ProjectInfo) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if p.challenge_module.is_empty() {
        return out;
    }
    out.push(p.challenge_module.clone());
    let mut i = 0;
    while i < out.len() {
        for m in project_imports(p, &out[i]).unwrap_or_default() {
            if !out.contains(&m) {
                out.push(m);
            }
        }
        i += 1;
    }
    out
}

/// Library modules with a source file but no `.ilean`, so Lean never checked them: no built module imports them, or
/// their library is not a default target.
// shortcut: assumes each library's sources sit at the project root (Lake's default srcDir); read srcDir from the
// lakefile if a project moves them.
pub fn unbuilt_modules(p: &ProjectInfo) -> Result<Vec<String>> {
    let built = p.dir.join(".lake/build/lib/lean");
    let mut out = Vec::new();
    for lib in &p.libs {
        let mut files: Vec<PathBuf> = vec![p.dir.join(format!("{lib}.lean"))];
        if p.dir.join(lib).is_dir() {
            files.extend(files_with_extension(&p.dir.join(lib), "lean")?);
        }
        for f in files.iter().filter(|f| f.is_file()) {
            let rel = f.strip_prefix(&p.dir)?.with_extension("");
            if !built.join(rel.with_extension("ilean")).exists() {
                out.push(rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("."));
            }
        }
    }
    out.sort();
    Ok(out)
}

fn ilean_files(dir: &Path) -> Result<Vec<PathBuf>> {
    files_with_extension(dir, "ilean")
}

fn files_with_extension(dir: &Path, ext: &str) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let entries = std::fs::read_dir(&d).with_context(|| format!("listing {}", d.display()))?;
        for e in entries {
            let path = e?.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|x| x == ext) {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

#[derive(Deserialize)]
struct IleanJson {
    module: String,
    #[serde(default)]
    decls: HashMap<String, Vec<u32>>,
    #[serde(default)]
    references: HashMap<String, RefInfo>,
}

#[derive(Deserialize)]
struct RefInfo {
    definition: Option<Vec<serde_json::Value>>,
    /// Each usage ends with the name of the declaration it occurs in.
    #[serde(default)]
    usages: Vec<Vec<serde_json::Value>>,
}

#[derive(Deserialize)]
struct RefKey {
    c: Option<ConstRef>,
}

#[derive(Deserialize)]
struct ConstRef {
    m: String,
    n: String,
}

struct IleanFile {
    module: String,
    /// Kernel name to 0-based full range (start line, end line), when listed in `decls`.
    full: HashMap<String, (u32, u32)>,
    /// Kernel names defined in this module, with the 0-based line of the name.
    defined: Vec<(String, u32)>,
    /// Constants used here but defined elsewhere: (name, defining module).
    external: Vec<(String, String)>,
    /// Constants a declaration of this module uses, other than inside their own definition.
    used: HashSet<String>,
}

impl IleanFile {
    fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let j: IleanJson = serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        let full = j.decls.iter().filter(|(_, r)| r.len() >= 4).map(|(n, r)| (n.clone(), (r[0], r[2]))).collect();
        let mut defined = Vec::new();
        let mut external = Vec::new();
        let mut used = HashSet::new();
        for (key, info) in &j.references {
            let Ok(RefKey { c: Some(c) }) = serde_json::from_str::<RefKey>(key) else { continue };
            if info.usages.iter().any(|u| u.get(4).and_then(|v| v.as_str()).is_some_and(|by| by != c.n)) {
                used.insert(c.n.clone());
            }
            let Some(def) = &info.definition else {
                if c.m != j.module {
                    external.push((c.n, c.m));
                }
                continue;
            };
            if c.m == j.module {
                if let Some(line) = def.first().and_then(|v| v.as_u64()) {
                    defined.push((c.n, line as u32));
                }
            }
        }
        defined.sort_by_key(|(_, l)| *l);
        Ok(IleanFile { module: j.module, full, defined, external, used })
    }

    fn decls(&self, src_root: &Path, keep: impl Fn(&str) -> bool) -> Result<Vec<SrcDecl>> {
        let file = source_path(src_root, &self.module);
        let text = std::fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
        let lines: Vec<&str> = text.lines().collect();
        let starts: Vec<u32> = self.defined.iter().map(|(_, l)| *l).collect();
        let mut out = Vec::new();
        for (kname, sel) in &self.defined {
            let name = normalize_decl_name(kname);
            if !keep(&name) {
                continue;
            }
            // A field or constructor has a name of its own but sits inside its type's range: it is part of that type.
            let inside_another = |(k, &(a, b)): (&String, &(u32, u32))| k != kname && a <= *sel && *sel <= b;
            if !self.full.contains_key(kname) && self.full.iter().any(inside_another) {
                continue;
            }
            let (start, end) = match self.full.get(kname) {
                Some(&r) => r,
                None => derive_range(&lines, *sel, &starts),
            };
            let end = end.min(lines.len().saturating_sub(1) as u32);
            let chunk = lines[start as usize..=end as usize].join("\n");
            let (docstring, attributes, signature) = parse_chunk(&chunk);
            out.push(SrcDecl {
                name,
                kernel_name: kname.clone(),
                module: self.module.clone(),
                file: file.clone(),
                lines: (start + 1, end + 1),
                docstring,
                attributes,
                signature,
            });
        }
        // `attribute [implemented_by f] g` adds to g's attributes as `@[implemented_by f]` would.
        for c in lines.iter().filter_map(|l| ATTRIBUTE_COMMAND.captures(l)) {
            let attrs: Vec<String> = c[1].split(',').map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
            for target in c[2].split_whitespace() {
                let suffix = format!(".{target}");
                if let Some(d) = out.iter_mut().find(|d| d.name == target || d.name.ends_with(&suffix)) {
                    d.attributes.extend(attrs.iter().cloned());
                }
            }
        }
        Ok(out)
    }
}

static ATTRIBUTE_COMMAND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^attribute\s+\[([^\]]*)\]\s+(.+)$").unwrap());

/// For declarations `.ilean` lists only by name: back over attributes and a docstring, forward to the line
/// before the next declaration, without trailing blank lines.
fn derive_range(lines: &[&str], sel: u32, starts: &[u32]) -> (u32, u32) {
    let mut start = sel as usize;
    while let Some(prev) = start.checked_sub(1).map(|i| lines[i].trim()) {
        if prev.starts_with("@[") {
            start -= 1;
        } else if prev.ends_with("-/") {
            while start > 0 && !lines[start - 1].contains("/--") {
                start -= 1;
            }
            start = start.saturating_sub(1);
            break;
        } else {
            break;
        }
    }
    let next = starts.iter().copied().filter(|&s| s > sel).min().map_or(lines.len(), |s| s as usize);
    // A declaration's body is indented; the next line that starts at the margin is the next command (a docstring,
    // an attribute, `variable`, ...).
    let next = (sel as usize + 1..next).find(|&i| lines[i].starts_with(|c: char| !c.is_whitespace())).unwrap_or(next);
    let mut end = next.saturating_sub(1).max(sel as usize);
    while end > sel as usize && lines[end].trim().is_empty() {
        end -= 1;
    }
    (start as u32, end as u32)
}

/// Splits a declaration's source into docstring, attributes and signature (up to the top-level `:=`, the
/// first pattern-matching arm, or `where`).
fn parse_chunk(chunk: &str) -> (Option<String>, Vec<String>, String) {
    let mut rest = chunk.trim_start();
    let mut docstring = None;
    if let Some(after) = rest.strip_prefix("/--") {
        if let Some(e) = after.find("-/") {
            docstring = Some(after[..e].trim().to_string());
            rest = after[e + 2..].trim_start();
        }
    }
    let mut attributes = Vec::new();
    while let Some(after) = rest.strip_prefix("@[") {
        let close = closing_bracket(after).unwrap_or(after.len());
        attributes.extend(after[..close].split(',').map(|a| a.trim().to_string()).filter(|a| !a.is_empty()));
        rest = after.get(close + 1..).unwrap_or("").trim_start();
    }
    (docstring, attributes, signature_of(rest))
}

fn closing_bracket(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    for (i, c) in s.char_indices() {
        match c {
            '[' => depth += 1,
            ']' if depth == 0 => return Some(i),
            ']' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Words that may come before a declaration's keyword.
const MODIFIERS: [&str; 8] =
    ["private", "protected", "noncomputable", "nonrec", "partial", "unsafe", "public", "scoped"];

fn signature_of(s: &str) -> String {
    // A line starting with `|` ends the signature at a constructor or a match arm; elsewhere it is a conclusion
    // that begins with an absolute value, `|x| ≤ C`.
    let inductive =
        matches!(s.split_whitespace().find(|w| !MODIFIERS.contains(w)), Some("inductive" | "structure" | "class"));
    let mut depth = 0i32;
    let mut line_start = true;
    let mut prev = ' ';
    for (i, c) in s.char_indices() {
        match c {
            '(' | '[' | '{' | '⟨' => depth += 1,
            ')' | ']' | '}' | '⟩' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            let tail = &s[i..];
            let at_where = prev.is_whitespace()
                && tail.starts_with("where")
                && tail[5..].chars().next().is_none_or(char::is_whitespace);
            let arm = line_start && c == '|' && (inductive || tail.lines().next().is_some_and(|l| l.contains("=>")));
            if tail.starts_with(":=") || arm || at_where {
                return s[..i].trim_end().to_string();
            }
        }
        if c == '\n' {
            line_start = true;
        } else if !c.is_whitespace() {
            line_start = false;
        }
        prev = c;
    }
    s.trim_end().to_string()
}

//! Dependency graph over the kernel export, joined with the source records: reachability, axioms, trusted
//! surface, the route between Paper-tagged theorems, and the Lean-side flags.

use crate::kernel::{DeclKind, KDecl};
use crate::model::{DeclRecord, Flag, FlagKind, PaperTag, TagRole};
use crate::project::ProjectInfo;
use crate::source::{normalize_decl_name, statement_modules, unbuilt_modules, SrcDecl};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

#[derive(Debug, Clone)]
pub struct LeanAnalysis {
    pub records: Vec<DeclRecord>,
    pub route_edges: Vec<(String, String)>,
    pub axioms: BTreeMap<String, Vec<String>>,
    pub trusted_surface: Vec<String>,
    pub trusted_lines: u32,
    pub flags: Vec<Flag>,
}

/// Namespace whose declarations count as Paper-level even without a docstring tag.
pub const DEFAULT_PAPER_NAMESPACE: &str = "Paper.";

/// Proofs above this many distinct term nodes, and above the 99th percentile of the project, are flagged.
const LARGE_PROOF_FLOOR: u64 = 5_000;

/// `(kind, label)` from a docstring starting `**Paper: <Kind> <label>.**`.
/// "<Kind> <label>", then an optional part letter "(a)" and an optional ", <which piece>".
static TAG_REF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(Definition|Lemma|Proposition|Theorem|Corollary|Remark|Display) (\S+?)(?:\s*\([a-z]\))?(,.*)?$")
        .unwrap()
});

/// Reads a `**Paper: ...**` tag: "Lemma lem:hubs.", "Lemma lem:toolkit (a).", "Theorem thm:cut, composition of
/// cuts.", "proof of Lemma lem:circuit, the names.", "display eq:Q.", or free text such as "Units.".
pub fn paper_tag(docstring: Option<&str>) -> Option<PaperTag> {
    let rest = docstring?.trim_start().strip_prefix("**Paper: ")?;
    let text = rest.split("**").next()?.trim().to_string();
    let body = text.trim_end_matches('.').trim();
    let (role, body) = match body.strip_prefix("proof of ") {
        Some(b) => (TagRole::Proof, b),
        None => (TagRole::Statement, body),
    };
    let target = TAG_REF.captures(body).map(|c| {
        let kind = c[1].to_lowercase();
        let kind = format!("{}{}", kind[..1].to_uppercase(), &kind[1..]);
        let role = if role == TagRole::Statement && c.get(3).is_some() { TagRole::Part } else { role };
        (role, (kind, c[2].to_string()))
    });
    Some(match target {
        Some((role, refers_to)) => PaperTag { text, role, refers_to: Some(refers_to) },
        None => PaperTag { text, role: TagRole::Other, refers_to: None },
    })
}

/// The declaration's source lines, as written.
fn source_text(d: &SrcDecl) -> Option<String> {
    let text = std::fs::read_to_string(&d.file).ok()?;
    let lines: Vec<&str> = text.lines().collect();
    let (a, b) = (d.lines.0 as usize - 1, (d.lines.1 as usize).min(lines.len()));
    Some(lines.get(a..b)?.join(
        "
",
    ))
}

/// Compiler-generated names (`_proof_1`, `match_1`, `_private`, `eq_1`, ...), which never appear in source.
fn is_internal(plain: &str) -> bool {
    plain.split('.').any(|c| {
        c.starts_with('_')
            || c.rsplit_once('_').is_some_and(|(pre, n)| {
                n.chars().all(|ch| ch.is_ascii_digit())
                    && !n.is_empty()
                    && ["match", "proof", "eq", "fun"].contains(&pre)
            })
    })
}

struct Ctx<'a> {
    by_name: HashMap<&'a str, &'a KDecl>,
    plain_to_kernel: HashMap<String, &'a str>,
    /// Kernel name to source name; the two differ for private declarations.
    kernel_to_src: HashMap<&'a str, &'a str>,
    src: HashMap<&'a str, &'a SrcDecl>,
}

impl<'a> Ctx<'a> {
    fn new(k: &'a [KDecl], s: &'a [SrcDecl]) -> Self {
        Ctx {
            by_name: k.iter().map(|d| (d.name.as_str(), d)).collect(),
            plain_to_kernel: s.iter().map(|d| (d.name.clone(), d.kernel_name.as_str())).collect(),
            kernel_to_src: s.iter().map(|d| (d.kernel_name.as_str(), d.name.as_str())).collect(),
            src: s.iter().map(|d| (d.name.as_str(), d)).collect(),
        }
    }

    /// The source declaration a kernel name belongs to: itself, or the nearest enclosing source declaration
    /// for auxiliary names (`Slop.matchy.match_1` belongs to `Slop.matchy`).
    fn owner(&self, kname: &str) -> Option<&'a str> {
        // The kernel name first, so two private declarations of the same name stay apart.
        let mut cur = kname;
        loop {
            if let Some(k) = self.kernel_to_src.get(cur) {
                return Some(k);
            }
            let Some((pre, _)) = cur.rsplit_once('.') else { break };
            cur = pre;
        }
        let plain = normalize_decl_name(kname);
        let mut cur = plain.as_str();
        loop {
            if let Some((k, _)) = self.src.get_key_value(cur) {
                return Some(k);
            }
            cur = cur.rsplit_once('.')?.0;
        }
    }

    /// The kernel name of a declaration the audit names `name`; names that are not project declarations pass through.
    fn kname<'b>(&self, name: &'b str) -> &'b str
    where
        'a: 'b,
    {
        self.plain_to_kernel.get(name).copied().unwrap_or(name)
    }

    fn is_project(&self, kname: &str) -> bool {
        self.owner(kname).is_some()
    }

    fn deps(&self, kname: &str) -> impl Iterator<Item = &'a String> + '_ {
        self.by_name.get(kname).into_iter().flat_map(|d| d.type_consts.iter().chain(d.value_consts.iter()))
    }

    fn kdecl(&self, plain: &str) -> Option<&'a KDecl> {
        self.plain_to_kernel.get(plain).and_then(|k| self.by_name.get(k)).copied()
    }
}

/// Orders main theorems found automatically: drops any that another one reaches, then puts the one using the most
/// project declarations first, so the report leads with the result the project builds up to.
pub fn rank_roots(roots: &mut Vec<String>, k: &[KDecl], s: &[SrcDecl]) {
    let cx = Ctx::new(k, s);
    let reach = |root: &str| {
        let root = cx.kname(root);
        let mut owners = BTreeSet::new();
        let mut seen = HashSet::new();
        let mut stack: Vec<&str> = cx.deps(root).map(String::as_str).collect();
        while let Some(n) = stack.pop() {
            // Library code never uses the project, so the walk stays inside it.
            let Some(o) = cx.owner(n) else { continue };
            if seen.insert(n) {
                owners.insert(o);
                stack.extend(cx.deps(n).map(String::as_str));
            }
        }
        owners.remove(cx.owner(root).unwrap_or_default());
        owners
    };
    let sets: Vec<(String, BTreeSet<&str>)> = roots.iter().map(|r| (r.clone(), reach(r))).collect();
    let mut kept: Vec<(&String, usize)> = sets
        .iter()
        .filter(|(r, _)| cx.owner(cx.kname(r)).is_none_or(|o| !sets.iter().any(|(_, set)| set.contains(o))))
        .map(|(r, set)| (r, set.len()))
        .collect();
    kept.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    *roots = kept.into_iter().map(|(r, _)| r.clone()).collect();
}

pub fn analyze_lean(
    p: &ProjectInfo,
    k: &[KDecl],
    s: &[SrcDecl],
    project_idx: &HashMap<String, u64>,
    library_idx: Option<&HashMap<String, u64>>,
    paper_namespace: &str,
) -> LeanAnalysis {
    let cx = Ctx::new(k, s);
    let mut flags = Vec::new();

    // Reachability from the roots, through type and value edges, over the whole export.
    let mut reachable: HashSet<&str> = HashSet::new();
    let mut stack: Vec<&str> = p.roots.iter().map(|r| cx.kname(r)).collect();
    while let Some(n) = stack.pop() {
        if reachable.insert(n) {
            stack.extend(cx.deps(n).map(String::as_str));
        }
    }
    let src_reachable = |plain: &str| cx.plain_to_kernel.get(plain).is_some_and(|kn| reachable.contains(kn));

    // Axioms per root.
    let mut axioms = BTreeMap::new();
    let mut axiom_roots: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for root in &p.roots {
        let mut seen = HashSet::new();
        let mut stack = vec![cx.kname(root)];
        let mut found = BTreeSet::new();
        while let Some(n) = stack.pop() {
            if !seen.insert(n) {
                continue;
            }
            if cx.by_name.get(n).is_some_and(|d| d.kind == DeclKind::Axiom) {
                found.insert(n.to_string());
            }
            stack.extend(cx.deps(n).map(String::as_str));
        }
        for a in &found {
            if !p.permitted_axioms.contains(a) {
                axiom_roots.entry(a.clone()).or_default().push(root.clone());
            }
        }
        axioms.insert(root.clone(), found.into_iter().collect::<Vec<_>>());
    }
    for (a, roots) in axiom_roots {
        let what = if a.contains("._native.native_decide.") { "native_decide axiom" } else { "axiom" };
        flags.push(Flag::new(
            FlagKind::NonStandardAxiom,
            Some(a),
            None,
            format!("{what} outside the permitted set, reached from {}", roots.join(", ")),
        ));
    }

    // Opaque constants of the project on the route; implemented_by / extern anywhere in the project.
    let mut opaque: BTreeSet<&str> = BTreeSet::new();
    for n in &reachable {
        if cx.by_name.get(n).is_some_and(|d| d.kind == DeclKind::Opaque) {
            if let Some(o) = cx.owner(n) {
                opaque.insert(o);
            }
        }
    }
    for o in opaque {
        flags.push(Flag::new(FlagKind::OpaqueOnRoute, Some(o.into()), None, "opaque constant on the route".into()));
    }
    for d in s {
        for a in &d.attributes {
            let kind = if a.starts_with("implemented_by") {
                FlagKind::ImplementedBy
            } else if a.starts_with("extern") {
                FlagKind::Extern
            } else {
                continue;
            };
            flags.push(Flag::new(kind, Some(d.name.clone()), None, format!("attribute @[{a}]")));
        }
    }

    // Paper tags.
    let tags: HashMap<&str, PaperTag> =
        s.iter().filter_map(|d| paper_tag(d.docstring.as_deref()).map(|t| (d.name.as_str(), t))).collect();
    let is_tagged =
        |plain: &str| tags.contains_key(plain) || (!paper_namespace.is_empty() && plain.starts_with(paper_namespace));

    // uses / used_by between source declarations, attributing auxiliary names to their owners.
    let mut uses: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    let mut used_by: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for d in k {
        let Some(from) = cx.owner(&d.name) else { continue };
        for c in d.type_consts.iter().chain(d.value_consts.iter()) {
            if let Some(to) = cx.owner(c) {
                if to != from {
                    uses.entry(from).or_default().insert(to);
                    used_by.entry(to).or_default().insert(from);
                }
            }
        }
    }

    // Contracted route graph. Its nodes are the main theorems and the Paper-tagged declarations; a project with no
    // tags has its documented theorems instead, the ones its authors chose to explain.
    let any_tagged = s.iter().any(|d| is_tagged(&d.name));
    let is_node = |plain: &str| {
        p.roots.iter().any(|r| r == plain)
            || if any_tagged {
                is_tagged(plain)
            } else {
                cx.src.get(plain).is_some_and(|d| d.docstring.is_some())
                    && cx.kdecl(plain).is_some_and(|d| d.kind == DeclKind::Theorem)
            }
    };
    let mut route_edges = BTreeSet::new();
    for t in s.iter().map(|d| d.name.as_str()).filter(|n| is_node(n)) {
        let mut seen = HashSet::new();
        let mut stack: Vec<&str> = uses.get(t).into_iter().flatten().copied().collect();
        while let Some(n) = stack.pop() {
            if !seen.insert(n) {
                continue;
            }
            if is_node(n) {
                route_edges.insert((t.to_string(), n.to_string()));
            } else {
                stack.extend(uses.get(n).into_iter().flatten().copied());
            }
        }
    }

    // Trusted surface: project definitions the roots' statements depend on. An inductive type's meaning includes
    // its constructors' types.
    let mut ctors: HashMap<&str, Vec<&KDecl>> = HashMap::new();
    for d in k.iter().filter(|d| d.kind == DeclKind::Constructor) {
        if let Some((ty, _)) = d.name.rsplit_once('.') {
            ctors.entry(ty).or_default().push(d);
        }
    }
    let mut surface: BTreeSet<&str> = BTreeSet::new();
    let mut seen = HashSet::new();
    let mut stack: Vec<&str> = p
        .roots
        .iter()
        .filter_map(|r| cx.by_name.get(cx.kname(r)))
        .flat_map(|d| d.type_consts.iter().map(String::as_str))
        .filter(|c| cx.is_project(c))
        .collect();
    while let Some(c) = stack.pop() {
        if !seen.insert(c) {
            continue;
        }
        let Some(d) = cx.by_name.get(c) else { continue };
        if d.kind == DeclKind::Theorem {
            continue;
        }
        if let Some(o) = cx.owner(c) {
            surface.insert(o);
        }
        let mut next: Vec<&str> = d.type_consts.iter().map(String::as_str).collect();
        if matches!(d.kind, DeclKind::Definition | DeclKind::Opaque) {
            next.extend(d.value_consts.iter().map(String::as_str));
        }
        if d.kind == DeclKind::Inductive {
            next.extend(ctors.get(c).into_iter().flatten().flat_map(|k| k.type_consts.iter().map(String::as_str)));
        }
        stack.extend(next.into_iter().filter(|n| cx.is_project(n)));
    }
    // Only a Comparator challenge module says where the statement is meant to live.
    let statement_modules = statement_modules(p);
    let has_statement_module = !p.challenge_module.is_empty();
    let mut trusted_lines = 0;
    for n in &surface {
        let d = cx.src[n];
        trusted_lines += d.lines.1 - d.lines.0 + 1;
        if has_statement_module && !statement_modules.contains(&d.module) {
            flags.push(Flag::new(
                FlagKind::TrustedDefOutsideStatement,
                Some(n.to_string()),
                None,
                format!("the statement depends on this definition from {}", d.module),
            ));
        }
    }

    // Source files Lake never built: Lean did not check them, and no declaration above came from them.
    for m in unbuilt_modules(p).unwrap_or_default() {
        flags.push(Flag::new(FlagKind::UnbuiltModule, None, None, format!("{m}: Lake did not build this file")));
    }

    // Dead code.
    for d in s {
        if src_reachable(&d.name) || is_internal(&normalize_decl_name(&d.name)) {
            continue;
        }
        let (kind, detail) = if is_tagged(&d.name) {
            (FlagKind::OffRoutePaper, "Paper-tagged, not used by the main theorems")
        } else {
            (FlagKind::DeadCode, "not used by the main theorems")
        };
        flags.push(Flag::new(kind, Some(d.name.clone()), None, detail.into()));
    }

    // Unused hypotheses.
    for d in s {
        let Some(kd) = cx.kdecl(&d.name) else { continue };
        let unused: Vec<&str> = kd
            .binders
            .iter()
            .filter(|b| b.unused_by_mistake() && b.is_prop != Some(false))
            .map(|b| b.name.as_str())
            .collect();
        if !unused.is_empty() {
            flags.push(Flag::new(
                FlagKind::UnusedHypothesis,
                Some(d.name.clone()),
                None,
                format!("unused: {}", unused.join(", ")),
            ));
        }
    }

    // Standing hypotheses of reachable tagged theorems.
    for d in s.iter().filter(|d| is_tagged(&d.name) && src_reachable(&d.name)) {
        let Some(kd) = cx.kdecl(&d.name) else { continue };
        let heads: Vec<&str> = kd
            .binders
            .iter()
            .filter_map(|b| b.type_head.as_deref())
            .filter(|h| cx.is_project(h) && cx.by_name.get(h).is_some_and(|hd| hd.returns_prop))
            .collect();
        if heads.is_empty() {
            continue;
        }
        let suppliers: Vec<&str> =
            used_by.get(d.name.as_str()).into_iter().flatten().copied().filter(|u| src_reachable(u)).collect();
        flags.push(Flag::new(
            FlagKind::StandingHypothesis,
            Some(d.name.clone()),
            None,
            format!("assumes {}; supplied by {}", heads.join(", "), suppliers.join(", ")),
        ));
    }

    // Duplicates: same theorem type, within the project or against the library.
    let project_theorems: Vec<(&str, u64)> = s
        .iter()
        .filter_map(|d| {
            let kn = *cx.plain_to_kernel.get(&d.name)?;
            (cx.by_name.get(kn)?.kind == DeclKind::Theorem).then_some(())?;
            Some((d.name.as_str(), *project_idx.get(kn)?))
        })
        .collect();
    let mut by_hash: HashMap<u64, Vec<&str>> = HashMap::new();
    for (n, h) in &project_theorems {
        by_hash.entry(*h).or_default().push(n);
    }
    let mut lib_by_hash: HashMap<u64, Vec<&str>> = HashMap::new();
    for (n, h) in library_idx.into_iter().flatten() {
        if !cx.is_project(n) {
            lib_by_hash.entry(*h).or_default().push(n);
        }
    }
    for (n, h) in &project_theorems {
        let mut same: Vec<String> =
            lib_by_hash.get(h).into_iter().flatten().map(|m| format!("{m} (library)")).collect();
        same.sort();
        same.extend(by_hash[h].iter().filter(|m| *m != n).map(|m| format!("{m} (project)")));
        if !same.is_empty() {
            flags.push(Flag::new(
                FlagKind::Duplicate,
                Some(n.to_string()),
                None,
                format!("same statement as {}", same.join(", ")),
            ));
        }
    }

    // Universe restriction, as one grouped flag.
    if p.roots.iter().any(|r| cx.by_name.get(cx.kname(r)).is_some_and(|d| d.uparams > 0)) {
        let mono: Vec<&str> = s
            .iter()
            .filter(|d| is_tagged(&d.name) && src_reachable(&d.name))
            .filter(|d| cx.kdecl(&d.name).is_some_and(|kd| kd.kind == DeclKind::Theorem && kd.uparams == 0))
            .map(|d| d.name.as_str())
            .collect();
        if !mono.is_empty() {
            flags.push(Flag::new(
                FlagKind::UniverseRestricted,
                None,
                None,
                format!(
                    "{} Paper-level theorems on the route are stated for the lowest universe only, while the main theorems are universe-polymorphic: {}",
                    mono.len(),
                    mono.join(", ")
                ),
            ));
        }
    }

    // Very large proofs.
    let mut sizes: Vec<u64> = project_theorems.iter().filter_map(|(n, _)| cx.kdecl(n)).map(|d| d.value_size).collect();
    sizes.sort_unstable();
    if let Some(&p99) = sizes.get(((sizes.len().saturating_sub(1)) as f64 * 0.99) as usize) {
        for (n, _) in &project_theorems {
            let size = cx.kdecl(n).map_or(0, |d| d.value_size);
            if size > p99 && size >= LARGE_PROOF_FLOOR {
                flags.push(Flag::new(
                    FlagKind::LargeProof,
                    Some(n.to_string()),
                    None,
                    format!("proof term of {size} nodes"),
                ));
            }
        }
    }

    let records = s
        .iter()
        .map(|d| {
            let kd = cx.kdecl(&d.name);
            DeclRecord {
                src: d.clone(),
                kind: kd.map(|x| x.kind),
                reachable: src_reachable(&d.name),
                doc_url: None,
                paper_tag: tags.get(d.name.as_str()).cloned(),
                binders: kd.map(|x| x.binders.clone()).unwrap_or_default(),
                type_externals: kd
                    .map(|x| x.type_consts.iter().filter(|c| !cx.is_project(c)).cloned().collect())
                    .unwrap_or_default(),
                source: surface.contains(d.name.as_str()).then(|| source_text(d)).flatten(),
                uses: uses.get(d.name.as_str()).into_iter().flatten().map(|x| x.to_string()).collect(),
                used_by: used_by.get(d.name.as_str()).into_iter().flatten().map(|x| x.to_string()).collect(),
            }
        })
        .collect();

    flags.sort_by(|a, b| (a.severity, a.kind, &a.decl).cmp(&(b.severity, b.kind, &b.decl)));
    LeanAnalysis {
        records,
        route_edges: route_edges.into_iter().collect(),
        axioms,
        trusted_surface: surface.into_iter().map(String::from).collect(),
        trusted_lines,
        flags,
    }
}

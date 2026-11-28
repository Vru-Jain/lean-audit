//! Renders an audit as one self-contained HTML file: fonts, styles, script and data inlined. Every text node
//! sits under an element whose `data-source` says where it came from: paper, Lean source, Lean docstring,
//! Mathlib docstring, or computed by this tool. Visual direction: docs/notes/report-direction.md.

use crate::kernel::{DeclKind, Use};
use crate::model::{Audit, DeclRecord, Flag, FlagKind, Severity, Statement};
use maud::{html, Markup, PreEscaped, DOCTYPE};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const CSS: &str = include_str!("style.css");
const JS: &str = include_str!("app.js");
const MONO: &[u8] = include_bytes!("fonts/mono.woff2");
const SERIF: &[u8] = include_bytes!("fonts/serif.woff2");
const SERIF_ITALIC: &[u8] = include_bytes!("fonts/serif-italic.woff2");
/// Flags shown per severity group before "Show more".
const FIRST_FLAGS: usize = 10;

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn font_faces() -> String {
    let face = |family: &str, style: &str, weight: &str, bytes: &[u8]| {
        format!(
            "@font-face{{font-family:\"{family}\";font-style:{style};font-weight:{weight};font-display:swap;src:url(data:font/woff2;base64,{}) format(\"woff2\")}}\n",
            base64(bytes)
        )
    };
    face("LeanAuditSerif", "normal", "400 700", SERIF)
        + &face("LeanAuditSerif", "italic", "400 700", SERIF_ITALIC)
        + &face("LeanAuditMono", "normal", "400", MONO)
}

fn kind_class(k: Option<DeclKind>) -> &'static str {
    match k {
        Some(DeclKind::Theorem) => "k-thm",
        Some(DeclKind::Definition) => "k-def",
        Some(DeclKind::Axiom | DeclKind::Opaque | DeclKind::Quot) => "k-ax",
        Some(DeclKind::Inductive | DeclKind::Constructor | DeclKind::Recursor) => "k-ind",
        None => "k-none",
    }
}

fn kind_word(k: Option<DeclKind>) -> &'static str {
    match k {
        Some(DeclKind::Theorem) => "theorem",
        Some(DeclKind::Definition) => "definition",
        Some(DeclKind::Axiom) => "axiom",
        Some(DeclKind::Opaque) => "opaque",
        Some(DeclKind::Quot) => "quotient",
        Some(DeclKind::Inductive) => "inductive",
        Some(DeclKind::Constructor) => "constructor",
        Some(DeclKind::Recursor) => "recursor",
        None => "not exported",
    }
}

pub fn flag_label(k: FlagKind) -> &'static str {
    use FlagKind::*;
    match k {
        NonStandardAxiom => "Non-standard axiom",
        OpaqueOnRoute => "Opaque on the route",
        ImplementedBy => "implemented_by",
        Extern => "extern",
        NoLeanCounterpart => "No Lean counterpart",
        Misquote => "Misquoted paper",
        TrustedDefOutsideStatement => "Statement uses a library definition",
        UnmatchedLeanTag => "Paper tag matches nothing",
        HeaderNameMismatch => "Header names another theorem",
        DeadCode => "Unused declaration",
        OffRoutePaper => "Paper theorem off the main route",
        Duplicate => "Duplicate statement",
        UnusedHypothesis => "Unused hypothesis",
        RouteCitedUnused => "Cited, not used",
        RouteUsedUncited => "Used, not cited",
        StandingHypothesis => "Standing hypothesis",
        UniverseRestricted => "Lowest universe only",
        ConstantMismatch => "Constants differ",
        LargeProof => "Very large proof",
    }
}

fn sev_word(s: Severity) -> &'static str {
    match s {
        Severity::Critical => "Critical",
        Severity::High => "High",
        Severity::Medium => "Medium",
        Severity::Low => "Low",
    }
}

/// `Lemma A.3` to `st-Lemma-A.3`.
fn card_id(statement: &str) -> String {
    format!("st-{}", statement.replace(' ', "-").replace(['(', ')'], ""))
}

/// Section letter or number of a statement: `A` for Lemma A.3, `1` for Theorem 1.1.
fn section_of(s: &Statement) -> String {
    s.number.split('.').next().unwrap_or_default().to_string()
}

#[derive(Serialize)]
struct PanelDecl<'a> {
    name: &'a str,
    kind: &'static str,
    module: &'a str,
    place: String,
    signature: &'a str,
    docstring: Option<&'a str>,
    source: Option<&'a str>,
    binders: Vec<String>,
    uses: &'a [String],
    used_by: &'a [String],
    statement: Option<&'a str>,
    reachable: bool,
}

#[derive(Serialize)]
struct PanelFlag<'a> {
    decl: &'a str,
    severity: &'static str,
    label: &'static str,
    detail: &'a str,
}

#[derive(Serialize)]
struct LibDoc<'a> {
    docstring: Option<&'a str>,
    module: &'a str,
}

#[derive(Serialize)]
struct PanelData<'a> {
    decls: Vec<PanelDecl<'a>>,
    flags: Vec<PanelFlag<'a>>,
    library: BTreeMap<&'a str, LibDoc<'a>>,
}

/// A binder as its author wrote it: an instance argument nobody named reads `[Field]`, and a leading underscore,
/// Lean's mark for "unused on purpose", gets no note.
pub fn binder_line(b: &crate::kernel::Binder) -> String {
    if b.name.contains("._hyg") {
        return format!("[{}]", b.type_head.as_deref().unwrap_or("instance"));
    }
    let note = match (b.used, b.is_prop) {
        _ if b.name.starts_with('_') => "",
        (Use::Unused, Some(true)) => ", unused hypothesis",
        (Use::Unused, _) => ", unused",
        (Use::Unknown, _) => ", use not determined",
        _ => "",
    };
    match &b.type_head {
        Some(ty) => format!("{} : {ty}{note}", b.name),
        None => format!("{}{note}", b.name),
    }
}

struct View<'a> {
    a: &'a Audit,
    rec: HashMap<&'a str, &'a DeclRecord>,
    stmt_of: HashMap<&'a str, &'a str>,
    flags_by_decl: HashMap<&'a str, Vec<&'a Flag>>,
    flags_by_stmt: HashMap<&'a str, Vec<&'a Flag>>,
    library: HashMap<&'a str, &'a crate::model::LibraryDoc>,
}

impl<'a> View<'a> {
    fn new(a: &'a Audit) -> Self {
        let stmt_of: HashMap<&str, &str> =
            a.alignment.iter().flat_map(|r| r.lean.iter().map(move |l| (l.as_str(), r.statement.as_str()))).collect();
        let mut flags_by_decl: HashMap<&str, Vec<&Flag>> = HashMap::new();
        let mut flags_by_stmt: HashMap<&str, Vec<&Flag>> = HashMap::new();
        for f in &a.flags {
            if let Some(d) = &f.decl {
                flags_by_decl.entry(d).or_default().push(f);
            }
            let st = f.statement.as_deref().or_else(|| f.decl.as_deref().and_then(|d| stmt_of.get(d).copied()));
            if let Some(s) = st {
                flags_by_stmt.entry(s).or_default().push(f);
            }
        }
        View {
            a,
            rec: a.decls.iter().map(|d| (d.src.name.as_str(), d)).collect(),
            stmt_of,
            flags_by_decl,
            flags_by_stmt,
            library: a.library.iter().map(|l| (l.name.as_str(), l)).collect(),
        }
    }

    fn place(&self, d: &DeclRecord) -> String {
        let file = d.src.file.strip_prefix(&self.a.project.dir).unwrap_or(&d.src.file);
        format!("{}:{}", file.to_string_lossy().replace('\\', "/"), d.src.lines.0)
    }

    /// Where a flag points: its statement's card, or the declaration panel.
    fn flag_href(&self, f: &Flag) -> Option<String> {
        let st = f.statement.as_deref().or_else(|| f.decl.as_deref().and_then(|d| self.stmt_of.get(d).copied()));
        match (st, &f.decl) {
            (Some(s), _) => Some(format!("#{}", card_id(s))),
            (None, Some(d)) => Some(format!("#decl/{d}")),
            _ => None,
        }
    }

    fn decl_link(&self, name: &str) -> Markup {
        html! { a.dname href=(format!("#decl/{name}")) data-decl=(name) { (name) } }
    }

    fn verdict(&self) -> Markup {
        let a = self.a;
        let crit = a.flags.iter().filter(|f| f.severity == Severity::Critical).count();
        let mut by_sev: BTreeMap<Severity, usize> = BTreeMap::new();
        for f in &a.flags {
            *by_sev.entry(f.severity).or_default() += 1;
        }
        let nonstd: BTreeSet<&str> = a
            .axioms
            .values()
            .flatten()
            .map(String::as_str)
            .filter(|x| !a.project.permitted_axioms.iter().any(|p| p == x))
            .collect();
        let lede = format!(
            "{} {} ({} lines) to read by eye; {}.",
            a.trusted_surface.len(),
            if a.trusted_surface.len() == 1 { "declaration" } else { "declarations" },
            a.trusted_lines,
            match crit {
                0 => "no critical flags".to_string(),
                1 => "1 critical flag".to_string(),
                n => format!("{n} critical flags"),
            }
        );
        let name = a.project.dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        html! {
            section #verdict data-source="computed" aria-labelledby="title" {
                h1 #title { (name) ": Lean audit" }
                p.lede { (lede) }
                dl.figures {
                    div { dt { "Trusted surface" } dd { a href="#read-by-eye" { (a.trusted_surface.len()) (if a.trusted_surface.len() == 1 { " declaration, " } else { " declarations, " }) (a.trusted_lines) " lines" } } }
                    div {
                        dt { "Axioms" }
                        dd { @if nonstd.is_empty() { "Standard three only" } @else { span.sev-Critical { (nonstd.len()) " non-standard" } } }
                    }
                    div {
                        dt { "Flags" }
                        dd.sevs { @for (s, n) in &by_sev { span class=(format!("sev-{}", sev_word(*s))) { (n) " " (sev_word(*s)) } " " } @if by_sev.is_empty() { "None" } }
                    }
                    div {
                        dt { "Against the answer key" }
                        dd {
                            @match &a.bench {
                                Some(b) => {
                                    "alignment " (format!("{:.0}%", b.align_precision * 100.0)) " precise, " (format!("{:.0}%", b.align_recall * 100.0)) " recall; differences "
                                    (b.differences_caught.0) "/" (b.differences_caught.1) "; routes " (b.routes_caught.0) "/" (b.routes_caught.1)
                                    "; off-route " (b.off_route_found.0) "/" (b.off_route_found.1)
                                }
                                None => "No answer key given.",
                            }
                        }
                    }
                }
                section #read-by-eye aria-labelledby="rbe" {
                    h2 #rbe { "Read by eye" }
                    @for n in &a.trusted_surface {
                        @if let Some(d) = self.rec.get(n.as_str()) {
                            article class=(format!("src {}", kind_class(d.kind))) data-decl=(n) {
                                h3 { (self.decl_link(n)) span.where { (self.place(d)) } }
                                pre data-source="lean-source" { code { (d.source.as_deref().unwrap_or(&d.src.signature)) } }
                            }
                        }
                    }
                    @if a.trusted_surface.is_empty() { p.none { "None: the main theorems mention no project definitions." } }
                }
                section #axioms aria-labelledby="ax" {
                    h2 #ax { "Axioms per main theorem" }
                    table {
                        thead { tr { th scope="col" { "Theorem" } th scope="col" { "Axioms" } } }
                        tbody {
                            @for (root, axs) in &a.axioms {
                                tr {
                                    td { code { (root) } }
                                    td {
                                        @for x in axs {
                                            @let std = a.project.permitted_axioms.contains(x);
                                            code class=(if std { "ax" } else { "ax sev-Critical" }) { (x) } " "
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn flags(&self) -> Markup {
        let mut groups: BTreeMap<Severity, Vec<&Flag>> = BTreeMap::new();
        for f in &self.a.flags {
            groups.entry(f.severity).or_default().push(f);
        }
        html! {
            section #flags data-source="computed" aria-labelledby="fl" {
                h2 #fl { "Flags" }
                @if groups.is_empty() { p.none { "None." } }
                @for (sev, fs) in &groups {
                    section.sev-group data-sev=(sev_word(*sev)) {
                        h3 class=(format!("sev-{}", sev_word(*sev))) { (sev_word(*sev)) " " span.count { (fs.len()) } }
                        ol.flag-list {
                            @for (i, f) in fs.iter().enumerate() {
                                li.flag.more[i >= FIRST_FLAGS] data-severity=(sev_word(f.severity)) {
                                    span.fkind { (flag_label(f.kind)) }
                                    span.ftarget {
                                        @let target = f.statement.as_deref().or(f.decl.as_deref()).unwrap_or("project");
                                        @match self.flag_href(f) { Some(h) => a href=(h) data-decl=[f.decl.as_deref()] { (target) }, None => (target) }
                                    }
                                    span.fdetail { (f.detail) @if f.heuristic { " " span.tag { "heuristic" } } }
                                }
                            }
                        }
                        @if fs.len() > FIRST_FLAGS {
                            @let label = format!("Show {} more", fs.len() - FIRST_FLAGS);
                            button.more-btn type="button" aria-expanded="false" data-label=(label) { (label) }
                        }
                    }
                }
            }
        }
    }

    fn lean_block(&self, name: &str) -> Markup {
        let Some(d) = self.rec.get(name) else {
            return html! { p.none { (name) " is not in the analysed sources." } };
        };
        let libs: Vec<&str> =
            d.type_externals.iter().map(String::as_str).filter(|n| self.library.contains_key(n)).collect();
        html! {
            div class=(format!("ldecl {}", kind_class(d.kind))) data-decl=(name) {
                div.lhead { (self.decl_link(name)) span.where { (kind_word(d.kind)) ", " (self.place(d)) } }
                pre data-source="lean-source" { code { (d.src.signature) } }
                @if !d.binders.is_empty() {
                    ol.binders {
                        @for b in &d.binders {
                            li.unused[b.unused_by_mistake()] { code { (binder_line(b)) } }
                        }
                    }
                }
                @if let Some(doc) = &d.src.docstring { p.doc data-source="lean-docstring" { (doc) } }
                @if !libs.is_empty() {
                    ul.libs aria-label="Library names in the statement" {
                        @for l in &libs { li { a.lib href=(self.library[l].doc_url) data-lib=(l) { (l) } } }
                    }
                }
            }
        }
    }

    fn card(&self, s: &Statement) -> Markup {
        let row = self.a.alignment.iter().find(|r| r.statement == s.id);
        let first_kind = row.and_then(|r| r.lean.first()).and_then(|l| self.rec.get(l.as_str())).and_then(|d| d.kind);
        let lean_uses: BTreeSet<&str> = row
            .map(|r| {
                self.a
                    .route_edges
                    .iter()
                    .filter(|(x, _)| r.lean.contains(x))
                    .filter_map(|(_, y)| self.stmt_of.get(y.as_str()).copied())
                    .filter(|y| *y != s.id)
                    .collect()
            })
            .unwrap_or_default();
        let flags = self.flags_by_stmt.get(s.id.as_str());
        html! {
            article class=(format!("st {}", if row.is_some() { kind_class(first_kind) } else { "k-none" })) id=(card_id(&s.id)) data-statement=(s.id) {
                header {
                    h4 { (s.id) @if let Some(t) = &s.title { " " span.title { (t) } } }
                    span.where { "p. " (s.page) }
                }
                div.cols {
                    div.paper-col {
                        blockquote data-source="paper" { (s.text) }
                        @if !s.proof.is_empty() {
                            details { summary { "Printed proof" } p data-source="paper" { (s.proof) } }
                        }
                    }
                    div.lean-col {
                        @match row {
                            Some(r) => { @for l in &r.lean { (self.lean_block(l)) } }
                            // Most numbered displays are steps inside a proof; only statements lack a counterpart.
                            None if s.kind == "Display" => p.none { "No Lean declaration of its own" },
                            None => p.none.sev-High { "No Lean counterpart" },
                        }
                        @if let Some(r) = row.filter(|r| !r.parts.is_empty()) {
                            details.parts {
                                summary { "Parts and proof steps (" (r.parts.len()) ")" }
                                ul { @for p in &r.parts { li { (self.decl_link(p)) } } }
                            }
                        }
                        @if row.is_some() && (!s.cites.is_empty() || !lean_uses.is_empty()) {
                            dl.uses {
                                dt { "Printed proof cites" }
                                dd { @for c in &s.cites { span.miss[!lean_uses.contains(c.as_str())] { (c) } " " } @if s.cites.is_empty() { "nothing" } }
                                dt { "Lean proof uses" }
                                dd { @for u in &lean_uses { span.miss[!s.cites.iter().any(|c| c == u)] { (u) } " " } @if lean_uses.is_empty() { "no other numbered statement" } }
                            }
                        }
                        @if let Some(fs) = flags {
                            ul.chips {
                                @for f in fs.iter().filter(|f| f.kind != FlagKind::NoLeanCounterpart) {
                                    li data-severity=(sev_word(f.severity)) class=(format!("sev-{}", sev_word(f.severity))) title=(f.detail) { (flag_label(f.kind)) }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn paper_map(&self) -> Markup {
        let mut sections: Vec<(String, Vec<&Statement>)> = Vec::new();
        for s in &self.a.statements {
            let sec = section_of(s);
            match sections.last_mut() {
                Some((k, v)) if *k == sec => v.push(s),
                _ => sections.push((sec, vec![s])),
            }
        }
        html! {
            section #paper-map data-source="computed" aria-labelledby="pm" {
                h2 #pm { "Paper map" }
                @if self.a.paper.is_none() { p.none { "No paper was given; this audit covers the Lean side only." } }
                @else if sections.is_empty() { p.none { "No numbered statements were found in the paper." } }
                div.map {
                    nav.rail aria-label="Paper sections" {
                        ol { @for (k, _) in &sections { li { a href=(format!("#sec-{k}")) { (k) } } } }
                    }
                    div.cards {
                        @for (k, sts) in &sections {
                            section.sec id=(format!("sec-{k}")) aria-label=(format!("Section {k}")) {
                                h3.sec-head { "Section " (k) }
                                @for s in sts { (self.card(s)) }
                            }
                        }
                    }
                }
            }
        }
    }

    /// The first Paper-tagged declarations a root reaches, through untagged ones.
    fn tagged_frontier(&self, root: &str) -> Vec<&'a str> {
        let tagged = |n: &str| self.rec.get(n).is_some_and(|d| d.paper_tag.is_some() || self.stmt_of.contains_key(n));
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        let mut stack: Vec<&str> =
            self.rec.get(root).map(|d| d.uses.iter().map(String::as_str).collect()).unwrap_or_default();
        while let Some(n) = stack.pop() {
            if !seen.insert(n) {
                continue;
            }
            if let Some(d) = self.rec.get(n) {
                if tagged(n) {
                    out.push(d.src.name.as_str());
                } else {
                    stack.extend(d.uses.iter().map(String::as_str));
                }
            }
        }
        out.sort();
        out
    }

    fn route_node(
        &self,
        name: &'a str,
        children_of: &HashMap<&'a str, Vec<&'a str>>,
        seen: &mut BTreeSet<&'a str>,
    ) -> Markup {
        let label = self.stmt_of.get(name).map(|s| s.to_string()).unwrap_or_else(|| name.to_string());
        let href = match self.stmt_of.get(name) {
            Some(s) => format!("#{}", card_id(s)),
            None => format!("#decl/{name}"),
        };
        let nflags = self.flags_by_decl.get(name).map_or(0, Vec::len);
        let kids = children_of.get(name).cloned().unwrap_or_default();
        let first = seen.insert(name);
        html! {
            li data-decl=(name) {
                @if first && !kids.is_empty() {
                    details {
                        summary { a href=(href) { (label) } @if label != name { " " span.where { (name) } } @if nflags > 0 { " " span.count { (nflags) " flags" } } }
                        ul { @for k in kids { (self.route_node(k, children_of, seen)) } }
                    }
                } @else {
                    a href=(href) { (label) } @if label != name { " " span.where { (name) } }
                    @if nflags > 0 { " " span.count { (nflags) " flags" } }
                    @if !first && !kids.is_empty() { " " span.seen { "expanded above" } }
                }
            }
        }
    }

    fn route(&self) -> Markup {
        let mut children_of: HashMap<&str, Vec<&str>> = HashMap::new();
        for (x, y) in &self.a.route_edges {
            children_of.entry(x.as_str()).or_default().push(y.as_str());
        }
        let roots: Vec<&str> = self.a.project.roots.iter().map(String::as_str).collect();
        for r in &roots {
            if !children_of.contains_key(r) {
                children_of.insert(r, self.tagged_frontier(r));
            }
        }
        let mut seen = BTreeSet::new();
        html! {
            section #route data-source="computed" aria-labelledby="rt" {
                h2 #rt { "Route from the main theorems" }
                ul.route { @for r in &roots { (self.route_node(r, &children_of, &mut seen)) } }
            }
        }
    }

    fn data_json(&self) -> String {
        let a = self.a;
        let data = PanelData {
            decls: a
                .decls
                .iter()
                .map(|d| PanelDecl {
                    name: &d.src.name,
                    kind: kind_word(d.kind),
                    module: &d.src.module,
                    place: self.place(d),
                    signature: &d.src.signature,
                    docstring: d.src.docstring.as_deref(),
                    source: d.source.as_deref(),
                    binders: d.binders.iter().map(binder_line).collect(),
                    uses: &d.uses,
                    used_by: &d.used_by,
                    statement: self.stmt_of.get(d.src.name.as_str()).copied(),
                    reachable: d.reachable,
                })
                .collect(),
            flags: a
                .flags
                .iter()
                .filter_map(|f| {
                    Some(PanelFlag {
                        decl: f.decl.as_deref()?,
                        severity: sev_word(f.severity),
                        label: flag_label(f.kind),
                        detail: &f.detail,
                    })
                })
                .collect(),
            library: a
                .library
                .iter()
                .map(|l| (l.name.as_str(), LibDoc { docstring: l.docstring.as_deref(), module: &l.module }))
                .collect(),
        };
        // `</` would end the script element early.
        serde_json::to_string(&data).expect("serializable").replace("</", "<\\/")
    }
}

pub fn render(audit: &Audit) -> String {
    let v = View::new(audit);
    let name = audit.project.dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let page = html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="generator" content="lean-audit";
                title { (name) ": Lean audit" }
                style { (PreEscaped(font_faces())) (PreEscaped(CSS)) }
            }
            body {
                a.skip href="#flags" data-source="computed" { "Skip to flags" }
                main {
                    (v.verdict())
                    (v.flags())
                    (v.paper_map())
                    (v.route())
                }
                aside #decl data-source="computed" hidden aria-label="Declaration" tabindex="-1" {
                    button.close type="button" { "Close" }
                    div.panel-body {}
                }
                div #tip role="tooltip" data-source="mathlib-docstring" hidden {}
                script #data type="application/json" { (PreEscaped(v.data_json())) }
                script { (PreEscaped(JS)) }
            }
        }
    };
    page.into_string()
}

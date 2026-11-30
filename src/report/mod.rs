//! Renders an audit as one self-contained HTML file: fonts, styles, script and data inlined. Every text node
//! sits under an element whose `data-source` says where it came from: paper, Lean source, Lean docstring,
//! Mathlib docstring, or computed by this tool. Visual direction: docs/notes/report-direction-v2.md.

use crate::kernel::{DeclKind, Use};
use crate::model::{Audit, DeclRecord, Flag, FlagKind, Severity, Statement};
use maud::{html, Markup, PreEscaped, DOCTYPE};

mod map;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const CSS: &str = include_str!("style.css");
const JS: &str = include_str!("app.js");
const MONO: &[u8] = include_bytes!("fonts/mono.woff2");
const SERIF: &[u8] = include_bytes!("fonts/serif.woff2");
const SERIF_ITALIC: &[u8] = include_bytes!("fonts/serif-italic.woff2");
/// Warnings shown per kind before "Show more".
const FIRST_FLAGS: usize = 5;
/// Main theorems printed in full at the top, so the guarantee steps stay near the first screen; the rest are listed.
const MAIN_SHOWN: usize = 1;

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
        Misquote => "Quote differs from the paper",
        TrustedDefOutsideStatement => "Definition outside the statement file",
        UnmatchedLeanTag => "Paper tag matches nothing",
        HeaderNameMismatch => "Header names another theorem",
        DeadCode => "Unused code",
        OffRoutePaper => "Not used by the main theorems",
        Duplicate => "Duplicate statement",
        UnusedHypothesis => "Unused hypothesis",
        RouteCitedUnused => "Cited, not used",
        RouteUsedUncited => "Used, not cited",
        StandingHypothesis => "Extra assumption",
        UniverseRestricted => "Lowest universe only",
        UnbuiltModule => "Module never built",
        ConstantMismatch => "Constants differ",
        LargeProof => "Very large proof",
    }
}

/// One line on what a kind of warning means, for a reader who has not met it before.
fn flag_meaning(k: FlagKind) -> &'static str {
    use FlagKind::*;
    match k {
        NonStandardAxiom => "The proof relies on something Lean takes on trust; sorry and native_decide land here.",
        OpaqueOnRoute => "A definition Lean cannot look inside sits on the way to the main theorem.",
        ImplementedBy | Extern => "Code swapped for other code when run; the checked definition is not what runs.",
        NoLeanCounterpart => "A numbered statement of the paper that no Lean declaration names or quotes.",
        Misquote => "A docstring says it quotes the paper, but the words differ.",
        TrustedDefOutsideStatement => "A definition the statement depends on lives outside the statement file.",
        UnmatchedLeanTag => "A docstring tag names a statement the paper does not have.",
        HeaderNameMismatch => "The paper names one Lean theorem for a statement; that theorem quotes another.",
        DeadCode => "Code that nothing on the way to the main theorems uses.",
        OffRoutePaper => "A result of the paper that is formalized but not used by the main theorems.",
        Duplicate => "Two theorems with exactly the same statement.",
        UnusedHypothesis => "An assumption the proof never uses; the theorem holds without it.",
        RouteCitedUnused => "The printed proof cites a result that the Lean proof does not use.",
        RouteUsedUncited => "The Lean proof uses a result that the printed proof does not cite.",
        StandingHypothesis => {
            "The Lean statement assumes something as a hypothesis; check that the paper assumes it too."
        }
        UniverseRestricted => "Stated only for types in the lowest universe, not for all types.",
        UnbuiltModule => {
            "A source file Lake did not build, so Lean never checked it; the main theorems use nothing in it."
        }
        ConstantMismatch => "A number in the paper's statement does not appear in the Lean statement.",
        LargeProof => "A proof large enough to be hard to review by reading.",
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

/// `5387` to `5,387`.
fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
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
    statements: Vec<&'a str>,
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
    map: &'a map::MapData,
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
    /// Declaration to the statements it formalizes: one declaration can stand for a statement printed twice.
    stmt_of: HashMap<&'a str, Vec<&'a str>>,
    /// Statement to the other statements its Lean proof uses.
    uses: HashMap<&'a str, BTreeSet<&'a str>>,
    flags_by_decl: HashMap<&'a str, Vec<&'a Flag>>,
    flags_by_stmt: HashMap<&'a str, Vec<&'a Flag>>,
    library: HashMap<&'a str, &'a crate::model::LibraryDoc>,
}

impl<'a> View<'a> {
    fn new(a: &'a Audit) -> Self {
        let mut stmt_of: HashMap<&str, Vec<&str>> = HashMap::new();
        for r in &a.alignment {
            for l in &r.lean {
                stmt_of.entry(l.as_str()).or_default().push(r.statement.as_str());
            }
        }
        let mut flags_by_decl: HashMap<&str, Vec<&Flag>> = HashMap::new();
        let mut flags_by_stmt: HashMap<&str, Vec<&Flag>> = HashMap::new();
        for f in &a.flags {
            if let Some(d) = &f.decl {
                flags_by_decl.entry(d).or_default().push(f);
            }
            let sts: Vec<&str> = match (&f.statement, &f.decl) {
                (Some(s), _) => vec![s.as_str()],
                (None, Some(d)) => stmt_of.get(d.as_str()).cloned().unwrap_or_default(),
                (None, None) => Vec::new(),
            };
            for s in sts {
                flags_by_stmt.entry(s).or_default().push(f);
            }
        }
        View {
            a,
            rec: a.decls.iter().map(|d| (d.src.name.as_str(), d)).collect(),
            stmt_of,
            uses: crate::align::statement_uses(&a.alignment, &a.route_edges),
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
        let st =
            f.statement.as_deref().or_else(|| f.decl.as_deref().and_then(|d| self.stmt_of.get(d)?.first().copied()));
        match (st, &f.decl) {
            (Some(s), _) => Some(format!("#{}", card_id(s))),
            (None, Some(d)) => Some(format!("#decl/{d}")),
            _ => None,
        }
    }

    fn decl_link(&self, name: &str) -> Markup {
        html! { a.dname href=(format!("#decl/{name}")) data-decl=(name) { (name) } }
    }

    /// The claim: the main theorems as Lean states them, then the four steps of what Lean guarantees.
    fn claim(&self) -> Markup {
        let a = self.a;
        let name = a.project.dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        html! {
            section #claim data-source="computed" aria-labelledby="title" {
                h1 #title { (name) ": what the Lean code claims" }
                @match self.sorried() {
                    0 => p.lede { "Lean has checked every proof; whether the statements say what is intended is for a person to check." },
                    n => p.lede {
                        "Lean accepted the code, but "
                        @match (n, a.project.roots.len()) {
                            (1, 1) => "its main theorem rests",
                            (1, t) => (format!("1 of its {t} main theorems rests")),
                            (n, t) => (format!("{n} of its {t} main theorems rest")),
                        }
                        " on sorry, a proof left unfinished."
                    },
                }
                @for r in a.project.roots.iter().take(MAIN_SHOWN) {
                    @if let Some(d) = self.rec.get(r.as_str()) {
                        div.main-thm {
                            pre data-source="lean-source" { code { (d.src.signature) } }
                            @if let Some(doc) = &d.src.docstring { p.doc data-source="lean-docstring" { (doc) } }
                            @if let Some(def) = self.named_definition(d) {
                                p.says { "where " (self.decl_link(&def.src.name)) " says" }
                                pre data-source="lean-source" { code { (def.source.as_deref().unwrap_or(&def.src.signature)) } }
                            }
                        }
                    }
                }
                @if a.project.roots.len() > MAIN_SHOWN {
                    details.more-main {
                        summary { (a.project.roots.len() - MAIN_SHOWN) " more main theorems" }
                        ul { @for r in a.project.roots.iter().skip(MAIN_SHOWN) { li { (self.decl_link(r)) } } }
                    }
                }
                (self.steps())
                @if let Some(b) = &a.bench {
                    p.bench {
                        "Scored against an answer key: claims matched "
                        span.term data-note="Precise: of the matches made here, the share the key also makes. Found: of the key's matches, the share made here." {
                            (format!("{:.0}% precise, {:.0}% found", b.align_precision * 100.0, b.align_recall * 100.0))
                        }
                        "; differences caught " (b.differences_caught.0) " of " (b.differences_caught.1)
                        "; routes " (b.routes_caught.0) " of " (b.routes_caught.1)
                        "; off the main route " (b.off_route_found.0) " of " (b.off_route_found.1) "."
                    }
                }
            }
        }
    }

    /// Main theorems whose axioms include `sorryAx`: Lean accepted them, but their proofs are unfinished.
    fn sorried(&self) -> usize {
        self.a.axioms.values().filter(|ax| ax.iter().any(|x| x == "sorryAx")).count()
    }

    /// What "verified" means here, as four linked steps with their real results.
    fn steps(&self) -> Markup {
        let a = self.a;
        // Distinct names: a Comparator project's Challenge and Solution files can both record the main theorem.
        let checked = a
            .decls
            .iter()
            .filter(|d| d.kind.is_some())
            .map(|d| d.src.kernel_name.as_str())
            .collect::<BTreeSet<_>>()
            .len();
        let nonstd: BTreeSet<&str> = a
            .axioms
            .values()
            .flatten()
            .map(String::as_str)
            .filter(|x| !a.project.permitted_axioms.iter().any(|p| p == x))
            .collect();
        let defs = a.trusted_surface.len();
        let numbered = a.statements.iter().filter(|s| s.kind != "Display").count();
        let matched = a.statements.iter().filter(|s| s.kind != "Display" && self.aligned(&s.id)).count();
        // Without a paper there is nothing to match; the last step points at the results instead.
        let results: BTreeSet<&str> = a
            .route_edges
            .iter()
            .flat_map(|(x, y)| [x.as_str(), y.as_str()])
            .chain(a.project.roots.iter().map(String::as_str))
            .collect();
        let step4 = match a.paper {
            None => ("#map", "none", "Its results, in order", format!("{} on the claim map", results.len())),
            Some(_) if numbered > 0 && matched == numbered => {
                ("#claims", "ok", "The claims match the paper", format!("All {numbered} statements matched"))
            }
            Some(_) => (
                "#claims",
                "check",
                "The claims match the paper",
                format!("{matched} of {numbered} statements matched"),
            ),
        };
        let steps = [
            match self.sorried() {
                0 => ("#map", "ok", "Lean checked every proof", format!("{} declarations", thousands(checked)), None),
                n => (
                    "#map",
                    "bad",
                    "Lean checked every proof",
                    format!("sorry in {n} main theorem{}", if n == 1 { "" } else { "s" }),
                    None,
                ),
            },
            (
                "#axioms",
                if nonstd.is_empty() { "ok" } else { "bad" },
                "It uses only the standard axioms",
                if nonstd.is_empty() {
                    "Standard three only".to_string()
                } else {
                    format!("Also {}", nonstd.iter().copied().collect::<Vec<_>>().join(", "))
                },
                Some("An axiom is a statement Lean accepts without proof. propext, Classical.choice and Quot.sound are standard; sorry and native_decide add others."),
            ),
            (
                "#definitions",
                if defs == 0 { "ok" } else { "check" },
                "These definitions fix what it means",
                match defs {
                    0 => "None to read".to_string(),
                    n => format!("Read {n} ({} lines)", a.trusted_lines),
                },
                Some("Lean proves the theorem about these definitions. If one says something other than intended, so does the theorem."),
            ),
            (step4.0, step4.1, step4.2, step4.3, None),
        ];
        html! {
            ol.steps aria-label="What Lean guarantees" {
                @for (href, status, what, result, note) in steps {
                    li data-status=(status) {
                        a href=(href) {
                            span.step-what {
                                @match note {
                                    Some(n) => span.term data-note=(n) { (what) },
                                    None => (what),
                                }
                            }
                            strong.step-result { (result) }
                        }
                    }
                }
            }
        }
    }

    /// The project definition a theorem's statement consists of, as in `theorem main : MainTheorem.{u}`: there the
    /// definition is the claim.
    fn named_definition(&self, d: &DeclRecord) -> Option<&'a DeclRecord> {
        let ty = d.src.signature.rsplit_once(" : ")?.1.trim();
        let ty = ty.split(".{").next()?;
        if ty.is_empty() || !ty.chars().all(|c| c.is_alphanumeric() || c == '.' || c == '_') {
            return None;
        }
        let suffix = format!(".{ty}");
        let name = self.a.trusted_surface.iter().find(|n| *n == ty || n.ends_with(&suffix))?;
        self.rec.get(name.as_str()).copied()
    }

    fn aligned(&self, statement: &str) -> bool {
        self.a.alignment.iter().any(|r| r.statement == statement && !r.lean.is_empty())
    }

    /// The definitions a person must read, and the axioms each main theorem rests on.
    fn definitions(&self) -> Markup {
        let a = self.a;
        html! {
            section #definitions data-source="computed" aria-labelledby="df" {
                h2 #df { "Definitions to read" }
                p.lede-sm { "The main theorems are only as right as these definitions. Lean cannot check that they mean what the paper means." }
                @for n in &a.trusted_surface {
                    @if let Some(d) = self.rec.get(n.as_str()) {
                        article class=(format!("src {}", kind_class(d.kind))) data-decl=(n) {
                            h3 { (self.decl_link(n)) span.where { (self.place(d)) } }
                            pre data-source="lean-source" { code { (d.source.as_deref().unwrap_or(&d.src.signature)) } }
                        }
                    }
                }
                @if a.trusted_surface.is_empty() { p.none { "None: the main theorems mention no project definitions." } }
                section #axioms aria-labelledby="ax" {
                    h3 #ax { "Axioms per main theorem" }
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

    fn map_section(&self, m: &map::ClaimMap) -> Markup {
        html! {
            section #map data-source="computed" aria-labelledby="mp" {
                h2 #mp { span.term tabindex="0" data-note="Each claim sits in a column by how far below the main theorems it is. Hover or focus one to draw what it uses." { "Claim map" } }
                p.legend {
                    span.key data-status="ok" { "no warnings" } " "
                    span.key data-status="check" { "Medium warnings" } " "
                    span.key data-status="bad" { "High or Critical" } " "
                    span.key data-status="absent" { "no Lean" } " "
                    span.where { "Rounded: theorem. Square: definition." }
                }
                (map::render(m))
            }
        }
    }

    fn flags(&self) -> Markup {
        let a = self.a;
        let mut by_sev: BTreeMap<Severity, usize> = BTreeMap::new();
        let mut by_kind: BTreeMap<(Severity, FlagKind), Vec<&Flag>> = BTreeMap::new();
        for f in &a.flags {
            *by_sev.entry(f.severity).or_default() += 1;
            by_kind.entry((f.severity, f.kind)).or_default().push(f);
        }
        html! {
            section #flags data-source="computed" aria-labelledby="fl" {
                h2 #fl { "Things to check" }
                @if a.flags.is_empty() { p.none { "None." } }
                @else {
                    p.lede-sm { "Warnings from the checks, most serious first." }
                    div.sevbar role="group" aria-label="Show only one severity" {
                        @for (s, n) in &by_sev {
                            button type="button" data-filter=(sev_word(*s)) aria-pressed="false" style=(format!("flex-grow:{n}")) {
                                span class=(format!("sev-{}", sev_word(*s))) { (n) " " (sev_word(*s)) }
                            }
                        }
                    }
                }
                @for ((sev, kind), fs) in &by_kind {
                    section.kind-group data-sev=(sev_word(*sev)) {
                        h3 { span class=(format!("sev-{}", sev_word(*sev))) { (flag_label(*kind)) } " " span.count { (fs.len()) } }
                        p.what { (flag_meaning(*kind)) }
                        ol.flag-list {
                            @for (i, f) in fs.iter().enumerate() {
                                li.flag.more[i >= FIRST_FLAGS] data-severity=(sev_word(f.severity)) {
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
        let none = BTreeSet::new();
        let lean_uses = self.uses.get(s.id.as_str()).unwrap_or(&none);
        let flags: Vec<&Flag> = self
            .flags_by_stmt
            .get(s.id.as_str())
            .into_iter()
            .flatten()
            .copied()
            .filter(|f| f.kind != FlagKind::NoLeanCounterpart)
            .collect();
        let class = format!("st {}", if row.is_some() { kind_class(first_kind) } else { "k-none" });
        let absent = row.is_none() && s.kind != "Display";
        let head = html! {
            h4 { (s.id) @if let Some(t) = &s.title { " " span.title { (t) } } }
            span.where { "p. " (s.page) }
        };
        let body = html! {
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
                            dd { @for u in lean_uses { span.miss[!s.cites.iter().any(|c| c == u)] { (u) } " " } @if lean_uses.is_empty() { "no other numbered statement" } }
                        }
                    }
                }
            }
            @if !flags.is_empty() {
                ul.marks aria-label="Differences found" {
                    @for f in &flags {
                        li data-severity=(sev_word(f.severity)) {
                            span class=(format!("mark-label sev-{}", sev_word(f.severity))) { (flag_label(f.kind)) }
                            " " span.mark-detail { (f.detail) }
                        }
                    }
                }
            }
        };
        html! {
            @if flags.is_empty() && !absent {
                details class=(class) id=(card_id(&s.id)) data-statement=(s.id) {
                    summary.st-head {
                        (head)
                        span.clean {
                            @match row.and_then(|r| r.lean.first()) {
                                Some(l) => { "matched to " code { (l) } "; no differences found" }
                                None => "no Lean declaration of its own",
                            }
                        }
                    }
                    div.st-body { (body) }
                }
            } @else {
                article class=(class) id=(card_id(&s.id)) data-statement=(s.id) {
                    header.st-head { (head) }
                    (body)
                }
            }
        }
    }

    fn claims(&self) -> Markup {
        let mut sections: Vec<(String, Vec<&Statement>)> = Vec::new();
        for s in &self.a.statements {
            let sec = section_of(s);
            match sections.last_mut() {
                Some((k, v)) if *k == sec => v.push(s),
                _ => sections.push((sec, vec![s])),
            }
        }
        html! {
            section #claims data-source="computed" aria-labelledby="cl" {
                h2 #cl { "Claims" }
                @if self.a.paper.is_none() { p.none { "No paper was given; this audit covers the Lean side only. The claim map shows the documented theorems." } }
                @else if sections.is_empty() { p.none { "No numbered statements were found in the paper." } }
                @else { p.lede-sm { "The paper's text beside its Lean counterpart, with every difference the checks found." } }
                div.map {
                    @if !sections.is_empty() {
                        nav.rail aria-label="Paper sections" {
                            ol { @for (k, _) in &sections { li { a href=(format!("#sec-{k}")) { (k) } } } }
                        }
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

    fn data_json(&self, map: &'a map::MapData) -> String {
        let a = self.a;
        let data = PanelData {
            map,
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
                    statements: self.stmt_of.get(d.src.name.as_str()).cloned().unwrap_or_default(),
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
        // Any `<` can end or reshape a script element (`</script>`, `<!--<script>`); JSON reads `\u003c` as `<`.
        serde_json::to_string(&data).expect("serializable").replace('<', r"\u003c")
    }
}

pub fn render(audit: &Audit) -> String {
    let v = View::new(audit);
    let m = v.claim_map();
    let name = audit.project.dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let page = html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="generator" content="lean-audit";
                title { (name) ": what the Lean code claims" }
                style { (PreEscaped(font_faces())) (PreEscaped(CSS)) }
            }
            body {
                a.skip href="#flags" data-source="computed" { "Skip to things to check" }
                nav.toc data-source="computed" aria-label="Report sections" {
                    ol {
                        li { a href="#claim" { "The claim" } }
                        li { a href="#definitions" { "Definitions" } }
                        li { a href="#map" { "Claim map" } }
                        li { a href="#flags" { "Things to check" } }
                        li { a href="#claims" { "Claims" } }
                    }
                    div.progress aria-hidden="true" {}
                }
                main {
                    (v.claim())
                    (v.definitions())
                    (v.map_section(&m))
                    (v.flags())
                    (v.claims())
                }
                aside #decl data-source="computed" hidden aria-label="Declaration" tabindex="-1" {
                    button.close type="button" { "Close" }
                    div.panel-body {}
                }
                div #tip role="tooltip" data-source="mathlib-docstring" hidden {}
                div #note role="tooltip" data-source="computed" hidden {}
                script #data type="application/json" { (PreEscaped(v.data_json(&m.data))) }
                script { (PreEscaped(JS)) }
            }
        }
    };
    page.into_string()
}

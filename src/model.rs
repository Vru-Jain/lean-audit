//! The audit as written to `audit.json` and read by the report.

use crate::kernel::{Binder, DeclKind};
use crate::project::ProjectInfo;
use crate::resources::StageResource;
use crate::source::SrcDecl;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Severity {
    Critical,
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FlagKind {
    NonStandardAxiom,
    OpaqueOnRoute,
    ImplementedBy,
    Extern,
    NoLeanCounterpart,
    Misquote,
    TrustedDefOutsideStatement,
    UnmatchedLeanTag,
    HeaderNameMismatch,
    DeadCode,
    OffRoutePaper,
    Duplicate,
    UnusedHypothesis,
    RouteCitedUnused,
    RouteUsedUncited,
    StandingHypothesis,
    UniverseRestricted,
    UnbuiltModule,
    ConstantMismatch,
    LargeProof,
}

impl FlagKind {
    pub fn severity(self) -> Severity {
        use FlagKind::*;
        match self {
            NonStandardAxiom | OpaqueOnRoute | ImplementedBy | Extern => Severity::Critical,
            NoLeanCounterpart | Misquote | TrustedDefOutsideStatement | UnmatchedLeanTag | HeaderNameMismatch => {
                Severity::High
            }
            DeadCode | OffRoutePaper | Duplicate | UnusedHypothesis | RouteCitedUnused | RouteUsedUncited
            | StandingHypothesis | UniverseRestricted | UnbuiltModule => Severity::Medium,
            ConstantMismatch | LargeProof => Severity::Low,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flag {
    pub severity: Severity,
    pub kind: FlagKind,
    pub decl: Option<String>,
    pub statement: Option<String>,
    /// Filled from a fixed template with Lean or paper data.
    pub detail: String,
    pub heuristic: bool,
}

impl Flag {
    pub fn new(kind: FlagKind, decl: Option<String>, statement: Option<String>, detail: String) -> Flag {
        Flag {
            severity: kind.severity(),
            kind,
            decl,
            statement,
            detail,
            heuristic: matches!(kind, FlagKind::ConstantMismatch | FlagKind::LargeProof),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Statement {
    /// e.g. "Lemma A.3"
    pub id: String,
    pub kind: String,
    pub number: String,
    pub title: Option<String>,
    pub header_lean_name: Option<String>,
    pub text: String,
    pub proof: String,
    pub page: u32,
    pub cites: Vec<String>,
    pub constants: BTreeSet<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlignRow {
    pub statement: String,
    /// The declarations that formalize the statement.
    pub lean: Vec<String>,
    /// "header", "tag-number", "docstring-quote" or "restatement"
    pub method: String,
    pub score: f64,
    /// Declarations tagged as a part of the statement or of its proof.
    #[serde(default)]
    pub parts: Vec<String>,
}

/// What a `**Paper: ...**` docstring tag claims.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TagRole {
    /// "Lemma lem:hubs.", "Lemma lem:toolkit (a).": the statement itself.
    Statement,
    /// "Theorem thm:cut, composition of cuts.": a piece of it.
    Part,
    /// "proof of Lemma lem:circuit, the names.": a step of its proof.
    Proof,
    /// "Units.", "Section sec:tower.", "the definition of ...": names no numbered statement.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaperTag {
    /// As written between `**Paper: ` and `**`.
    pub text: String,
    pub role: TagRole,
    /// (kind, label) of the statement it names, e.g. ("Lemma", "lem:hubs") or ("Display", "eq:Q").
    pub refers_to: Option<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclRecord {
    pub src: SrcDecl,
    /// `None` when the declaration is not in the export (unreachable by construction).
    pub kind: Option<DeclKind>,
    pub reachable: bool,
    pub doc_url: Option<String>,
    pub paper_tag: Option<PaperTag>,
    pub binders: Vec<Binder>,
    /// Constants outside the project that the type mentions (Mathlib, core), for doc links.
    pub type_externals: Vec<String>,
    /// Full source text, kept for the trusted surface only (what the reader must check by eye).
    pub source: Option<String>,
    pub uses: Vec<String>,
    pub used_by: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchScores {
    pub align_precision: f64,
    pub align_recall: f64,
    pub differences_caught: (u32, u32),
    pub routes_caught: (u32, u32),
    pub off_route_found: (u32, u32),
    pub uncatchable: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Audit {
    pub project: ProjectInfo,
    pub decls: Vec<DeclRecord>,
    /// File name of the paper, when one was given.
    #[serde(default)]
    pub paper: Option<String>,
    pub statements: Vec<Statement>,
    pub alignment: Vec<AlignRow>,
    pub flags: Vec<Flag>,
    pub route_edges: Vec<(String, String)>,
    pub axioms: BTreeMap<String, Vec<String>>,
    pub trusted_surface: Vec<String>,
    pub trusted_lines: u32,
    pub resources: Vec<StageResource>,
    /// Mathlib and core constants named in the trusted surface and in Paper-tagged statements.
    pub library: Vec<LibraryDoc>,
    pub bench: Option<BenchScores>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryDoc {
    pub name: String,
    pub module: String,
    pub docstring: Option<String>,
    pub doc_url: String,
}

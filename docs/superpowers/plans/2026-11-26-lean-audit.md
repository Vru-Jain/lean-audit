# lean-audit Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One Rust binary that audits a compiled Lean development against its paper, with no LLM, and writes a single-file HTML report; first target `anthropics/formal-math/vp-vnp`.

**Architecture:** `prepare` shells out to `lake` and the existing `lean4export` to build the target and write kernel exports. `analyze` reads the export (via nanoda_lib), the build's `.ilean` files, the `.lean` sources and the paper, and writes `audit.json`. `report` renders `audit.json` to one self-contained HTML file. A streaming hasher builds type-hash indexes of the project and of Mathlib for duplicate detection.

**Tech Stack:** Rust 2021 (rustc 1.97), nanoda_lib (git), clap (derive), serde / serde_json / toml, pdf-extract, strsim, unicode-normalization, regex, maud, windows-sys / libc (peak memory only).

**Spec:** `docs/superpowers/specs/2026-11-26-lean-audit-design.md`

## Global Constraints

- No LLM or generative model anywhere: no API clients, no model files, no network calls at analysis time.
- No Lean code of ours except the test fixture project in `fixtures/slop/` (test data).
- nanoda_lib: `git = "https://github.com/ammkrn/nanoda_lib"`, `rev = "0da9f98feadd3a0a2ef4b3dbcf52a298a6fef929"`. Its parser accepts export format versions >= 3.1.0 and < 3.2.0.
- lean4export: tag `v<lean version>` (e.g. `v4.33.1`); if a stable patch release has no tag, use `v<major>.<minor>.0` built with `lake +leanprover/lean4:v<lean version> build lean4export`. Release candidates never fall back. (Same rule as formal-math's `.github/scripts/comparator-check.sh`.) Tags present today: `v4.33.0`, no `v4.33.1`.
- Export format reference: `format_ndjson.md` at lean4export tag `v4.33.0`.
- vp-vnp: Lean `v4.33.1`, Mathlib `0df444a360eaa60ab8c11dca51a86af692955474`, roots and permitted axioms from its `comparator.json`.
- Standard axioms: `propext`, `Classical.choice`, `Quot.sound`. Every other axiom reached from a root is critical.
- Appendix Q is read only by `src/bench.rs` (through `answer_key.toml`). No analysis code path reads Appendix Q pages.
- Every text block in the report carries `data-source` from exactly: `paper`, `lean-source`, `lean-docstring`, `mathlib-docstring`, `computed`.
- The report is one HTML file with no external scripts, stylesheets or fonts; outbound links to Mathlib docs are allowed.
- Each stage prints wall time and peak memory.
- Builds and tests on Windows; nothing Windows-only outside `#[cfg(windows)]`.
- Paths: repo `C:\Users\vrush\Projects\lean-audit`; vp-vnp checkout `C:\Users\vrush\Projects\formal-math` (sparse, `vp-vnp/` only), never inside the repo; tool cache `%LOCALAPPDATA%\lean-audit\` (`dirs::data_local_dir()`).
- Commits: `type: summary` plus a why body, explicit `git add <files>`, no AI attribution.

## Review Focus

1. Auxiliary and internal names (`_proof_1`, `match_1`, `_cstage`, `_unsafe_rec`) appear in `.ilean` or the export but not both; they must not be reported as dead code. Pinned in Task 6.
2. Private declarations are `_private.<Module>.0.<Name>` in the kernel but plain in source; they must resolve to one declaration. Pinned in Tasks 4 and 6.
3. PDF text artefacts (line-break hyphenation `Corol-\nlary`, ligatures, math italic `𝑚`, the running head `VP ̸= VNP 67`) must not create misquote flags or pollute statements. Pinned in Tasks 7 and 8.
4. Windows paths with spaces or `&` (the user has `C:\Users\vrush\Projects\Sana & Co`) and command lines over 32k characters must not break `prepare`. Pinned in Task 9.
5. A theorem whose value is not a lambda chain (eta-reduced, `Nat.add_comm`) must give "unknown", never a false unused-hypothesis flag. Pinned in Task 2.

---

### Task 1: Lean toolchain and the slop fixture

**Files:**
- Create: `fixtures/slop/lakefile.toml`, `fixtures/slop/lean-toolchain`, `fixtures/slop/Slop.lean`, `fixtures/slop/comparator.json`, `fixtures/slop/paper.txt`
- Create (generated, committed): `tests/fixtures/slop/export.ndjson`, `tests/fixtures/slop/Slop.ilean`
- Create: `docs/notes/toolchain.md`

**Interfaces:**
- Produces: the fixture export, `.ilean` and paper text that Tasks 2-8 test against; `docs/notes/toolchain.md` recording the exact commands, the observed `.ilean` JSON shape, and the export's `meta.format.version`.

- [ ] **Step 1:** Ask the user before installing elan (official installer from `github.com/leanprover/elan`). Install it, then confirm `elan --version` and `lake --version` run.
- [ ] **Step 2:** Write the fixture. `lean-toolchain` = `leanprover/lean4:v4.33.1`. `lakefile.toml`: `name = "slop"`, `defaultTargets = ["Slop"]`, one `[[lean_lib]] name = "Slop"`, no requires. `comparator.json`: `{"challenge_module": "Slop", "solution_module": "Slop", "theorem_names": ["Slop.thm_main"], "permitted_axioms": ["propext", "Quot.sound", "Classical.choice"]}`. `Slop.lean` exactly:

```lean
/-! # Slop fixture: one planted defect per check. -/
namespace Slop

axiom extraAxiom : 1 = 1

def StandingHyp : Prop := ∀ n : Nat, n + 0 = n

/-- **Paper: Lemma lem:base.** "Every natural number equals itself." -/
theorem lem_base (n : Nat) : n = n := rfl

/-- **Paper: Lemma lem:bound.** "The bound holds with constant 16." -/
theorem lem_bound : 14 ≤ 14 := Nat.le_refl 14

/-- **Paper: Lemma lem:quote.** "This sentence is not in the paper at all." -/
theorem lem_quote (n : Nat) : n + 0 = n := Nat.add_zero n

/-- **Paper: Proposition prop:standing.** "Under the standing hypothesis, zero is neutral." -/
theorem prop_standing (h : StandingHyp) (n : Nat) : n + 0 = n := h n

theorem unusedHyp (n : Nat) (h : 5 < n) : n = n := rfl

theorem my_add_comm (a b : Nat) : a + b = b + a := Nat.add_comm a b

theorem usesAxiom : 1 = 1 := extraAxiom

theorem usesNative : 10 < 20 := by native_decide

theorem usesSorry : 2 + 2 = 4 := sorry

theorem etaProof : ∀ a b : Nat, a + b = b + a := Nat.add_comm

theorem deadLemma (n : Nat) : n * 1 = n := Nat.mul_one n

private theorem privateHelper (n : Nat) : n = n := rfl

def matchy : Nat → Nat
  | 0 => 1
  | n + 1 => n

/-- **Paper: Theorem thm:main.** "The main result holds." -/
theorem thm_main : (∀ n : Nat, n = n) ∧ 14 ≤ 14 ∧ (∀ n : Nat, n + 0 = n) ∧ 7 = 7 ∧
    (∀ a b : Nat, a + b = b + a) ∧ 1 = 1 ∧ 10 < 20 ∧ 2 + 2 = 4 ∧ (∀ a b : Nat, a + b = b + a) ∧
    matchy 0 = 1 :=
  ⟨fun n => (lem_base n).trans (privateHelper n), lem_bound, prop_standing (fun n => Nat.add_zero n),
    unusedHyp 7 (by decide), my_add_comm, usesAxiom, usesNative, usesSorry, etaProof, rfl⟩

end Slop
```

`paper.txt` exactly (the form-feed `\f` separates pages; page 2's first line is a running head):

```
1. Section A
Lemma A.1 (base; lem_base). Every natural number equals itself.
Proof. Trivial.
Lemma A.2. The bound holds with constant 16.
Proof. By Lemma A.1.
Lemma A.3. Zero is neutral for addi-
tion.
Proof. By Lemma A.1.
\f
SLOP PAPER 2
Proposition A.4. Under the standing hypothesis, zero is neutral.
Proof. By Lemma A.3 and Lemma A.2.
Theorem A.5 (main result; thm_main). The main result holds.
Proof. By Lemma A.1, Lemma A.2 and Proposition A.4.
Lemma A.6. A statement with no Lean counterpart.
Proof. Omitted.
Appendix Q. The Lean development
Lemma Q.1. This must not be parsed.
```

- [ ] **Step 3:** `cd fixtures/slop && lake build`. Expected: builds, with a `sorry` warning for `usesSorry` only.
- [ ] **Step 4:** Build lean4export per Global Constraints into `%LOCALAPPDATA%\lean-audit\tools\lean4export-v4.33.0`. Export: `lake env <lean4export> Slop -- Slop.thm_main Slop.lem_quote Slop.deadLemma Nat.add_comm > tests/fixtures/slop/export.ndjson`. Copy `.lake/build/lib/lean/Slop.ilean` to `tests/fixtures/slop/`.
- [ ] **Step 5:** Verify: the first line's `meta.format.version` starts with `3.1.`; the export is under 2 MB; it contains declarations `Slop.thm_main`, `Slop.deadLemma`, `Nat.add_comm`, `Slop.extraAxiom`, `sorryAx`, `Lean.ofReduceBool`. Record the `.ilean` JSON shape (keys, how declaration ranges and private names appear) in `docs/notes/toolchain.md`.
- [ ] **Step 6: Commit** `fixtures/slop/*`, `tests/fixtures/slop/*`, `docs/notes/toolchain.md`: `test: add planted-slop Lean fixture and its export`.

### Task 2: Crate scaffold and kernel adapter

**Files:**
- Create: `Cargo.toml`, `src/main.rs`, `src/lib.rs`, `src/kernel.rs`, `src/resources.rs`
- Test: `tests/kernel.rs`

**Interfaces:**
- Produces (`src/kernel.rs`):
  - `pub enum DeclKind { Axiom, Quot, Theorem, Definition, Opaque, Inductive, Constructor, Recursor }`
  - `pub enum Use { Used, Unused, Unknown }`
  - `pub struct Binder { pub name: String, pub used: Use, pub is_prop: Option<bool> }`
  - `pub struct KDecl { pub name: String, pub kind: DeclKind, pub uparams: usize, pub type_consts: BTreeSet<String>, pub value_consts: BTreeSet<String>, pub type_nat_lits: BTreeSet<u64>, pub value_size: u64, pub binders: Vec<Binder>, pub is_partial: bool }`
  - `pub fn load_export(path: &Path) -> Result<Vec<KDecl>>`
- Produces (`src/resources.rs`): `pub fn peak_rss_bytes() -> Option<u64>`; `pub struct StageResource { pub stage: String, pub wall_ms: u64, pub peak_rss_bytes: Option<u64> }` (serde).

- [ ] **Step 1: Write failing tests** in `tests/kernel.rs` against `tests/fixtures/slop/export.ndjson`:
  - `kinds`: `Slop.extraAxiom` is `Axiom`; `Slop.thm_main` is `Theorem`; `Slop.StandingHyp` is `Definition`.
  - `deps`: `Slop.thm_main.value_consts` contains `Slop.lem_base`, `Slop.usesAxiom`, `Slop.my_add_comm`; `Slop.usesAxiom.value_consts` contains `Slop.extraAxiom`.
  - `unused_hypothesis`: `Slop.unusedHyp.binders` = `[n: Used, h: Unused]` with `h.is_prop == Some(true)`.
  - `eta_is_unknown`: every binder of `Slop.etaProof` is `Use::Unknown`.
  - `nat_lits`: `Slop.lem_bound.type_nat_lits` contains `14`.
  - `size`: `Slop.thm_main.value_size > Slop.lem_base.value_size`.
- [ ] **Step 2:** `cargo test --test kernel` fails (missing module).
- [ ] **Step 3:** Implement. Load with nanoda `Config` (`export_file_path`, `unsafe_permit_all_axioms: true`, `unpermitted_axiom_hard_error: false`, `nat_extension: true`, `string_extension: true`) and `Config::to_export_file()`. Read terms only inside `ExportFile::with_ctx` (`read_expr`, `read_name`) and copy everything out into owned `KDecl`s, so nothing else depends on nanoda's lifetimes. Binders: walk the type's leading Pi binders and the value's leading lambdas in step; a binder is `Unused` when its de Bruijn variable has no occurrence in the remaining body; when the value runs out of lambdas first, the remaining binders are `Unknown`. `is_prop`: infer the binder type's sort with nanoda's `TypeChecker` under the telescope; `None` if that fails. `value_size`: node count of the value DAG, counting shared nodes once. `is_partial`: read from the export's `safety` field if nanoda exposes it, else from a `_unsafe_rec` sibling name. `peak_rss_bytes`: `GetProcessMemoryInfo().PeakWorkingSetSize` on Windows, `getrusage(RUSAGE_SELF).ru_maxrss` elsewhere.
- [ ] **Step 4:** `cargo test --test kernel` passes.
- [ ] **Step 5: Commit** `Cargo.toml Cargo.lock src/ tests/kernel.rs`: `feat: read Lean kernel exports through nanoda`.

### Task 3: Streaming type-hash index

**Files:**
- Create: `src/hashidx.rs`
- Test: `tests/hashidx.rs`

**Interfaces:**
- Produces: `pub fn index_theorem_types(path: &Path) -> Result<HashMap<String, u64>>` (theorem name to type hash); `pub fn write_index(map: &HashMap<String, u64>, path: &Path) -> Result<()>`; `pub fn read_index(path: &Path) -> Result<HashMap<String, u64>>` (one `name\thash` line each).

- [ ] **Step 1: Write failing tests:** `dup_matches`: hash of `Slop.my_add_comm` == hash of `Nat.add_comm`; `distinct_differs`: `Slop.lem_base` != `Slop.deadLemma`; `binder_names_ignored`: `Slop.etaProof` == `Nat.add_comm`; `roundtrip`: `read_index(write_index(m)) == m`.
- [ ] **Step 2:** `cargo test --test hashidx` fails.
- [ ] **Step 3:** Implement a line-by-line NDJSON reader (serde_json per line, no nanoda, nothing retained except one `u64` per name, level and expression index). Hash from name *strings*, level structure, expression structure and literal values; exclude binder names and binder info. `shortcut: level params hash by name, so duplicates differing only in universe names are missed; upgrade by normalizing params by position per declaration if the vp-vnp run shows such misses.`
- [ ] **Step 4:** `cargo test --test hashidx` passes.
- [ ] **Step 5: Commit** `src/hashidx.rs tests/hashidx.rs src/lib.rs`: `feat: stream exports into a theorem type-hash index`.

### Task 4: Project metadata, .ilean and source reader

**Files:**
- Create: `src/project.rs`, `src/ilean.rs`, `src/source.rs`
- Test: `tests/source.rs`

**Interfaces:**
- Produces:
  - `pub struct ProjectInfo { pub dir: PathBuf, pub toolchain: String, pub libs: Vec<String>, pub challenge_module: String, pub solution_module: String, pub roots: Vec<String>, pub permitted_axioms: Vec<String> }`; `pub fn load_project(dir: &Path) -> Result<ProjectInfo>` (reads `lean-toolchain`, `lakefile.toml` `[[lean_lib]] name`s, `comparator.json`).
  - `pub struct SrcDecl { pub name: String, pub module: String, pub file: PathBuf, pub lines: (u32, u32), pub docstring: Option<String>, pub attributes: Vec<String>, pub signature: String }`
  - `pub fn read_project_decls(p: &ProjectInfo) -> Result<Vec<SrcDecl>>` (all `.ilean` under `.lake/build/lib/lean/` for the project's libs).
  - `pub fn module_header(p: &ProjectInfo, module: &str) -> Result<Option<String>>`; `pub fn project_imports(p: &ProjectInfo, module: &str) -> Result<Vec<String>>`.
  - `pub fn normalize_decl_name(kernel_name: &str) -> String` (strips `_private.<Module>.0.`).
  - `pub fn read_library_decls(package_dir: &Path, names: &BTreeSet<String>) -> Result<Vec<SrcDecl>>` (same reader over a dependency package such as `.lake/packages/mathlib`, limited to `names`); `pub fn mathlib_doc_url(module: &str, name: &str) -> String` = `https://leanprover-community.github.io/mathlib4_docs/<module with . as />.html#<name>`.

- [ ] **Step 1: Write failing tests** on `fixtures/slop` (with `tests/fixtures/slop/Slop.ilean` copied into the expected build path by the test setup): `load_project` gives roots `["Slop.thm_main"]`, libs `["Slop"]`; `Slop.lem_bound` docstring starts with `**Paper: Lemma lem:bound.**`; `Slop.lem_bound` signature is `theorem lem_bound : 14 ≤ 14`; `Slop.privateHelper` is found under its plain name; `normalize_decl_name("_private.Slop.0.Slop.privateHelper") == "Slop.privateHelper"`; `module_header("Slop")` contains `Slop fixture`.
- [ ] **Step 2:** `cargo test --test source` fails.
- [ ] **Step 3:** Implement from the `.ilean` shape recorded in `docs/notes/toolchain.md`. Docstring = the `/-- ... -/` block immediately before the declaration start (skipping attributes and modifiers); signature = source text from the keyword to the top-level `:=` or `where`; attributes = the `@[...]` contents before it. If `.ilean` lacks ranges, use the spec's shortcut (keyword scan with namespace tracking) and keep the `shortcut:` comment.
- [ ] **Step 4:** `cargo test --test source` passes.
- [ ] **Step 5: Commit**: `feat: read project metadata, ilean positions and source text`.

### Task 5: Shared audit model

**Files:**
- Create: `src/model.rs`
- Test: `tests/model.rs`

**Interfaces:**
- Consumes: `DeclKind`, `Binder`, `StageResource` (Task 2); `SrcDecl`, `ProjectInfo` (Task 4).
- Produces (all `Serialize + Deserialize`):
  - `pub enum Severity { Critical, High, Medium, Low }` (ordered, Critical first)
  - `pub enum FlagKind { NonStandardAxiom, OpaqueOnRoute, PartialOnRoute, ImplementedBy, Extern, NoLeanCounterpart, Misquote, TrustedDefOutsideStatement, DeadCode, OffRoutePaper, Duplicate, UnusedHypothesis, RouteCitedUnused, RouteUsedUncited, StandingHypothesis, UniverseRestricted, ConstantMismatch, LargeProof, UnmatchedLeanTag, HeaderNameMismatch }`
  - `pub struct Flag { pub severity: Severity, pub kind: FlagKind, pub decl: Option<String>, pub statement: Option<String>, pub detail: String, pub heuristic: bool }`
  - `pub struct Statement { pub id: String /* "Lemma A.3" */, pub kind: String, pub number: String, pub title: Option<String>, pub header_lean_name: Option<String>, pub text: String, pub proof: String, pub page: u32, pub cites: Vec<String>, pub constants: BTreeSet<u64> }`
  - `pub struct AlignRow { pub statement: String, pub lean: Vec<String>, pub method: String /* "header" | "docstring-quote" */, pub score: f64 }`
  - `pub struct DeclRecord { pub src: SrcDecl, pub kind: Option<DeclKind> /* None: not in the export */, pub reachable: bool, pub doc_url: Option<String>, pub paper_tag: Option<(String, String)> /* (kind, label) */, pub binders: Vec<Binder>, pub uses: Vec<String>, pub used_by: Vec<String> }`
  - `pub struct Audit { pub project: ProjectInfo, pub decls: Vec<DeclRecord>, pub statements: Vec<Statement>, pub alignment: Vec<AlignRow>, pub flags: Vec<Flag>, pub route_edges: Vec<(String, String)>, pub axioms: BTreeMap<String, Vec<String>>, pub trusted_surface: Vec<String>, pub trusted_lines: u32, pub resources: Vec<StageResource>, pub bench: Option<BenchScores> }`
  - `pub struct BenchScores { pub align_precision: f64, pub align_recall: f64, pub differences_caught: (u32, u32), pub routes_caught: (u32, u32), pub off_route_found: (u32, u32), pub uncatchable: Vec<String> }`
  - `impl Flag { pub fn new(kind: FlagKind, decl: Option<String>, statement: Option<String>, detail: String) -> Flag }` assigns severity from the table in the spec (Design, stage 4), with `TrustedDefOutsideStatement` High, `UnmatchedLeanTag` and `HeaderNameMismatch` High, `ConstantMismatch` and `LargeProof` Low with `heuristic: true`.

- [ ] **Step 1: Write failing tests:** severity for each `FlagKind` matches the spec table; `Audit` round-trips through `serde_json`.
- [ ] **Step 2:** `cargo test --test model` fails. **Step 3:** implement. **Step 4:** passes.
- [ ] **Step 5: Commit**: `feat: add the audit data model`.

### Task 6: Graph analysis and Lean-side flags

**Files:**
- Create: `src/graph.rs`
- Test: `tests/graph.rs`

**Interfaces:**
- Consumes: `KDecl` (Task 2), `SrcDecl`, `ProjectInfo` (Task 4), the index maps (Task 3), `Flag` (Task 5).
- Produces: `pub struct LeanAnalysis { pub records: Vec<DeclRecord>, pub route_edges: Vec<(String, String)>, pub axioms: BTreeMap<String, Vec<String>>, pub trusted_surface: Vec<String>, pub trusted_lines: u32, pub flags: Vec<Flag> }`; `pub fn analyze_lean(p: &ProjectInfo, k: &[KDecl], s: &[SrcDecl], project_idx: &HashMap<String, u64>, library_idx: Option<&HashMap<String, u64>>, paper_namespace: &str) -> LeanAnalysis`.

- [ ] **Step 1: Write failing tests** on the fixture:
  - axioms of `Slop.thm_main` include `Slop.extraAxiom`, `sorryAx`, `Lean.ofReduceBool`, each with a `NonStandardAxiom` flag;
  - `Slop.deadLemma` has `DeadCode`; `Slop.lem_quote` has `OffRoutePaper`, not `DeadCode`;
  - no `DeadCode` flag for `Slop.privateHelper`, `Slop.matchy` or any name with an internal component (Review Focus 1, 2);
  - `Slop.unusedHyp` has `UnusedHypothesis` naming `h`; `Slop.etaProof` has none (Review Focus 5);
  - `Slop.prop_standing` has `StandingHypothesis` naming `Slop.StandingHyp`, detail lists `Slop.thm_main` as a supplier;
  - `Slop.my_add_comm` has `Duplicate` naming `Nat.add_comm` when the library index is the fixture export's own index;
  - route edges include `(Slop.thm_main, Slop.lem_bound)` and `(Slop.thm_main, Slop.prop_standing)`;
  - trusted surface of the fixture is exactly `["Slop.matchy"]`, with no `TrustedDefOutsideStatement` flag (it lives in the challenge module).
- [ ] **Step 2:** `cargo test --test graph` fails.
- [ ] **Step 3:** Implement. Project declarations are those whose `.ilean` module is in `p.libs`; join kernel and source records by `normalize_decl_name`; drop names with internal components (any component starting with `_`, or `match_`, `proof_`, `eq_`, `_cstage` suffixes) on both sides before comparing. A project declaration in `.ilean` with no kernel record is unreachable by construction, because the export holds the roots' closure plus the Paper-tagged names; it gets `kind: None`. Reachability over type and value edges from `p.roots`. Paper-tagged = docstring tag `**Paper: <Kind> <label>.**` or name prefix `paper_namespace`. Contracted route graph: from each tagged node, walk dependencies, stopping at tagged nodes, which become edges. Trusted surface: project definitions reachable from the roots' types through type edges and definition values; `TrustedDefOutsideStatement` for those outside `p.challenge_module` and its project imports. Axioms per root: every `Axiom` reachable. `OpaqueOnRoute`, `PartialOnRoute` from kinds; `ImplementedBy`, `Extern` from source attributes. Duplicates: same type hash, theorems only, different name. `UniverseRestricted`: tagged reachable theorems with `uparams == 0` when a root has `uparams > 0`, emitted as one grouped flag listing all of them. `LargeProof`: `value_size` above the 99th percentile of project theorems. Standing-hypothesis suppliers: the reachable declarations whose value uses the theorem.
- [ ] **Step 4:** `cargo test --test graph` passes.
- [ ] **Step 5: Commit**: `feat: dependency graph, reachability and Lean-side flags`.

### Task 7: Paper reader

**Files:**
- Create: `src/paper.rs`
- Test: `tests/paper.rs`

**Interfaces:**
- Produces: `pub fn read_pages(pdf: Option<&Path>, text: Option<&Path>) -> Result<Vec<String>>` (pages split on form feed for text input); `pub fn parse_statements(pages: &[String], answer_key_appendix: &str) -> Vec<Statement>`; `pub fn normalize_text(s: &str) -> String`.

- [ ] **Step 1: Write failing tests** on `fixtures/slop/paper.txt`: six statements A.1 to A.6, none from Appendix Q; `Lemma A.1` has `header_lean_name == Some("lem_base")`; `Lemma A.3` text is `Zero is neutral for addition.` (hyphenation joined); `Proposition A.4` text does not contain `SLOP PAPER 2` (running head stripped, Review Focus 3); `Proposition A.4` cites `["Lemma A.3", "Lemma A.2"]`; `Lemma A.2` constants = `{16}` (no `2` from its own number); `normalize_text("Corol-\nlary 𝑚 ﬁ") == "corollary m fi"`. Also an `#[ignore]` test `vpvnp_pdf` on `C:\Users\vrush\Projects\formal-math\vp-vnp\paper.pdf` asserting at least 72 statements before Appendix Q (pypdf's baseline with the same header rule) and that `Theorem 1.1` has `header_lean_name == Some("thm_allfields")`.
- [ ] **Step 2:** `cargo test --test paper` fails.
- [ ] **Step 3:** Implement. Header rule: line start, `(Definition|Lemma|Proposition|Theorem|Corollary|Remark) ([A-Z]\.\d+|\d+\.\d+)( \((title)(; (lean_name))?\))?\.`; also displays `(X.n)`. Stop at the line starting `Appendix <answer_key_appendix>.`. Running heads: a page's first line when it matches an all-caps-or-number pattern repeated on two or more pages. `normalize_text`: join `-\n` breaks, NFKC, lowercase, collapse whitespace. Constants: integers in the statement text excluding its own number and citation numbers. PDF input via pdf-extract page by page; if the crate cannot split pages, split on its form feeds.
- [ ] **Step 4:** `cargo test --test paper` passes; run the ignored test once and record the count in `docs/notes/toolchain.md`.
- [ ] **Step 5: Commit**: `feat: parse numbered statements, citations and constants from the paper`.

### Task 8: Alignment and paper-side checks

**Files:**
- Create: `src/align.rs`
- Test: `tests/align.rs`

**Interfaces:**
- Consumes: `Statement` (Task 7), `DeclRecord`, `route_edges` (Task 6), `KDecl.type_nat_lits` (Task 2).
- Produces: `pub fn align(statements: &[Statement], records: &[DeclRecord]) -> (Vec<AlignRow>, Vec<Flag>)`; `pub fn paper_checks(statements: &[Statement], rows: &[AlignRow], records: &[DeclRecord], route_edges: &[(String, String)], nat_lits: &HashMap<String, BTreeSet<u64>>) -> Vec<Flag>`.

- [ ] **Step 1: Write failing tests** on the fixture:
  - A.1 maps to `Slop.lem_base` by `header`; A.2 to `Slop.lem_bound`, A.4 to `Slop.prop_standing`, A.5 to `Slop.thm_main` by `docstring-quote`;
  - A.3 and A.6 get `NoLeanCounterpart`; `Slop.lem_quote` gets `Misquote` and `UnmatchedLeanTag`;
  - A.2 gets `ConstantMismatch` (paper 16, Lean 14), heuristic;
  - A.4 gets `RouteCitedUnused` for `Lemma A.3` and `Lemma A.2`; A.5 gets no route flag;
  - a docstring quote containing `𝑚` and `Corol-\nlary` matches paper text written `m` and `Corollary` (Review Focus 3).
- [ ] **Step 2:** `cargo test --test align` fails.
- [ ] **Step 3:** Implement. Header names first (`header_lean_name`, prefixed by namespace on lookup; `HeaderNameMismatch` when a docstring tag points elsewhere). Then each tagged docstring's quoted text against every statement text with `normalize_text` and `strsim::normalized_levenshtein` on the shorter length; best match >= 0.85 with agreeing kind (`def`→Definition, `lem`→Lemma, `prop`→Proposition, `thm`→Theorem, `cor`→Corollary). `Misquote` when the best score < 0.85. Constant check: paper constants absent from the Lean type's literals and those of the project definitions it mentions. Route check: map cited statements and tagged dependencies through the alignment and compare both ways.
- [ ] **Step 4:** `cargo test --test align` passes.
- [ ] **Step 5: Commit**: `feat: align paper statements to Lean and check quotes, constants and routes`.

### Task 9: CLI, prepare and analyze

**Files:**
- Create: `src/prepare.rs`, `src/cli.rs`
- Modify: `src/main.rs`
- Test: `tests/prepare.rs`, `tests/cli.rs`

**Interfaces:**
- Produces: `pub fn lean4export_tags(toolchain: &str) -> Vec<String>`; `pub fn export_command(lean4export: &Path, modules: &[String], names: &[String]) -> Result<Command>` (errors over 30 000 characters); `pub fn prepare(p: &ProjectInfo, mathlib_index: bool) -> Result<PrepareOut>` with `PrepareOut { project_export: PathBuf, project_index: PathBuf, library_index: Option<PathBuf> }`; `pub struct AnalyzeArgs { pub dir: PathBuf, pub export: Option<PathBuf>, pub paper_pdf: Option<PathBuf>, pub paper_text: Option<PathBuf>, pub library_index: Option<PathBuf>, pub answer_key: Option<PathBuf>, pub recheck: bool }`; `pub fn analyze(a: &AnalyzeArgs) -> Result<Audit>` writing `.lake/lean-audit/audit.json`. `export` defaults to prepare's output; the project index is computed from the export with Task 3's function. `recheck` runs nanoda's `ExportFile::check_all_declars()` and fails the run on any error. Mathlib docstrings and `doc_url`s come from `read_library_decls` over `.lake/packages/mathlib` for the external constants named in the trusted surface and in Paper-tagged types.
- CLI: `lean-audit prepare <dir> [--mathlib-index]`, `lean-audit analyze <dir> (--paper <pdf> | --paper-text <txt>) [--export <ndjson>] [--library-index <idx>] [--answer-key <toml>] [--recheck]`, `lean-audit report <audit.json> -o <html>`, `lean-audit run <dir> ...` (all three).

- [ ] **Step 1: Write failing tests:** `lean4export_tags("leanprover/lean4:v4.33.1") == ["v4.33.1", "v4.33.0"]`; `lean4export_tags("leanprover/lean4:v4.34.0-rc1") == ["v4.34.0-rc1"]`; `export_command` keeps a path with spaces and `&` as one argument (Review Focus 4); `export_command` errors on 2 000 names of 20 characters; `tests/cli.rs` runs `analyze` on `fixtures/slop` with `--paper-text fixtures/slop/paper.txt` and `--export tests/fixtures/slop/export.ndjson`, and asserts `audit.json` has at least one `Critical` flag and a `resources` entry per stage.
- [ ] **Step 2:** tests fail. **Step 3:** implement; `prepare` runs `elan --version` (missing: print the elan install URL and exit non-zero, never install), `lake exe cache get`, `lake build`, builds lean4export by the tag rule into the tool cache, exports `solution_module` and every lib with names = roots plus all Paper-tagged names, writes the project index, and with `--mathlib-index` exports `Mathlib` once per Mathlib rev into `%LOCALAPPDATA%\lean-audit\mathlib-<rev>.ndjson` and indexes it (skipped when the index exists). Each stage records a `StageResource`. **Step 4:** tests pass.
- [ ] **Step 5: Commit**: `feat: prepare and analyze subcommands`.

### Task 10: vp-vnp run and the Appendix Q benchmark

**Files:**
- Create: `src/bench.rs`, `tests/fixtures/vpvnp/answer_key.toml`
- Test: `tests/bench.rs`

**Interfaces:**
- Produces: `pub fn score(audit: &Audit, key: &Path) -> Result<BenchScores>`. Answer key format: `[[table3]] statement, lean = [..]`; `[[difference]] id, text, statements = [..], catchable, check` with `check` one of `constant | standing_hypothesis | universe | route | no_counterpart | dead_code | none`; `[[route]] id, text, statements = [..]`; top-level `off_route = [..]`.

- [ ] **Step 1:** Sparse-clone `anthropics/formal-math` to `C:\Users\vrush\Projects\formal-math` with only `vp-vnp/`; run `lean-audit prepare` there with `--mathlib-index`; record wall times and peak memory in `docs/notes/toolchain.md`. Confirm `lake exe cache get` delivered Mathlib's `.ilean` files (needed for Mathlib docstrings and doc links); if it did not, drop Mathlib docstrings to the doc link alone and note it in the README.
- [ ] **Step 2:** Transcribe Appendix Q (pp. 66-70 of `paper.pdf`) into `answer_key.toml`: every Table 3 row, every bullet of "Differences between the text and the Lean development" split into single claims, every "Routes of proof" bullet, and `off_route = ["Theorem L.2", "Corollary L.3", "Proposition E.5", "Theorem E.6"]`. Mark `catchable` only where a check in this plan targets that kind of difference.
- [ ] **Step 3: Write failing tests:** a unit test scoring a hand-made `Audit` against a three-row key gives exact expected precision and recall; `#[ignore]` test `vpvnp_end_to_end`: no `Critical` flags (Appendix Q states standard axioms only and no `native_decide`), all four `off_route` statements carry `OffRoutePaper`, trusted surface is entirely in module `Statement`, and `bench` is populated.
- [ ] **Step 4:** Implement `score` (Lean names in Table 3 get the `Paper.` prefix). Run the unit tests and the ignored test; investigate any failure before adjusting thresholds.
- [ ] **Step 5: Commit**: `feat: score audits against the vp-vnp Appendix Q answer key`.

### Task 11: Report visual direction (user gate)

**Files:**
- Create: `docs/notes/report-direction.md`

- [ ] **Step 1:** Read `~/.claude/rules/frontend-design.md` in full.
- [ ] **Step 2:** Write the visual direction for the five views (type, colour, how machine facts and quoted text differ visually, flag severity treatment, copy budget) using the real vp-vnp `audit.json` from Task 10 as the content.
- [ ] **Step 3:** Stop and get the user's yes on the direction. Do not start Task 12 without it.
- [ ] **Step 4: Commit**: `docs: add report visual direction`.

### Task 12: HTML report

**Files:**
- Create: `src/report/mod.rs`, `src/report/style.css`, `src/report/app.js`
- Test: `tests/report.rs`

**Interfaces:**
- Consumes: `Audit` (Task 5), the approved direction (Task 11).
- Produces: `pub fn render(audit: &Audit) -> String` (maud; CSS and JS inlined with `include_str!`, `audit.json` embedded in a `<script type="application/json">`).

- [ ] **Step 1: Write failing tests** on the fixture audit: output contains the five views (`id="verdict"`, `flags`, `paper-map`, `route`, `decl`); every element with text content inside those views carries `data-source` with a value from the Global Constraints list; no `<script src=`, no `<link rel="stylesheet"`, no `@import`, no `url(http`; Critical flags render before High.
- [ ] **Step 2:** fails. **Step 3:** implement to the approved direction. **Step 4:** passes.
- [ ] **Step 5:** Render the vp-vnp report; screenshot it at 390 px and 1440 px wide in the built-in browser; fix what is off.
- [ ] **Step 6: Commit**: `feat: render the audit as a single-file HTML report`.

### Task 13: README, licence and final verification

**Files:**
- Create: `README.md`, `LICENSE` (Apache-2.0)

- [ ] **Step 1:** README: what it does, what it cannot judge (semantic equivalence), install, the three subcommands, the vp-vnp benchmark scores from Task 10.
- [ ] **Step 2:** `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, `cargo test -- --ignored`; all pass.
- [ ] **Step 3:** `cargo build --release`; run `lean-audit run` on vp-vnp from a clean `.lake/lean-audit`; confirm the report opens and the verdict view shows scores and resources.
- [ ] **Step 4: Commit**: `docs: add README and licence`.

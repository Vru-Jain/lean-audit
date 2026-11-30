# lean-audit: design

Date: 2026-11-26. Status: draft for approval. Revision 3: Rust, no LLM.

## Intent

AI models now produce Lean proofs of open problems that compile but that no human has read. Two
examples from this month: the Riemann Hypothesis proof (about 17M lines) and VP ≠ VNP (Anthropic,
`anthropics/formal-math/vp-vnp`, 324 Lean files, about 3.4 MB). The VP ≠ VNP README states that no
human mathematician has checked the proof, and the paper's Appendix Q says the statement file was
judged only by AI readers.

lean-audit is for working mathematicians who need to understand such a proof and find its slop
without reading every line. It reads the compiled Lean development together with the paper and
produces one audit report. The report leads with what an expert must check by eye, then ranked
flags, then a map from every numbered statement of the paper to the Lean, side by side.

Why: "it compiles" guarantees the proof of the Lean statement. It does not guarantee that the
statement says what the paper claims, that the paper's argument is the one the Lean follows, or
that the 73k lines are not padded with dead or duplicated code. Experts need those answers fast,
at a depth they can trust.

## No LLM: what that means

Every output of the tool is derived mechanically from the kernel export of the Lean development,
Lean's build metadata and source, and the paper's text. No model, no API, no per-run cost, and the
same output on every run.

What is lost: no program can read the paper's mathematics and decide whether a Lean statement is
weaker than the printed one. That judgment stays with the expert. The tool's job for it is to make
the judgment fast: the paper statement and the Lean statement side by side, every project
definition unfolded inline, every hypothesis listed, and every mechanical warning sign attached.

## Rust: what that means

lean-audit is one Rust binary. A reader of the report needs nothing but a browser. An auditor
needs the binary plus, once per target, a Lean toolchain to build the target and export it: the
compiled declarations exist only after Lean has elaborated the project, and no tool can skip that
step. `lean-audit prepare` runs it.

The Rust Lean checker nanoda (`ammkrn/nanoda_lib`, Apache-2.0) is reused for what it already does:
parsing the lean4export format into kernel terms, its term types, and its pretty printer. Checking
proofs is not this tool's job (Comparator already ran nanoda on vp-vnp), so nanoda's type checker
is exposed only as an optional `--recheck`.

Where Rust's speed matters: the analysis itself, and memory at RH scale (a multi-gigabyte export).
Where it doesn't: on vp-vnp the slow step is Lean building and exporting the project, which Rust
cannot speed up.

## Goals

1. Show the trusted surface: the statement file and every definition it depends on outside
   Mathlib, i.e. the only Lean an expert must read by eye.
2. Find trust gaps: axioms beyond `propext`, `Classical.choice`, `Quot.sound` (this covers
   `sorryAx` and `Lean.ofReduceBool`, the axiom behind `native_decide`); opaque and partial
   definitions on the route; `implemented_by` / `extern` attributes in the source.
3. Map every numbered statement of the paper to its Lean theorem(s), and list numbered statements
   with no Lean counterpart and Paper-tagged Lean theorems with no paper statement.
4. Compare routes: which numbered statements each printed proof cites versus which Paper-level
   theorems the Lean proof actually uses.
5. Find slop: declarations unreachable from the main theorems, exact duplicates (within the project
   and against Mathlib), unused hypotheses, docstrings that misquote the paper, constants that differ
   between paper and Lean, assumptions carried as standing hypotheses, and very large proof terms.
6. Present each statement readably: the paper's own text, the Lean docstring, and the Lean
   statement as written in the source plus a numbered hypothesis list, with Mathlib constants linked
   to their documentation.
7. Measure the tool's own accuracy against the paper's Appendix Q (see Evaluation).
8. Run on an ordinary laptop: the tool prints its peak memory, and every pass over Mathlib-sized
   data streams instead of loading the whole environment.

## Non-goals

- Any LLM or other generative model, at build time or run time.
- Judging semantic equivalence of paper and Lean statements (see above).
- Re-verifying correctness by default (Comparator and nanoda already did; `--recheck` is optional).
- Any Lean code of our own. Lean is used only through `lake` and the existing `lean4export`.
- An editor plugin or live Lean session (approach B, rejected).
- The RH repository in v1. The design must not preclude it, but v1 is built and tested on vp-vnp.
- Shortening or repairing the proof.
- A hosted service. v1 is a command-line tool that writes a static HTML file.

## Anti-goals (failure even if it technically works)

- **Prose the tool cannot back.** Every sentence in the report is either quoted (paper, Lean
  docstring, Lean source, Mathlib docstring) and labelled with its source, or filled from a fixed
  template with Lean data. Heuristic warnings say they are heuristics.
- **Flag flood.** Hundreds of low-value flags waste the time the tool exists to save. Flags are
  ranked by severity, grouped, and capped per group on the first screen. Noisy heuristics (constant
  comparison) sit at low severity until tuned.
- **A rigged benchmark.** Appendix Q is the evaluation key. The tool never reads Appendix Q when
  building its own map.

## Constraints

- Development machine: the user's Windows laptop (XPS 15, RAM-limited). Rust 1.97, git, uv,
  Python and node are installed; elan, lean and lake are not.
- vp-vnp pins Lean `v4.33.1` and Mathlib commit `0df444a360eaa60ab8c11dca51a86af692955474`.
  lean4export must be built at a toolchain-matched version. Its NDJSON format is version 3.1.0,
  and nanoda_lib's parser must accept that version.
- nanoda_lib is not on crates.io; it is a git dependency pinned to a commit.
- The export format carries kernel declarations only: no module names, docstrings, source
  positions or attributes. Those come from the build's `.ilean` files and the `.lean` sources.
- Code lives in `C:\Users\vrush\Projects\lean-audit`, git-backed, never in OneDrive.

## What the target looks like (recon, 2026-11-26)

- `Statement.lean` (about 120 lines, Mathlib-only): `Computes`, `perm`, `hc`, `Beyond`,
  `MainTheorem`, `Approximates`, `MainTheoremApprox`, `Family`, `VP`, `VPBar`, `VNP`,
  `Separation`, `SeparationClosure`.
- `Challenge.lean`: the five `Solution.*` theorems with `sorry`, for Comparator.
- `Solution.lean`: proves the five from `Paper.*` theorems, bridging `Statement.Family` and
  `Nc.Family` with `toNc` / `ofNc`.
- `comparator.json`: roots `Solution.mainTheorem`, `mainTheoremApprox`, `separation`,
  `separationClosure`, `permanent_over_real`; permitted axioms the standard three.
- Libraries: `Paper/` (43 files, one module per paper subsection), `Nc/` (236 files, the bulk),
  `NS1/` (29), `Ov/` (11). Modules carry `/-! ... -/` headers naming the paper section.
- Paper-level theorems are named after the paper's LaTeX labels (`Paper.def_price`,
  `Paper.lem_hubs`, `Paper.thm_allfields`) and carry docstrings of the form
  `**Paper: Definition def:price.** "quoted paper text"`.
- `paper.pdf`: 70 pages; pypdf extracts its text (Rust extraction not yet tested). Appendix Q
  (pp. 66-70) gives Table 3 (numbered statement to Lean theorem, about 85 rows), the known
  differences between text and Lean, the route-of-proof exceptions, steps that exist only in the
  underlying library, and items not formalized. It also says the Lean comments "say a little more
  than the step that they name proves" in places.

The same repository holds three more projects with the same layout (`zeta23`, `eth`,
`3sum-apsp`). They are the second round of testing, not v1.

## Approaches considered

- **A. Static HTML audit report from a command-line pipeline (chosen).** No Lean install for the
  reader, shareable as one file, reproducible, and the vp-vnp report is the demo. Cost: a snapshot
  that must be re-run when the proof changes.
- **B. VS Code / Lean infoview extension.** Serves people who already read Lean, while the
  audience is mathematicians who don't, and each reader must build the project first. Rejected.
- **C. Generate a Lean blueprint (leanblueprint / plasTeX).** Familiar format with a free graph
  viewer, but it has no place for trust audits, flags or paper-vs-Lean differences, and plasTeX is
  heavy on Windows. Rejected for v1; an export can be added later on the same core.

The user chose A, chose to use the paper, ruled out LLMs, and chose Rust with nanoda reused.

## Design

Subcommands: `prepare`, `analyze`, `report` (and `run` for all three). Each stage writes a file
the next reads, so stages can be re-run and inspected alone.

### 0. Prepare (`lean-audit prepare <project-dir>`)

Shells out to existing tools, plus one small Lean program of ours for the Mathlib index (amended 2026-11-28):

1. Check for elan; if missing, print the install command and stop.
2. In the project: `lake exe cache get`, then `lake build`.
3. Build lean4export at the project's toolchain version (cached per version).
4. Export the project's modules and their dependencies to NDJSON.
5. Hash the type of every Mathlib theorem once per Mathlib commit for the duplicate index (cached, reused
   across projects on the same commit). Amended 2026-11-28: a full lean4export of Mathlib ran out of memory on a
   16 GB laptop, so `src/lean/TypeHash.lean`, built for the project's toolchain, writes the index directly with
   the same hash as the Rust side; the index file name carries the hash scheme's version.

### 1. Ingest (Rust)

- **Kernel declarations:** parse the project export with nanoda_lib's parser. Per declaration:
  name, kind, universe parameters, type, value, definition safety and hints.
- **Modules and positions:** read the `.ilean` files from the build to map each declaration to
  its module and source range. `shortcut: if this Lean version's .ilean lacks declaration ranges,
  fall back to scanning sources for declaration keywords with namespace tracking; replace if names
  fail to resolve.`
- **Source text:** for each project declaration, its docstring, its attributes, and its
  signature as written (source text up to `:=`); module header docstrings.
- **Mathlib index:** one 64-bit structural type hash per Mathlib theorem, written by `TypeHash.lean`
  (amended 2026-11-28; was a streaming pass over a Mathlib export). Doc-gen4 links are built from each
  constant's module. No Mathlib terms are held in memory.

### 2. Analyze the Lean (Rust)

From the kernel terms:

- **Dependency graph:** edges from type and from value, kept separate.
- **Trusted surface:** the comparator statement module plus the transitive closure of
  non-Mathlib definitions its statements mention. For vp-vnp this is expected to be
  `Statement.lean` alone; the tool must show that, not assume it.
- **Axioms:** for each comparator root, the axioms reachable from it.
- **Reachability:** the set reachable from the comparator roots.
- **Paper-tagged nodes:** declarations whose docstring carries `**Paper: <Kind> <label>.**`, plus
  all `Paper.*` theorems.
- **Contracted route graph:** the graph restricted to Paper-tagged nodes (an edge where one uses
  the other through any chain of untagged declarations).
- **Unused hypotheses:** a theorem's value is a chain of lambdas over its binders; a binder whose
  variable does not occur in the body is unused. v1 checks direct use only.
- **Standing hypotheses:** for each Paper-tagged theorem, the hypotheses whose type has a
  project-defined head (e.g. `CutHyp`), and, along the route, which declaration supplies each.
  Appendix Q notes K.5, K.6 and N.4 take Theorem J.4's conclusion as such a hypothesis.
- **Universe check:** Paper-tagged theorems that are universe-monomorphic where the statement
  they serve is universe-polymorphic.
- **Duplicates:** equal structural type hashes, within the project and against the Mathlib
  index. `shortcut: misses duplicates equal only up to unfolding; upgrade with a definitional
  equality check against same-head Mathlib theorems, via nanoda's type checker, if the fixture or
  vp-vnp shows misses.`
- **Proof size:** value term size per theorem, for the "very large proof" heuristic.

### 3. Read the paper (Rust)

- PDF to page-numbered text with a Rust PDF crate. If its output on this paper is worse than
  pypdf's, the tool also accepts a pre-extracted text file (`--paper-text`). Use LaTeX source
  whenever a project provides it.
- Split into numbered statements (Definition / Lemma / Proposition / Theorem / Corollary /
  Remark / numbered display, with section letter and number), each with its text, printed proof,
  and page.
- From each printed proof, extract the numbered statements it cites ("by Lemma K.3", "(F.1)").
- From each statement, extract its numeric constants.
- Appendix Q is excluded from parsing and kept on disk for evaluation only.

### 4. Align and check (Rust, deterministic)

- **Alignment:** normalize the quoted text in each Paper-tagged docstring and fuzzy-match it
  against the statement texts from stage 3. The best match above a threshold maps the LaTeX label
  (`lem:hubs`) to a printed number (Lemma A.3). Label prefixes (`def`, `lem`, `prop`, `thm`, `cor`)
  must agree with the statement kind. Unmatched items on either side are listed, not guessed.
- **Quote check:** a docstring quote that does not appear in the paper (after normalization) is a
  misquote flag; a near match shows the diff.
- **Constant check:** numeric constants in the paper statement versus numeric literals in the
  Lean type and its unfolded project definitions. Differences are a low-severity heuristic flag.
  Appendix Q lists such cases, e.g. 14 where Proposition E.10 has 16.
- **Route check:** a statement's printed citations versus its incoming edges in the contracted
  route graph, reported both ways: cited but unused, used but uncited.
- **Flags and severity:**
  - Critical: non-standard axioms (including `sorryAx`, `Lean.ofReduceBool`) on the route;
    opaque or partial definitions on the route; `implemented_by` / `extern` in the project.
  - High: numbered statements with no Lean counterpart; misquoted docstrings; trusted-surface
    definitions that are not in Mathlib.
  - Medium: unreachable declarations (split into "Paper-tagged but off route", which Appendix Q
    allows for L.2, L.3, E.5, E.6, and "untagged dead code"); duplicates; unused hypotheses;
    route mismatches; standing hypotheses; universe restrictions.
  - Low: constant mismatches, very large proof terms.

### 5. Report (Rust)

One self-contained HTML file, data embedded, no server. Views:

1. **Verdict:** the trusted surface to read by eye (with line count), axioms per root, critical
   flags, and this run's benchmark scores.
2. **Flags,** ranked and grouped, each linking to its declaration and paper statement.
3. **Paper map:** every numbered statement in paper order. For each: the paper's statement text
   and page; the Lean theorem(s) with the signature as written in the source; a numbered
   hypothesis list and conclusion with project definitions unfolded inline; Mathlib constants
   linked with their docstring on hover; the Lean docstring; flags and route comparison.
4. **Route:** the contracted graph from the main theorems down, expandable.
5. **Declaration page:** Lean source, type, docstring, uses, used by, flags.

Text sources are always labelled: paper, Lean source, Lean docstring, Mathlib docstring, or
computed. The visual direction of the report gets its own approval before any UI code, per the
frontend playbook.

## Evaluation

Appendix Q is an answer key written by the authors (also AI, so a disagreement is adjudicated,
not assumed to be a tool error). Before the report is trusted:

1. **Alignment:** precision and recall of the tool's statement-to-Lean map against Table 3.
2. **Difference rediscovery:** hand-transcribe Appendix Q's "Differences between the text and the
   Lean development" into a checklist, each item tagged with whether a mechanical check could in
   principle catch it. Report the catch rate on the catchable items, and list the rest as outside
   the tool's reach.
3. **Routes:** the tool's route flags against Appendix Q's "Routes of proof" list (e.g. Lemma A.2's
   tree bound used nowhere, Lemma K.4's size clause never cited).
4. **Off-route statements:** the tool must list L.2, L.3, E.5, E.6 as off the main route.
5. **Planted-slop fixture:** a small Lean project with one of each planted defect (extra axiom,
   `native_decide`, `sorry` outside the challenge file, unused lemma, exact Mathlib duplicate,
   unused hypothesis, misquoted docstring, changed constant, standing hypothesis). Its export is
   committed, so `cargo test` asserts each defect is caught without a Lean install.
6. **Resources:** wall time and peak memory of each stage on vp-vnp, printed by the tool.

Scores from 1-4 are printed on the report's verdict view.

## Decided by the user

- Audience: working mathematicians; thorough and deep enough for an expert; the purpose is to
  understand AI-generated Lean and catch slop without wasting their time.
- First target: vp-vnp, not the RH repository.
- Use the paper, not the Lean alone.
- Approach A: static HTML report from a command-line pipeline.
- No LLM.
- Rust, reusing the existing Rust Lean checker (nanoda).

## My calls (reversible)

- Name `lean-audit`, location `C:\Users\vrush\Projects\lean-audit`.
- nanoda_lib reused for parsing and term types; its checker only behind `--recheck`.
- No Lean code of our own except `src/lean/TypeHash.lean`, which only hashes Mathlib theorem types (amended
  2026-11-28); Batteries' linters are not used, and unused hypotheses are computed in Rust from kernel terms.
- The Mathlib duplicate index is hash-only, cached per Mathlib commit and hash-scheme version.
- The fixture's export is committed so tests run without Lean.
- Appendix Q excluded from the tool's inputs and used only as the benchmark.
- v1 is done when the pipeline runs end to end on vp-vnp, the fixture tests pass, and the report
  prints its benchmark scores honestly. No score threshold is set in advance.
- The Appendix Q checklist is transcribed by the builder and committed as a test fixture.
- Repo is built public-ready (licence, README) but stays private on GitHub until the user decides
  whether to publish it and the vp-vnp report.

## Left to the builder

- Crate choices (graph, fuzzy matching, PDF text, HTML templating), file formats between stages.
- Fuzzy-matching method and thresholds, tuned on vp-vnp.
- Exact severity thresholds (e.g. what counts as a "very large" proof term).
- How the HTML report is built, within the self-contained single-file constraint and after the
  visual direction is approved.

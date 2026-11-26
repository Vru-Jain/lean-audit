# lean-audit

Audits a compiled Lean 4 development against the paper it formalizes, and writes one self-contained HTML
report for the mathematicians who have to check it. No LLM is involved: every line of the report is either
quoted from the paper or the Lean sources, with its source labelled, or computed from Lean's kernel export.

Built for AI-written proofs that compile but that no person has read, such as Anthropic's VP ≠ VNP
formalization (`anthropics/formal-math`, `vp-vnp/`).

## What it reports

- **Read by eye:** the trusted surface. The definitions the main theorems' statements depend on outside
  Mathlib, printed in full.
- **Axioms** per main theorem. Anything beyond `propext`, `Classical.choice` and `Quot.sound` is critical,
  including `sorryAx` and the auxiliary axiom that `native_decide` adds in Lean 4.33.
- **Paper map:** every numbered statement of the paper beside its Lean declaration(s), matched by the Lean
  name in the paper's header or by the quote in the Lean docstring.
- **Flags**, ranked Critical, High, Medium, Low: opaque constants on the route, `implemented_by` / `extern`,
  statements with no Lean counterpart, misquoted docstrings, unused declarations, Paper theorems off the main
  route, duplicate statements (within the project and against Mathlib), unused hypotheses, hypotheses that
  are project-defined propositions (standing hypotheses), proofs that cite one statement while the Lean uses
  another, constants that differ between paper and Lean, universe restrictions, very large proofs.
- **Route:** how the main theorems rest on the paper's numbered statements.

## What it cannot judge

Whether a Lean statement says the same as the printed one. No program reads the paper's mathematics; the
report puts the two side by side, with the mechanical warning signs attached, and the reader decides.

## Install

Rust 1.97 or later:

```
cargo install --path .
```

To audit a project you also need [elan](https://github.com/leanprover/elan) (on Windows:
`winget install Lean.Elan`). Reading a report needs only a browser.

## Use

```
lean-audit run <project-dir> --paper <paper.pdf> [--mathlib-index] [--lean-threads N] [--answer-key key.toml]
```

or step by step:

```
lean-audit prepare <project-dir> [--mathlib-index] [--lean-threads N]
lean-audit analyze <project-dir> --paper <paper.pdf> [--library-index <idx>] [--answer-key key.toml] [--recheck]
lean-audit report <project-dir>/.lake/lean-audit/audit.json -o report.html
```

- `prepare` runs `lake exe cache get`, `lake build`, builds a `lean4export` matched to the project's
  toolchain, and exports the main theorems and every Paper-tagged declaration. The project needs a
  `lakefile.toml` and a Comparator `comparator.json`.
- `--mathlib-index` also exports all of Mathlib once per Mathlib revision and keeps a hash of every
  theorem's type, for duplicate detection.
- `--lean-threads 1` makes the build compile one module at a time. On a 16 GB Windows laptop a default
  build of a Mathlib-heavy project can fail with `failed to read file ... .olean`: each Lean process needs
  several GB of memory.
- `--paper-text` takes the paper as text, pages separated by form feeds, when the PDF reader handles a
  paper badly.
- `--recheck` re-checks every exported declaration with [nanoda](https://github.com/ammkrn/nanoda_lib).

## Tests

```
cargo test
```

The tests run without Lean: `tests/fixtures/slop` holds the export and `.ilean` of `fixtures/slop`, a small
Lean project with one planted defect per check. `tests/fixtures/vpvnp/answer_key.toml` is Appendix Q of the
VP ≠ VNP paper transcribed as an answer key; `cargo test -- --ignored` scores a prepared vp-vnp checkout
against it.

## Licence

Apache-2.0. The report embeds subsets of STIX Two Text and JuliaMono under the SIL Open Font License,
renamed as the licence requires; see `src/report/fonts/`.

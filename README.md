<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <img src="assets/logo.svg" width="120" alt="lean-audit logo: the turnstile, Lean's sign for proved, beside the pilcrow, the paper's">
  </picture>
</p>

<h1 align="center">lean-audit</h1>

<p align="center">
  <em>What the Lean claims, and what is left to check.</em>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Lean-4-1a1a1a?style=flat-square" alt="Lean 4">
  <img src="https://img.shields.io/badge/Rust-1.97%2B-1a1a1a?style=flat-square" alt="Rust 1.97 or later">
  <img src="https://img.shields.io/badge/LLM-none-1a1a1a?style=flat-square" alt="No language model">
  <img src="https://img.shields.io/badge/license-Apache--2.0-1a1a1a?style=flat-square" alt="Apache-2.0 licence">
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/hero-dark.png">
    <img src="assets/hero.png" width="880" alt="The first screen of the lean-audit report on vp-vnp: the main theorem and the definition it unfolds to, then four steps. Lean checked every proof, 4,638 declarations. It uses only the standard axioms. These definitions fix what it means: read 13, 58 lines. The claims match the paper: 64 of 70 statements matched.">
  </picture>
</p>

<p align="center">
  <sub>The first screen of the report on Anthropic's VP ≠ VNP formalization: about 73,000 lines of Lean, written by an AI model.</sub>
</p>

lean-audit reads a compiled Lean 4 project, and the paper it formalizes when there is one, and writes one
HTML report for the mathematicians who have to check it. No language model is involved: every line of the
report is quoted from the paper or the Lean, with its source, or computed from Lean's kernel.

It is built for proofs that compile but that no person has read, such as the VP ≠ VNP formalization in
`anthropics/formal-math` (`vp-vnp/`).

## What it tells you

The report opens on the main theorem and four steps, each with its result:

1. **Lean checked every proof**, unless a main theorem rests on `sorry`.
2. **It uses only the standard axioms**: `propext`, `Classical.choice` and `Quot.sound`. Anything else is
   critical, including `sorryAx` and the axiom `native_decide` adds.
3. **These definitions fix what it means**: the project's own definitions the statement depends on, printed
   in full. Lean proves the theorem about them, so a person has to check they say what was meant.
4. **The claims match the paper**: every numbered statement of the paper beside the Lean that formalizes it.

Below them: a map of which claims rest on which, the things to check ranked by severity, and a card for every
claim.

## One claim, read

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/claim-dark.png">
    <img src="assets/claim.png" width="880" alt="The card for Theorem D.2. Left, the paper's statement. Right, the Lean theorem Paper.thm_alt with its signature and docstring. Below, the printed proof cites Proposition C.3 and Lemma C.4; the Lean proof uses Lemma A.2, Lemma C.4 and Proposition C.3, with Lemma A.2 marked. The flag reads: used, not cited.">
  </picture>
</p>

- Left, the paper's Theorem D.2 as printed on page 30. Right, the Lean theorem that formalizes it.
- Under them, the comparison: the printed proof cites C.3 and C.4, and the Lean proof also uses Lemma A.2.
- The flag says so in one line. Whether it matters is the reader's call; the tool lines things up.

## How it works

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/pipeline-dark.png">
    <img src="assets/pipeline.png" width="880" alt="Three steps. prepare takes the Lake project, builds it and exports from Lean's kernel everything the main theorems rest on, to project.ndjson; on vp-vnp 25 minutes on the built project. analyze takes that export and the paper, if there is one, follows every dependency, lines the paper's statements up with the Lean and runs the checks, to audit.json; on vp-vnp about 40 seconds. report writes one HTML file that opens in any browser; on vp-vnp 336 things to check, ranked.">
  </picture>
</p>

Everything comes from Lean's own output: the kernel export says what each declaration depends on, and the
compiler's `.ilean` files say where it is in the source. The paper is read from its PDF.

## What it checks

| Severity | Things to check |
|---|---|
| Critical | Axioms beyond the standard three; opaque constants on the way to a main theorem; `implemented_by` and `extern` |
| High | Statements with no Lean counterpart; docstrings that misquote the paper; Paper tags that match nothing; a header that names another theorem; definitions outside the statement file |
| Medium | Unused code; paper results the main theorems never use; duplicate statements, within the project and against Mathlib; unused hypotheses; extra assumptions; proofs that cite one result while the Lean uses another; statements for the lowest universe only; library files Lake never built |
| Low | Constants that differ between paper and Lean; very large proofs |

## On vp-vnp

Scored against Appendix Q of the paper, which lists the Lean counterpart of each numbered statement
(Table 3), where the two differ, and how the proofs route:

| | Result |
|---|---|
| Statement to Lean matches (Table 3) | 93% precise, 76% of pairs found |
| Listed differences a check targets | 7 of 10 flagged |
| Listed proof routes a check targets | 4 of 5 flagged on the citation named |
| Paper results off the main theorems' route | 4 of 4 |
| Axioms beyond the standard three | none (as the appendix states) |
| Flags | 0 Critical, 17 High, 265 Medium, 54 Low |

The three differences it misses: a constant (14 against 16) that the paper states in Proposition E.10 while
the Lean statements that differ formalize N.3 and N.4, which only refer to it; and the laws that Theorem H.2
and Proposition J.2 take as an argument, which are data, not a proposition. The other 37 listed differences
are matters of formulation that only a reader can weigh: a more general or stronger Lean statement, a
different encoding of a definition, a rounding or an index convention.

Of the routes, it misses Lemma N.2 repeating the argument of Lemma M.1: the docstring of its Lean counterpart
quotes it too loosely to match, so N.2 has no counterpart to compare. The five other listed routes are about
clauses of a statement, or are not a citation mismatch.

On a 16 GB Windows laptop: building vp-vnp one module at a time took about six and a half hours; `prepare` on
the built project 25 minutes (cache and build checks 17, export 7); the Mathlib index about a minute at 7.5 GB
(six minutes from a cold disk); `analyze` about 40 seconds at 0.9 GB.

## What it cannot judge

Whether a Lean statement says the same as the printed one. No program reads the paper's mathematics; the
report puts the two side by side, with the mechanical warning signs attached, and the reader decides.

Also outside its reach:

- Exponents and indices in the paper's text come out flattened: `v^(H−32)` reads `𝑣𝐻−32`. Each statement
  cites its page; compare formulas there.
- Duplicates are found only when two theorem types are identical, universe names included; a restatement
  with renamed universes or reordered arguments is missed.
- Extra assumptions are found only when the assumption is a proposition. A statement that takes a structure
  of data and proofs as an argument (vp-vnp's `VLaws`) is not flagged.
- Statements are matched to Lean through the paper's headers, docstring tags and the quotes in them. A
  declaration with no tag is matched to no statement.

## Install

Rust 1.97 or later:

```
cargo install --path .
```

To audit a project you also need [elan](https://github.com/leanprover/elan) (on Windows:
`winget install Lean.Elan`). Reading a report needs only a browser.

## Use

```
lean-audit run <project-dir> [--paper <paper.pdf>] [--theorem <name>]... [--mathlib-index] [--lean-threads N]
```

Any Lean 4 project built with Lake works: `lakefile.toml` or `lakefile.lean`, with or without Mathlib.

- **Main theorems.** The audit follows everything back from the project's main theorems. They come from
  `--theorem` (repeatable), else from a Comparator `comparator.json`, else they are the project's public
  theorems that nothing else in it uses, the one that uses the most of the project first.
- **Paper.** Optional. Without one the report covers the Lean side: what the main theorems assume, the
  definitions their statements rest on, how they are proved, and the warning signs. With one, each numbered
  statement is matched to its Lean declaration through the paper's headers and `**Paper: Lemma lem:x.**`
  docstring tags.

or step by step:

```
lean-audit prepare <project-dir> [--theorem <name>]... [--mathlib-index] [--lean-threads N]
lean-audit analyze <project-dir> [--theorem <name>]... [--paper <paper.pdf>] [--library-index <idx>] [--recheck]
lean-audit report <project-dir>/.lake/lean-audit/audit.json -o report.html
```

- `prepare` runs `lake exe cache get` (when the project uses Mathlib), `lake build`, builds a
  `lean4export` matched to the project's toolchain, and exports the main theorems and every Paper-tagged
  declaration. Pass the same `--theorem` names to `prepare` and `analyze`.
- `--answer-key` scores the audit against a paper-to-Lean table (TOML); see `tests/fixtures/vpvnp`. When the key
  names the appendix it was taken from (`appendix = "Q"`), statement parsing stops there.
- `--mathlib-index` also hashes the type of every Mathlib theorem once per Mathlib revision, for duplicate
  detection, with a small Lean program (`src/lean/TypeHash.lean`) built for the project's toolchain. It
  needs about 8 GB of free memory for about a minute.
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

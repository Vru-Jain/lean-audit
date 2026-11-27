# Toolchain notes

Observed on 2026-11-26, Windows 11, elan 4.4.0 (winget `Lean.Elan`), Lean 4.33.1.

## Commands

```
winget install --id Lean.Elan -e
cd fixtures/slop && lake build                      # first run downloads Lean 4.33.1, ~2 min
git clone --filter=blob:none --branch v4.33.0 https://github.com/leanprover/lean4export.git <tools>/lean4export-v4.33.0
cd <tools>/lean4export-v4.33.0 && lake +leanprover/lean4:v4.33.1 build lean4export   # ~20 s
cd fixtures/slop && lake env <tools>/lean4export-v4.33.0/.lake/build/bin/lean4export.exe Slop -- \
  Slop.thm_main Slop.lem_quote Slop.deadLemma Nat.add_comm > tests/fixtures/slop/export.ndjson
```

`<tools>` is `%LOCALAPPDATA%\lean-audit\tools`. Inside the Claude desktop app, `%LOCALAPPDATA%` writes are
redirected to `...\AppData\Local\Packages\Claude_<id>\LocalCache\Local\`; a terminal outside the app sees the
real `%LOCALAPPDATA%`. Harmless for a cache, but `prepare` run from the two places keeps two caches.

## Export (lean4export v4.33.0 built with Lean 4.33.1)

- First line: `{"meta":{"exporter":{"name":"lean4export","version":"3.1.0"},"format":{"version":"3.1.0"},"lean":{...,"version":"4.33.1"}}}`.
- Names are chains: `{"in":N,"str":{"pre":P,"str":"x"}}` or `{"in":N,"num":{"pre":P,"i":k}}`; index 0 is anonymous.
- Expression keys seen: `app bvar const forallE lam letE natVal proj sort strVal`, each with `"ie"`; levels `il`
  with `succ max param` (and `imax`); declarations `axiom def thm inductive` (plus `opaque quot` in general).
- Fixture export: 608 KB, 322 declarations.
- **`native_decide` does not use `Lean.ofReduceBool` in Lean 4.33.** It declares an auxiliary axiom per use,
  e.g. `Slop.usesNative._native.native_decide.ax_1_1`, which the theorem's proof depends on. The
  non-standard-axiom check catches it; the flag labels axioms whose name contains `._native.native_decide.`.

## `.ilean` (version 5)

Top-level keys: `version`, `module`, `directImports`, `decls`, `references`.

- `decls`: `{ "<kernel name>": [l0, c0, l1, c1, sl0, sc0, sl1, sc1] }`, 0-based lines. The first four are the
  full range, which starts at the docstring when there is one; the last four are the name's selection range.
  Not every declaration is listed: in the fixture `Slop.usesNative` and `Slop.usesSorry` are missing.
- `references`: `{ "{\"c\":{\"m\":\"<module>\",\"n\":\"<kernel name>\"}}": {"definition": [l0,c0,l1,c1(,name)] | null, "usages": [[l0,c0,l1,c1,"<user decl>"], ...]} }`.
  Every declaration defined in this module appears here with a non-null `definition` (the selection range),
  including the ones missing from `decls`. External constants appear with `definition: null` and their module
  in `m`, which gives Mathlib doc-link modules for every constant the source mentions.
- Private names are mangled in both `decls` and `references`: `_private.Slop.0.Slop.privateHelper`, the same
  form as in the kernel export.
- Auxiliary declarations (`Slop.matchy.match_1`, the native_decide axiom) are in the export but not in `.ilean`.

## Paper text (vp-vnp `paper.pdf`, 70 pages)

- pdf-extract 0.12.1 panics in adobe-cmap-parser 0.4.1 (`bad length of hexstring`): the paper's ToUnicode
  CMaps use bfrange values longer than two bytes (surrogate pairs for math italic letters). 0.4.1 is the latest.
- pdf_oxide 0.3.78 (`extract_text` per page, default features off): 70 pages in about 1 s; the statement parser
  finds 69 numbered statements and 6 numbered displays before Appendix Q (pypdf with the same header rule: 72).
  Some lines come out with words reordered, e.g. page 2 "type, such asThe full proofs ...".
  pdf_oxide's `extract_text_lines` orders better but inserts spaces before punctuation, and only 11 headers match.
- `--paper-text` takes a form-feed-separated text file for papers the built-in reader handles badly.

## Building vp-vnp on a 16 GB Windows laptop

- `lake exe cache get`: 8690 Mathlib files, about 13 minutes at this connection's speed.
- Default `lake build` (12 logical CPUs, so about 12 Lean processes at once) fails on 27 leaf modules with
  `failed to read file '...olean(.private)'`, on a different import file each time. `LEAN_NUM_THREADS=3`
  fails the same 27. `LEAN_NUM_THREADS=1 lake build Nc.Tow.Rank` succeeds (416 s for the module).
- Cause, as far as measured: Windows commit charge. Commit limit 21.5 GB (16 GB RAM + 5.9 GB pagefile), only
  4.2 GB free with the desktop apps running; a Lean process compiling against `import Mathlib` needs about that
  much, so only one fits. A plain `lean` run of `import Mathlib` (no `-o`) succeeds alongside.
- `prepare --lean-threads 1` reproduces the working setting; a larger pagefile would allow more.
- Measured with `LEAN_NUM_THREADS=1 lake build`: 364 minutes, of which one module (`Nc.Grp.GroupThm`, 70 lines)
  ended in `INTERNAL PANIC: out of memory` with 4.8 GB of commit free; rerunning the build finished it and its
  10 dependents in 17 minutes. 323 of 324 `.lean` files build (`scripts/PrintAxioms` is in no library).

## `prepare` and `analyze` on vp-vnp (16 GB Windows laptop)

- `prepare` on the built project: cache check 413 s, build check 616 s, lean4export build 2 s, export 433 s
  (626 MB of NDJSON), project index 52 s.
- lean4export of all of Mathlib (`lean4export Mathlib`) ran out of memory after writing 2.9 GB: it keeps every
  expression it has written in a table. `--mathlib-index` uses `src/lean/TypeHash.lean` instead: 337,557
  theorem hashes in 62 s (6 minutes the first time, from a cold disk), peak 7.5 GB private memory, 3.2 GB
  working set, with the system's free commit down to 0.25 GB. Its hashes equal the Rust index of the project
  export on all 25,127 theorems the two share.
- `analyze` with the paper, the Mathlib index and the answer key: 33 s, peak 924 MB.

## Paper text, revisited

- pdf_oxide's `extract_text` keeps content-stream order. On vp-vnp it put the second line of Proposition A.5
  before its header, split "Definition" from "G.1 (law)." with a stray phrase between them, and inserted a
  math letter into "Lemma F.2". Lines rebuilt from `extract_spans` positions (top to bottom, left to right,
  scripts kept on their line by their vertical centre) read in order; all of Table 3's statements parse.
- Exponents do not survive: pdf_oxide merges a raised `𝐻` into its base span (`𝑣𝐻`, full size) and gives the
  minus of `−32` the baseline position, so `v^(H−32)` reads `𝑣𝐻−32`.

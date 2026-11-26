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

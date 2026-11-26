# Report visual direction

For approval before any UI code (frontend playbook, Gate 1). Content: the vp-vnp audit (69 numbered
statements, 6 displays, five main theorems, Statement.lean as the trusted surface).

## Reader and job

A working mathematician auditing an AI-written Lean development. In the first screen they learn what they
must read by eye and whether anything is critical; from there they open any paper statement next to its Lean.

## References studied (2026-11-26)

| Reference | Borrowed | Changed |
|---|---|---|
| PFR Lean blueprint, teorth.github.io/pfr/blueprint | Statement card: kind, number, title, "Uses", Lean names, collapsible proof | The Lean statement sits in the card instead of behind a link; flags sit on the card |
| Mathlib doc-gen4 pages, mathlib4_docs | Thick left border coloured by declaration kind (def `#92dce5`, theorem `#8fe388`, axiom `#f44708`, structure `#f0a202`); code background `#f3f3f3`; plain white page | Severity is marked separately from kind; prose in a serif, not Lato |
| The vp-vnp paper itself (LaTeX article) | Paper text set in a journal serif, statement bodies italic as in amsthm's theorem style | Nothing else from print: no page imitation |

## Type

| Family | Where | Why this project | AI-default? | Reference |
|---|---|---|---|---|
| STIX Two Text (OFL, STI Pub) | Paper quotes, headings, labels, computed facts | Built for scientific publishing; quoted text then reads as the paper | No; rare outside journals | Journals set in STIX; the paper's own serif |
| JuliaMono (OFL) | Lean source, declaration names, numbers in tables | Covers ∀ ∑ ∏ ℝ ⟨⟩ and the math italic letters the PDF text contains | No; the AI default is Geist Mono / JetBrains Mono | Recommended for Lean by the Lean community for Unicode coverage (to verify at download) |

Scale: 14 (Lean, tables), 16 (body), 20 (card titles), 28 (page title); body line height 1.5. Both fonts
embedded as woff2 in the single file, subset to Latin plus the math blocks if over 600 KB together. Licence and
size checked at download.

## Colour

Plain white page as on doc-gen4. Every colour carries meaning; there is no decorative accent.

| Token | Light | Contrast on page / code | Dark | Contrast on page / code |
|---|---|---|---|---|
| page | `#FFFFFF` | | `#1C1B1A` | |
| code background | `#F3F3F3` | | `#363333` | |
| ink | `#1A1A1A` | 17.4 / 15.7 | `#ECEAE6` | 14.3 / 10.4 |
| muted | `#595959` | 7.0 / 6.3 | `#A8A39B` | 6.9 / 5.0 |
| link | `#00509E` | 8.0 / 7.2 | `#58A6FF` | 6.8 / 5.0 |
| Critical | `#B23205` | 6.3 / 5.7 | `#FF7A52` | 6.7 / 4.9 |
| High | `#8A5A00` | 5.9 / 5.3 | `#E0A83A` | 8.1 / 5.9 |
| Medium | `#1F4E8C` | 8.3 / 7.5 | `#8DB6F0` | 8.3 / 6.0 |
| Low | `#595959` | 7.0 / 6.3 | `#A8A39B` | 6.9 / 5.0 |
| paper rule (non-text) | `#8C7A5B` | 4.2 / 3.8 | `#B8A27A` | 7.0 / 5.1 |

Kind borders use doc-gen4's colours unchanged; they are decorative, and the kind is also written. Severity is
always the word plus its colour, never colour alone. Dark theme follows `prefers-color-scheme`.

## Telling the sources apart

| Source | Treatment | Label |
|---|---|---|
| Paper | STIX italic, paper rule on the left | `paper, p. 17` |
| Lean source | JuliaMono on code background | `Lean, Paper/Prices.lean:23` |
| Lean docstring | STIX roman on code background | `Lean docstring` |
| Mathlib docstring | Hover card on an underlined name | `Mathlib, Mathlib.Topology.Basic` |
| Computed | STIX roman, no rule | `computed`, plus `heuristic` where it applies |

## Section plan

| Section | Job | Layout | Copy budget | Motion |
|---|---|---|---|---|
| Verdict | What to read by eye, and whether anything is critical | Title, one generated sentence, four figures: trusted surface (lines), axioms per root, flags by severity, benchmark vs Appendix Q | Title of 8 words or fewer, 1 sentence, 4 labelled figures | Still, by decision: a summary should not move |
| Flags | Ranked list of what to look at | Grouped by severity; first 10 per group, then "show N more"; one line per flag | Labels and template text only | Clicking a flag scrolls to its card, which briefly highlights |
| Paper map | Each statement next to its Lean | Section rail A to N plus two-column cards (paper left, Lean right) at 1280 px and wider; stacked below that | Labels only | Rail tracks the scroll position; hovering a declaration name highlights every occurrence on the page |
| Route | How the main theorems rest on the paper statements | Expandable outline from the five main theorems down, with a flag count per node. Not a node-link graph: about 80 nodes in a force layout is unreadable | Labels only | Expand and collapse, 150 ms |
| Declaration panel | Any declaration's source, type, uses, used by and flags | Side panel on desktop, full screen on phone, opened by `#decl/<name>`, rendered from the embedded JSON | Labels only | Slides in, 150 ms |

Card anatomy: header (kind border, `Lemma A.3`, title, page); paper text; Lean signature as written; numbered
hypotheses with unused ones marked; Lean docstring; flags; paper "Uses" against Lean "Uses" with mismatches
marked; printed proof collapsed.

States: an empty group says "None."; a missing answer key says "No answer key given."; a statement with no Lean
counterpart shows its paper side and a High flag in the Lean column.

All motion is off under `prefers-reduced-motion`.

## Layout and craft

Widths 360 (stacked; the rail becomes a select), 768 (stacked; rail on top), 1280 and wider (rail plus two
columns). Paper text at most 70 characters per line. 8 px spacing scale. Focus outlines visible, headings in
order, `lang="en"`, everything reachable by keyboard.

## Imagery

None. Real data only.

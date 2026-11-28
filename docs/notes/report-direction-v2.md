# Report direction, version 2: readable by a junior researcher

Supersedes the section plan and vocabulary of `report-direction.md`; its type and colour tokens stay.

## Reader and job

A first-year PhD student, or anyone who knows the mathematics but not Lean, handed a repository that "proves"
something. One job: within ten minutes, say what the code claims, what Lean guarantees about it, and which
parts a person still has to check. The expert reader of version 1 keeps everything; the student gets a way in.

What version 1 got wrong for this reader, from the vp-vnp screenshots: it opens on a wall of Lean source
("Read by eye") with no statement of the claim; its words are ours ("trusted surface", "route", "standing
hypothesis"); the 367 flags read as one list; the paper map is 87 equal cards, so nothing says where to look.

## References studied (2026-11-28)

| Reference | Borrowed | Changed |
|---|---|---|
| PFR blueprint dependency graph (teorth.github.io/pfr/blueprint/dep_graph_document.html) | A map of claims where shape says what a node is (ellipse theorem, box definition) and colour says its status; a legend on the page | Layered columns instead of a free graph layout, edges drawn only for the claim under the pointer; status means "matched and clean / needs checking / not formalized", not formalization progress |
| Distill, Goh, "Why Momentum Really Works" (distill.pub/2017/momentum) | The figure comes before the prose and carries the argument; side notes in the margin, not in the text | Our figure is computed from the audit, not drawn by hand; notes define terms, not cite papers |
| Mathlib doc-gen4 (kept from version 1) | Kind colours on declarations | Unchanged |

## Vocabulary (the report's own words, renamed for the reader)

| Version 1 | Version 2 |
|---|---|
| Trusted surface, Read by eye | Definitions to read |
| Route | Proof map |
| Paper map | Claims |
| Standing hypothesis | Extra assumption |
| Off the main route | Not used by the main theorem |
| Dead code | Unused code |
| Misquoted paper | Quote differs from the paper |
| Flags | Things to check |

Each renamed term carries a margin note (Distill) with a one-sentence definition.

## Type

Unchanged: STIX Two Text for prose, paper quotes and figures' labels; JuliaMono for Lean. Same scale
(0.875 / 1 / 1.25 / 1.75 rem). Figure labels use the 0.875 rem step, never smaller.

## Colour

Version 1 tokens stay (ink 17.4, muted 7.0, link 8.0, severities 5.9 to 8.3, all against the page). Added, for
the claim map and the comparison marks; the PFR blueprint is the reference for green meaning "formalized":

| Token | Light | Ratio | Dark | Ratio |
|---|---|---|---|---|
| clean (text, node ring) | `#2E6B30` | 6.4 | `#86C98A` | 8.8 |
| clean tint (fill, ink on it) | `#E4F0E2` | 14.8 | `#25362A` | 10.7 |
| check tint (fill, ink on it); its text is the High colour | `#F6ECD6` | 14.8 | `#3A2F1A` | 10.9 |
| absent (dashed outline, non-text) | `#8C8C8C` | 3.4 | `#6E6A64` | 3.2 |

## Section plan

| Section | Job | Layout | Copy budget | Motion |
|---|---|---|---|---|
| The claim | Say what the code claims and what Lean guarantees | The main theorem as Lean, its docstring under it; then the guarantee figure (below) across the width | Title, one sentence | Still, by decision: it is the figure to read first |
| Guarantee figure | Teach what "verified" means here | Four linked steps left to right (stacked on a phone): Lean checked every proof / Uses only the standard axioms / These definitions fix what it means / The statements match the paper. Each step shows its real result (a tick, a count, or a warning) and links to its section | One line per step | Hover or focus a step lifts its link target in the rail |
| Definitions to read | The few definitions a person must check | Each as Lean source with a "used in the statement of" line | Heading, one sentence | None |
| Claim map | Where to look first | Layered columns: the main theorem on the left, what it uses to the right by depth; each claim a small pill, ellipse for theorems, box for definitions, coloured clean / check / absent; legend above. Without a paper: the documented theorems | Heading, one sentence, legend | Pointer: hovering a claim draws its dependency edges (stroke, 180 ms ease-out) and dims the rest (opacity, 150 ms); click jumps to its card |
| Claims | Paper beside Lean, with the differences spelled out | Card per claim: paper text left, Lean right; under them a "Compare" row of plain marks: numbers agree or differ, extra assumptions named, cited vs used results; clean cards collapse to one line | Marks are labels, not sentences | Press feedback on marks (scale 0.97, 160 ms); card opens with opacity and 4 px rise, 200 ms |
| Things to check | Every warning, grouped | A severity bar (stacked, counts in it) that filters the list; groups by kind, each with a one-line "what this means"; first five shown per group | One line per kind | Bar segments press; list filters with a 150 ms crossfade |
| Lean panel | Any Lean name, in full | Drawer from the right, as now | As now | Enter 240 ms `cubic-bezier(0.32, 0.72, 0, 1)`, exit 160 ms ease-out |
| Rail | Where am I | Section list, sticky; on a phone a top row | Labels | Scroll-linked progress line (CSS scroll timeline) |

Margin notes: 125 ms ease-out, scale 0.97 to 1 from their term; instant after the first one is open.
Reduced motion: opacity only, no movement, no drawn strokes.

## Imagery

No pictures. Every figure (guarantee steps, claim map, severity bar) is SVG generated from the audit's own data
in the report file, in the tokens above, so the same audit always draws the same figures.

## Choices checked against the playbook

- The claim map is a node-link figure, which version 1 rejected for vp-vnp's 80 nodes in a force layout.
  Layered columns with edges only on hover keep it readable; the blueprint shows the form works for
  mathematicians.
- Green for "clean" is a status colour with a reference (the blueprint), not decoration.
- The four guarantee steps are a real sequence, so numbering them is allowed; they are not section markers.
- No new fonts, no library, no animation on entry.

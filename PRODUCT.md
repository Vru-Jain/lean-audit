# Product

## Register

product

## Users

Working mathematicians auditing a Lean development written by an AI model, usually with the paper beside it.
They read Lean but did not write this proof, and they cannot read all of it: vp-vnp is about 73k lines, the
Riemann Hypothesis proof about 17M. They open the report to decide what they must check by eye and where the
Lean departs from the paper.

## Product Purpose

lean-audit turns a compiled Lean development and its paper into one static report: the trusted surface to read
by eye, trust gaps, every numbered statement next to its Lean counterpart, the proof route, and mechanically
detected slop. Success is an expert finding the parts that matter in minutes, without being misled by text the
tool cannot back.

## Brand Personality

Exact, sober, legible. It reads like a careful referee's report: numbers and names first, no adjectives, no
reassurance. Every sentence is either quoted with its source or computed from the Lean.

## Anti-references

- Dashboards with hero metrics, gradient cards and charts for their own sake.
- AI-summary products whose prose cannot be traced to a source.
- Node-link dependency graphs of hundreds of nodes that nobody can read.
- Compiler output dumps: complete but unranked.

## Design Principles

1. Say where every sentence came from: paper, Lean source, Lean docstring, Mathlib, or computed.
2. Rank before listing: the first screen answers "what must I read" and "is anything critical".
3. Paper and Lean side by side; the reader judges equivalence, the tool lines things up.
4. Borrow the conventions Lean readers already know (blueprint cards, doc-gen4 declaration colours).
5. Quiet by default; motion only where it answers the reader's action.

## Accessibility & Inclusion

WCAG 2.2 AA: body text at least 4.5:1, keyboard reachable, visible focus, colour never the only signal
(severity and kind are always written), all motion off under `prefers-reduced-motion`.

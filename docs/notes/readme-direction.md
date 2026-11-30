# README, logo and explainer: direction

## Readers and jobs

- **README:** a mathematician or Lean user who lands on the repository. In 30 seconds they know what it
  checks and have seen a real report; in two minutes they can run it.
- **Explainer:** the author, and anyone he explains the tool to (a supervisor, a recruiter, a mathematician
  who does not use Lean). It lets him explain lean-audit at three depths and answer the usual questions.

## References studied (2026-11-28)

| Reference | Borrowed | Changed |
|---|---|---|
| Ponytail README (named by the user) | A centred mark, a one-line tagline, a few wide figures that each carry one idea, light and dark variants through `<picture>` | Its mark is a character drawing and its hero is a metric banner ("-53% code"). PRODUCT.md rules out hero metrics, so our mark is typographic and our hero is a real report |
| Typst README | One real product image, then a short walk through it ("let's dissect what's going on") | Our image is the vp-vnp report, and the walk-through reads one claim card |
| Ruff README | One figure near the top in light and dark, the number in a caption instead of a banner | Our numbers are scores against Appendix Q, kept as a table |

## Logo

**⊢¶.** The turnstile is what Lean prints before every goal: "this is proved". The pilcrow is the paper's
paragraph mark. The tool's job is the space between them.

- Drawn as geometry (rectangles and one half-disc), not set from a font: sharp at 16 px, no font file needed.
- ⊢ in the report's ink, ¶ in the report's paper-quote colour: the same two colours the report uses for Lean
  and for quotes from the paper.
- Files: `assets/logo.svg`, `assets/logo-dark.svg`, and a 512 px PNG.
- The name stays the README's heading in text, not part of the image.
- Generic-monogram check: both glyphs are the domain's own symbols and the colours are the report's, so this
  is not a reusable "letters in a brand colour" mark.

## Type

The report's: STIX Two Text for prose and figure labels, JuliaMono for Lean and commands. Both are already
embedded in the report under the OFL. Sizes from the report's scale (0.875, 1, 1.25, 1.75 rem).

## Colour

The report's tokens, nothing new.

| Token | Light | Ratio | Dark | Ratio |
|---|---|---|---|---|
| ink (⊢, text) | `#1a1a1a` | 17.4 | `#eceae6` | 14.3 |
| paper quote (¶, non-text) | `#8c7a5b` | 4.2 | `#b8a27a` | 7.0 |
| muted | `#595959` | 7.0 | `#a8a39b` | 6.9 |
| clean | `#2e6b30` | 6.4 | `#86c98a` | 8.8 |

Severity colours as in the report. Figures are drawn in light and dark and swapped through `<picture>`.

## README section plan

| Section | Job | Layout | Copy budget |
|---|---|---|---|
| Header | Name it | Logo at 120 px, H1, tagline, four static badges (Rust, Lean 4, no LLM, Apache-2.0) | Tagline: "What the Lean claims, and what is left to check." |
| Hero | Show the product | Real screenshot of the vp-vnp report's first screen: the main theorem and the four guarantee steps | One-line caption |
| What it tells you | The four guarantees | Four lines, one per step | Four lines |
| One claim, read | Walk through one card | Real screenshot of one claim card (paper left, Lean right, comparison marks), three bullets under it | Three bullets |
| How it works | The pipeline | Figure: `prepare` → `analyze` → `report`, with inputs, outputs and vp-vnp timings | Three lines |
| On vp-vnp | Show it works | The current table | As now |
| What it cannot judge | Limits | As now, in the report's current vocabulary | As now |
| Install, Use, Tests, Licence | Run it | As now | As now |

This also retires the version-1 names ("Read by eye", "Paper map") still in the README, one of the deferred
review minors.

Imagery: three figures (hero, claim card, pipeline), each light and dark, rendered at 2x by headless Edge from
the real report; the pipeline figure is a small HTML page in the report's own CSS, rendered the same way. No
generated images, no illustrations.

## Explainer page

A private Claude artifact (a link to keep or share), in the report's type and colours.

| Section | Job | Layout | Copy budget | Motion |
|---|---|---|---|---|
| Say it in 30 s, 2 min, 10 min | What to say aloud | Three tabs | 2, 6 and about 20 sentences | Crossfade, 150 ms |
| The pipeline | What happens, step by step | The README's stages as a clickable diagram; each stage shows its input, output, source file and vp-vnp number (4,656 declarations, 87 statements, 65 aligned, 13 definitions in 58 lines, 336 flags) | Three lines per stage | Selected stage lifts, details crossfade, 150 ms ease-out |
| The checks | Every flag: what it means, why it matters | Table grouped by severity | One line each | None, by decision |
| Words | Glossary for listeners who do not use Lean | Definition list | One sentence each | None |
| Questions you will get | "If Lean checked it, why audit?", "Why no LLM?", "Any repository?", "What can it not do?" | Question and answer | Two sentences each | None |

Reduced motion: opacity only, no movement.

## Skills

Installed and enough: impeccable (system of record), emil-design-eng (explainer motion), artifact-design and
artifact-diagramming (explainer page). The plugin directory's archgram draws architecture SVGs for READMEs; it
is optional, since its figures would look like archgram's rather than the report's.

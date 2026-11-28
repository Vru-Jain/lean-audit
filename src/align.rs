//! Maps numbered paper statements to Lean declarations, and compares the two sides mechanically: quotes,
//! constants, and which statements each proof relies on.
//!
//! Declarations are grouped by the statement their `**Paper: ...**` tag names. A LaTeX label such as
//! `lem:hubs` is not printed in the paper, so a group finds its statement through a paper header that names one
//! of its declarations, a tag that uses the printed number, or the quotes in its docstrings.

use crate::model::{AlignRow, DeclRecord, Flag, FlagKind, Statement, TagRole};
use crate::paper::normalize_text;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::Hash;

/// A group's best quote must score at least this for the group to align by quote.
const ALIGN_MIN: f64 = 0.5;
/// Statements within this of the best score tie with it.
const TIE: f64 = 0.05;
/// Share of the shorter text's opening that must recur at the opening of the longer for two statements to be one
/// statement printed twice (an introduction restating an appendix theorem). Restatements in vp-vnp score 1.0;
/// different statements with formulaic wording ("In the flat case, ... every circuit ...") reach 0.88.
const RESTATEMENT: f64 = 0.95;
/// Words of the shorter text compared, and how far into the longer they may sit (an introduction may lead in with
/// "Over every field k").
const OPENING_WORDS: usize = 20;
const LEAD_IN_WORDS: usize = 5;
/// A declaration's own quote scoring below this against its group's statement is flagged as a misquote.
const QUOTE_OK: f64 = 0.5;

/// The first quoted passage after the tag, straight or curly quotes.
fn quote_of(doc: &str) -> Option<&str> {
    let body = match doc.trim_start().strip_prefix("**Paper:") {
        Some(rest) => rest.split_once("**").map_or("", |(_, b)| b),
        None => doc,
    };
    for (open, close) in [('"', '"'), ('“', '”')] {
        if let Some(s) = body.find(open) {
            let rest = &body[s + open.len_utf8()..];
            if let Some(e) = rest.find(close) {
                return Some(&rest[..e]).filter(|q| !q.trim().is_empty());
            }
        }
    }
    None
}

/// Words of three or more letters of a normalized text; formulas drop out, since the PDF and a docstring render
/// them differently.
fn words(t: &str) -> Vec<&str> {
    t.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| w.len() >= 3).collect()
}

/// Share of `q`'s items that `t` contains, each item of `t` used once.
fn share<T: Eq + Hash>(q: &[T], t: &[T]) -> f64 {
    if q.is_empty() {
        return 0.0;
    }
    let mut left: HashMap<&T, usize> = HashMap::new();
    for x in t {
        *left.entry(x).or_default() += 1;
    }
    let hit = q
        .iter()
        .filter(|x| match left.get_mut(x) {
            Some(n) if *n > 0 => {
                *n -= 1;
                true
            }
            _ => false,
        })
        .count();
    hit as f64 / q.len() as f64
}

/// How much of a normalized quote a normalized text contains: the share of its words averaged with the share of
/// its word pairs, so that word order separates short quotes.
fn quote_score(quote: &str, text: &str) -> f64 {
    word_score(&words(quote), &words(text))
}

fn word_score(q: &[&str], t: &[&str]) -> f64 {
    if q.len() < 2 {
        return share(q, t);
    }
    (share(q, t) + share(&pairs(q), &pairs(t))) / 2.0
}

fn pairs<'a>(w: &[&'a str]) -> Vec<(&'a str, &'a str)> {
    w.windows(2).map(|p| (p[0], p[1])).collect()
}

/// One statement printed twice: the opening of the shorter text recurs at the opening of the longer, which may
/// add commentary after it.
fn restates(a: &str, b: &str) -> bool {
    let (wa, wb) = (words(a), words(b));
    let (s, l) = if wa.len() <= wb.len() { (wa, wb) } else { (wb, wa) };
    let n = s.len().min(OPENING_WORDS);
    n >= 5 && word_score(&s[..n], &l[..(n + LEAD_IN_WORDS).min(l.len())]) >= RESTATEMENT
}

fn header_matches<'a>(lean_name: &str, records: &'a [DeclRecord]) -> Vec<&'a DeclRecord> {
    let suffix = format!(".{lean_name}");
    records.iter().filter(|r| r.src.name == lean_name || r.src.name.ends_with(&suffix)).collect()
}

fn push_unique(v: &mut Vec<String>, name: &str) {
    if !v.iter().any(|n| n == name) {
        v.push(name.to_string());
    }
}

/// The row of statement `i`, created with `method` the first time; keeps the best score.
fn row_for<'a>(
    rows: &'a mut BTreeMap<usize, AlignRow>,
    statements: &[Statement],
    i: usize,
    method: &str,
    score: f64,
) -> &'a mut AlignRow {
    let r = rows.entry(i).or_insert_with(|| AlignRow {
        statement: statements[i].id.clone(),
        lean: Vec::new(),
        method: method.into(),
        score,
        parts: Vec::new(),
    });
    r.score = r.score.max(score);
    r
}

pub fn align(statements: &[Statement], records: &[DeclRecord]) -> (Vec<AlignRow>, Vec<Flag>) {
    let mut flags = Vec::new();
    let texts: Vec<String> = statements.iter().map(|s| normalize_text(&s.text)).collect();
    // Keyed by statement index, so rows come out in paper order.
    let mut rows: BTreeMap<usize, AlignRow> = BTreeMap::new();
    let mut header_of: HashMap<&str, usize> = HashMap::new();

    for (i, s) in statements.iter().enumerate() {
        let Some(name) = &s.header_lean_name else { continue };
        for r in header_matches(name, records) {
            header_of.insert(&r.src.name, i);
            push_unique(&mut row_for(&mut rows, statements, i, "header", 1.0).lean, &r.src.name);
        }
    }

    let mut groups: BTreeMap<(&str, &str), Vec<(&DeclRecord, TagRole)>> = BTreeMap::new();
    for r in records {
        if let Some((t, (kind, label))) = r.paper_tag.as_ref().and_then(|t| Some((t, t.refers_to.as_ref()?))) {
            groups.entry((kind.as_str(), label.as_str())).or_default().push((r, t.role));
        }
    }

    for ((kind, label), members) in &groups {
        let of_kind: Vec<usize> = (0..statements.len()).filter(|&i| statements[i].kind == *kind).collect();
        let quotes = |role: TagRole| -> Vec<(&DeclRecord, String)> {
            members
                .iter()
                .filter(|(_, r)| *r == role)
                .filter_map(|(d, _)| Some((*d, normalize_text(d.src.docstring.as_deref().and_then(quote_of)?))))
                .collect()
        };
        let mut qs = quotes(TagRole::Statement);
        if qs.is_empty() {
            qs = quotes(TagRole::Part);
        }

        let mut chosen: BTreeSet<usize> =
            members.iter().filter_map(|(d, _)| header_of.get(d.src.name.as_str()).copied()).collect();
        let mut by_number = None;
        if let Some(i) = of_kind.iter().copied().find(|&i| statements[i].number == *label) {
            by_number = Some(i);
            chosen.insert(i);
        }

        let mut by_quote: Vec<usize> = Vec::new();
        let mut best_quote = 0.0;
        let mut why_not = String::from("it has no quote, and no header names it");
        if !qs.is_empty() {
            let mut scored: Vec<(f64, usize)> = of_kind
                .iter()
                .map(|&i| (qs.iter().map(|(_, q)| quote_score(q, &texts[i])).fold(0.0, f64::max), i))
                .collect();
            scored.sort_by(|a, b| b.0.total_cmp(&a.0));
            match scored.first().copied() {
                Some((best, top)) if best >= ALIGN_MIN => {
                    let tied: Vec<usize> = scored.iter().filter(|(s, _)| *s >= best - TIE).map(|(_, i)| *i).collect();
                    if tied.iter().all(|&i| i == top || restates(&texts[i], &texts[top])) {
                        by_quote = tied;
                        best_quote = best;
                    } else {
                        let ids: Vec<&str> = tied.iter().map(|&i| statements[i].id.as_str()).collect();
                        why_not = format!("its quote fits {} equally", ids.join(", "));
                    }
                }
                Some((best, top)) => {
                    why_not = format!("its quote is closest to {} (score {best:.2})", statements[top].id);
                    for (d, _) in qs.iter().filter(|(d, _)| {
                        members.iter().any(|(m, r)| m.src.name == d.src.name && *r == TagRole::Statement)
                    }) {
                        flags.push(Flag::new(
                            FlagKind::Misquote,
                            Some(d.src.name.clone()),
                            None,
                            format!(
                                "the docstring's quote is not in the paper; the closest {kind} is {} (score {best:.2})",
                                statements[top].id
                            ),
                        ));
                    }
                }
                None => why_not = format!("the paper has no {kind} to compare its quote with"),
            }
        }
        chosen.extend(&by_quote);

        let named: Vec<&DeclRecord> =
            members.iter().filter(|(_, r)| *r == TagRole::Statement).map(|(d, _)| *d).collect();
        if chosen.is_empty() {
            let flagged = if named.is_empty() { vec![members[0].0] } else { named };
            for d in flagged {
                flags.push(Flag::new(
                    FlagKind::UnmatchedLeanTag,
                    Some(d.src.name.clone()),
                    None,
                    format!("tagged {kind} {label}, which matches no numbered statement of the paper: {why_not}"),
                ));
            }
            continue;
        }

        // The same statement printed again elsewhere (introduction and appendix) has the same formalization.
        let restatements: Vec<usize> = of_kind
            .iter()
            .copied()
            .filter(|i| !chosen.contains(i) && chosen.iter().any(|&c| restates(&texts[*i], &texts[c])))
            .collect();
        for &i in chosen.iter().chain(&restatements) {
            let (method, score) = if by_number == Some(i) {
                ("tag-number", 1.0)
            } else if by_quote.contains(&i) {
                ("docstring-quote", best_quote)
            } else if restatements.contains(&i) {
                ("restatement", if best_quote > 0.0 { best_quote } else { 1.0 })
            } else {
                ("header", 1.0)
            };
            let r = row_for(&mut rows, statements, i, method, score);
            for (d, role) in members {
                match role {
                    TagRole::Statement => push_unique(&mut r.lean, &d.src.name),
                    _ => push_unique(&mut r.parts, &d.src.name),
                }
            }
        }

        for (d, q) in &qs {
            let own = chosen.iter().map(|&i| quote_score(q, &texts[i])).fold(0.0, f64::max);
            if own < QUOTE_OK {
                let at = chosen.iter().map(|&i| statements[i].id.as_str()).collect::<Vec<_>>().join(", ");
                flags.push(Flag::new(
                    FlagKind::Misquote,
                    Some(d.src.name.clone()),
                    Some(statements[*chosen.iter().next().unwrap()].id.clone()),
                    format!("the docstring's quote matches {at} only in part (score {own:.2})"),
                ));
            }
        }
        if !by_quote.is_empty() {
            for d in &named {
                if let Some(&h) = header_of.get(d.src.name.as_str()).filter(|h| !by_quote.contains(h)) {
                    let quoted: Vec<&str> = by_quote.iter().map(|&i| statements[i].id.as_str()).collect();
                    flags.push(Flag::new(
                        FlagKind::HeaderNameMismatch,
                        Some(d.src.name.clone()),
                        Some(statements[h].id.clone()),
                        format!(
                            "the paper's header for {} names this theorem, but its docstring quotes {}",
                            statements[h].id,
                            quoted.join(", ")
                        ),
                    ));
                }
            }
        }
    }

    for (_, s) in statements.iter().enumerate().filter(|(i, s)| s.kind != "Display" && !rows.contains_key(i)) {
        flags.push(Flag::new(
            FlagKind::NoLeanCounterpart,
            None,
            Some(s.id.clone()),
            format!("no Lean declaration names or quotes {} (page {})", s.id, s.page),
        ));
    }
    (rows.into_values().collect(), flags)
}

/// Narrows Lean-side flags once statements are aligned. A standing hypothesis matters where a statement's
/// counterpart or a main theorem assumes it, not in the helper lemmas and proof steps that pass it along; a Paper
/// declaration off the main route that formalizes no statement or part is dead code.
pub fn scope_flags(flags: &mut Vec<Flag>, rows: &[AlignRow], roots: &[String]) {
    let mut stmt_of: HashMap<&str, &str> = HashMap::new();
    for r in rows {
        for d in r.lean.iter().chain(&r.parts) {
            stmt_of.entry(d.as_str()).or_insert(r.statement.as_str());
        }
    }
    let formalizes = |f: &Flag| f.decl.as_deref().and_then(|d| stmt_of.get(d).copied());
    // A step of a proof passing an assumption along is plumbing, like a helper lemma.
    let counterpart = |f: &Flag| f.decl.as_ref().is_some_and(|d| rows.iter().any(|r| r.lean.contains(d)));
    flags.retain(|f| {
        f.kind != FlagKind::StandingHypothesis || counterpart(f) || f.decl.as_ref().is_some_and(|d| roots.contains(d))
    });
    for f in flags.iter_mut() {
        match (f.kind, formalizes(f)) {
            (FlagKind::OffRoutePaper, None) => {
                f.kind = FlagKind::DeadCode;
                f.severity = FlagKind::DeadCode.severity();
                f.detail = "not used by the main theorems".into();
            }
            (FlagKind::StandingHypothesis | FlagKind::OffRoutePaper, Some(s)) if f.statement.is_none() => {
                f.statement = Some(s.to_string());
            }
            _ => {}
        }
    }
}

/// For each aligned statement, the other statements its Lean proof uses: along the route from its counterpart and
/// proof steps, through untagged declarations and proof steps (its own or another statement's), up to the first
/// counterpart of another statement.
pub fn statement_uses<'a>(
    rows: &'a [AlignRow],
    route_edges: &'a [(String, String)],
) -> HashMap<&'a str, BTreeSet<&'a str>> {
    let mut succ: HashMap<&str, Vec<&str>> = HashMap::new();
    for (x, y) in route_edges {
        succ.entry(x).or_default().push(y);
    }
    let mut counterpart_of: HashMap<&str, Vec<&str>> = HashMap::new();
    for r in rows {
        for l in &r.lean {
            counterpart_of.entry(l).or_default().push(&r.statement);
        }
    }
    rows.iter()
        .map(|row| {
            let mut used = BTreeSet::new();
            let mut seen = std::collections::HashSet::new();
            let mut stack: Vec<&str> = row
                .lean
                .iter()
                .chain(&row.parts)
                .flat_map(|d| succ.get(d.as_str()).into_iter().flatten().copied())
                .collect();
            while let Some(n) = stack.pop() {
                if !seen.insert(n) || row.lean.iter().any(|l| l == n) {
                    continue;
                }
                let others: Vec<&str> =
                    counterpart_of.get(n).into_iter().flatten().copied().filter(|s| *s != row.statement).collect();
                if others.is_empty() {
                    stack.extend(succ.get(n).into_iter().flatten().copied());
                } else {
                    used.extend(others);
                }
            }
            (row.statement.as_str(), used)
        })
        .collect()
}

pub fn paper_checks(
    statements: &[Statement],
    rows: &[AlignRow],
    route_edges: &[(String, String)],
    nat_lits: &HashMap<String, BTreeSet<u64>>,
) -> Vec<Flag> {
    let mut flags = Vec::new();
    let by_id: HashMap<&str, &Statement> = statements.iter().map(|s| (s.id.as_str(), s)).collect();
    let stmt_of: HashMap<&str, &str> =
        rows.iter().flat_map(|r| r.lean.iter().map(move |l| (l.as_str(), r.statement.as_str()))).collect();
    let uses = statement_uses(rows, route_edges);

    for row in rows {
        let Some(s) = by_id.get(row.statement.as_str()) else { continue };
        let first = row.lean.first().cloned();

        // shortcut: compares with the literals of the Lean statement only, not of the project definitions it
        // mentions; extend if the vp-vnp run shows constants hidden inside definitions.
        let lean_lits: BTreeSet<u64> =
            row.lean.iter().flat_map(|l| nat_lits.get(l).into_iter().flatten().copied()).collect();
        let missing: Vec<String> = s.constants.difference(&lean_lits).map(u64::to_string).collect();
        if !missing.is_empty() {
            let lean: Vec<String> = lean_lits.iter().map(u64::to_string).collect();
            flags.push(Flag::new(
                FlagKind::ConstantMismatch,
                first.clone(),
                Some(s.id.clone()),
                format!(
                    "paper states {}; the Lean statement's numerals are {{{}}}",
                    missing.join(", "),
                    lean.join(", ")
                ),
            ));
        }

        // Without a printed proof there is nothing to compare the Lean route with.
        if s.proof.trim().is_empty() {
            continue;
        }
        let used = &uses[row.statement.as_str()];
        for c in s.cites.iter().filter(|c| **c != s.id && !used.contains(c.as_str())) {
            let why = if stmt_of.values().any(|v| v == c) { "" } else { " (it has no Lean counterpart)" };
            flags.push(Flag::new(
                FlagKind::RouteCitedUnused,
                first.clone(),
                Some(s.id.clone()),
                format!("the printed proof cites {c}; the Lean proof does not use its counterpart{why}"),
            ));
        }
        for u in used.iter().filter(|u| !s.cites.iter().any(|c| c == *u)) {
            flags.push(Flag::new(
                FlagKind::RouteUsedUncited,
                first.clone(),
                Some(s.id.clone()),
                format!("the Lean proof uses {u}, which the printed proof does not cite"),
            ));
        }
    }
    flags
}

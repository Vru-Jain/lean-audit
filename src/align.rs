//! Maps numbered paper statements to Lean declarations, and compares the two sides mechanically: quotes,
//! constants, and which statements each proof relies on.

use crate::model::{AlignRow, DeclRecord, Flag, FlagKind, Statement};
use crate::paper::normalize_text;
use std::collections::{BTreeSet, HashMap};

/// Minimum similarity for a docstring quote to count as the paper's text.
const MATCH: f64 = 0.85;

/// The first quoted passage of a docstring, straight or curly quotes.
fn quote_of(doc: &str) -> Option<&str> {
    for (open, close) in [('"', '"'), ('“', '”')] {
        if let Some(s) = doc.find(open) {
            let rest = &doc[s + open.len_utf8()..];
            if let Some(e) = rest.find(close) {
                return Some(&rest[..e]).filter(|q| !q.trim().is_empty());
            }
        }
    }
    None
}

/// 1.0 when the quote occurs verbatim; otherwise similarity with the statement's opening of the same length,
/// which tolerates prose the parser attached after the statement.
fn similarity(quote: &str, text: &str) -> f64 {
    if text.contains(quote) {
        return 1.0;
    }
    let prefix: String = text.chars().take(quote.chars().count()).collect();
    strsim::normalized_levenshtein(quote, &prefix)
}

fn header_matches<'a>(lean_name: &str, records: &'a [DeclRecord]) -> Vec<&'a DeclRecord> {
    let suffix = format!(".{lean_name}");
    records.iter().filter(|r| r.src.name == lean_name || r.src.name.ends_with(&suffix)).collect()
}

pub fn align(statements: &[Statement], records: &[DeclRecord]) -> (Vec<AlignRow>, Vec<Flag>) {
    let mut flags = Vec::new();
    let mut rows: HashMap<&str, AlignRow> = HashMap::new();
    let mut header_of: HashMap<&str, &str> = HashMap::new();

    for s in statements {
        let Some(name) = &s.header_lean_name else { continue };
        let found = header_matches(name, records);
        if found.is_empty() {
            continue;
        }
        for r in &found {
            header_of.insert(r.src.name.as_str(), s.id.as_str());
        }
        rows.insert(
            &s.id,
            AlignRow {
                statement: s.id.clone(),
                lean: found.iter().map(|r| r.src.name.clone()).collect(),
                method: "header".into(),
                score: 1.0,
            },
        );
    }

    let texts: Vec<String> = statements.iter().map(|s| normalize_text(&s.text)).collect();
    for r in records {
        let Some((tag_kind, _)) = &r.paper_tag else { continue };
        let Some(q) = r.src.docstring.as_deref().and_then(quote_of) else { continue };
        let q = normalize_text(q);
        let best = statements
            .iter()
            .zip(&texts)
            .filter(|(s, _)| &s.kind == tag_kind)
            .map(|(s, t)| (s, similarity(&q, t)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        match best {
            Some((s, score)) if score >= MATCH => {
                if let Some(h) = header_of.get(r.src.name.as_str()).filter(|h| **h != s.id) {
                    flags.push(Flag::new(
                        FlagKind::HeaderNameMismatch,
                        Some(r.src.name.clone()),
                        Some(s.id.clone()),
                        format!("the paper's header for {h} names this theorem, but its docstring quotes {}", s.id),
                    ));
                }
                let row = rows.entry(&s.id).or_insert_with(|| AlignRow {
                    statement: s.id.clone(),
                    lean: Vec::new(),
                    method: "docstring-quote".into(),
                    score,
                });
                if !row.lean.contains(&r.src.name) {
                    row.lean.push(r.src.name.clone());
                }
                row.score = row.score.max(score);
            }
            other => {
                let detail = match other {
                    Some((s, score)) => format!("closest {} statement is {} (similarity {score:.2})", tag_kind, s.id),
                    None => format!("the paper has no {tag_kind} to compare with"),
                };
                flags.push(Flag::new(
                    FlagKind::Misquote,
                    Some(r.src.name.clone()),
                    None,
                    format!("the docstring's quote is not in the paper; {detail}"),
                ));
            }
        }
    }

    let aligned: BTreeSet<&str> = rows.values().flat_map(|r| r.lean.iter().map(String::as_str)).collect();
    for r in records.iter().filter(|r| r.paper_tag.is_some() && !aligned.contains(r.src.name.as_str())) {
        let (kind, label) = r.paper_tag.as_ref().unwrap();
        flags.push(Flag::new(
            FlagKind::UnmatchedLeanTag,
            Some(r.src.name.clone()),
            None,
            format!("tagged {kind} {label} but matches no numbered statement of the paper"),
        ));
    }
    for s in statements.iter().filter(|s| s.kind != "Display" && !rows.contains_key(s.id.as_str())) {
        flags.push(Flag::new(
            FlagKind::NoLeanCounterpart,
            None,
            Some(s.id.clone()),
            format!("no Lean declaration names or quotes {} (page {})", s.id, s.page),
        ));
    }

    let ordered = statements.iter().filter_map(|s| rows.remove(s.id.as_str())).collect();
    (ordered, flags)
}

pub fn paper_checks(
    statements: &[Statement],
    rows: &[AlignRow],
    records: &[DeclRecord],
    route_edges: &[(String, String)],
    nat_lits: &HashMap<String, BTreeSet<u64>>,
) -> Vec<Flag> {
    let mut flags = Vec::new();
    let by_id: HashMap<&str, &Statement> = statements.iter().map(|s| (s.id.as_str(), s)).collect();
    let stmt_of: HashMap<&str, &str> =
        rows.iter().flat_map(|r| r.lean.iter().map(move |l| (l.as_str(), r.statement.as_str()))).collect();
    let known: BTreeSet<&str> = records.iter().map(|r| r.src.name.as_str()).collect();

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
        let used: BTreeSet<&str> = route_edges
            .iter()
            .filter(|(a, b)| row.lean.contains(a) && known.contains(b.as_str()))
            .filter_map(|(_, b)| stmt_of.get(b.as_str()).copied())
            .filter(|u| *u != s.id)
            .collect();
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

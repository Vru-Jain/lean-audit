//! Scores an audit against an answer key (for vp-vnp, transcribed from the paper's Appendix Q). This is the
//! only module that reads the answer key.

use crate::model::{Audit, BenchScores, Flag, FlagKind};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

#[derive(Deserialize)]
struct Key {
    #[serde(default)]
    off_route: Vec<String>,
    #[serde(default)]
    table3: Vec<KeyRow>,
    #[serde(default)]
    difference: Vec<Item>,
    #[serde(default)]
    route: Vec<Item>,
}

#[derive(Deserialize)]
struct KeyRow {
    statement: String,
    lean: Vec<String>,
}

#[derive(Deserialize)]
struct Item {
    id: String,
    statements: Vec<String>,
    catchable: bool,
    #[serde(default = "route_check")]
    check: String,
}

fn route_check() -> String {
    "route".into()
}

fn kinds(check: &str) -> Result<&'static [FlagKind]> {
    Ok(match check {
        "constant" => &[FlagKind::ConstantMismatch],
        "standing_hypothesis" => &[FlagKind::StandingHypothesis],
        "universe" => &[FlagKind::UniverseRestricted],
        "route" => &[FlagKind::RouteCitedUnused, FlagKind::RouteUsedUncited],
        "no_counterpart" => &[FlagKind::NoLeanCounterpart],
        "dead_code" => &[FlagKind::DeadCode, FlagKind::OffRoutePaper],
        "none" => &[],
        other => bail!("unknown check {other:?} in answer key"),
    })
}

/// The statements a flag concerns: its own, plus those its declaration is aligned to.
fn flag_statements<'a>(f: &'a Flag, stmt_of: &HashMap<&'a str, Vec<&'a str>>) -> Vec<&'a str> {
    let mut v: Vec<&str> = f.statement.iter().map(String::as_str).collect();
    if let Some(d) = &f.decl {
        v.extend(stmt_of.get(d.as_str()).into_iter().flatten());
    }
    v
}

/// Lean names in Table 3 are printed without this prefix.
const TABLE3_PREFIX: &str = "Paper.";

pub fn score(audit: &Audit, key: &Path) -> Result<BenchScores> {
    let key: Key = toml::from_str(&std::fs::read_to_string(key).with_context(|| format!("reading {}", key.display()))?)
        .context("parsing answer key")?;

    let key_pairs: BTreeSet<(String, String)> = key
        .table3
        .iter()
        .flat_map(|r| r.lean.iter().map(|l| (r.statement.clone(), format!("{TABLE3_PREFIX}{l}"))))
        .collect();
    let key_statements: BTreeSet<&str> = key.table3.iter().map(|r| r.statement.as_str()).collect();
    let tool_pairs: BTreeSet<(String, String)> = audit
        .alignment
        .iter()
        .filter(|r| key_statements.contains(r.statement.as_str()))
        .flat_map(|r| r.lean.iter().map(|l| (r.statement.clone(), l.clone())))
        .collect();
    let hit = tool_pairs.intersection(&key_pairs).count() as f64;
    let ratio = |n: usize| if n == 0 { 0.0 } else { hit / n as f64 };

    let stmt_of: HashMap<&str, Vec<&str>> = audit.alignment.iter().fold(HashMap::new(), |mut m, r| {
        for l in &r.lean {
            m.entry(l.as_str()).or_insert_with(Vec::new).push(r.statement.as_str());
        }
        m
    });
    let caught = |item: &Item| -> Result<bool> {
        let ks = kinds(&item.check)?;
        Ok(audit.flags.iter().filter(|f| ks.contains(&f.kind)).any(|f| {
            item.statements.is_empty()
                || flag_statements(f, &stmt_of).iter().any(|s| item.statements.iter().any(|i| i == s))
                || item.statements.iter().any(|s| f.detail.contains(s.as_str()))
        }))
    };
    let tally = |items: &[Item]| -> Result<(u32, u32)> {
        let mut c = (0, 0);
        for i in items.iter().filter(|i| i.catchable) {
            c.1 += 1;
            c.0 += caught(i)? as u32;
        }
        Ok(c)
    };

    let off_found = key
        .off_route
        .iter()
        .filter(|s| {
            audit
                .flags
                .iter()
                .filter(|f| f.kind == FlagKind::OffRoutePaper)
                .any(|f| flag_statements(f, &stmt_of).contains(&s.as_str()))
        })
        .count() as u32;

    Ok(BenchScores {
        align_precision: ratio(tool_pairs.len()),
        align_recall: ratio(key_pairs.len()),
        differences_caught: tally(&key.difference)?,
        routes_caught: tally(&key.route)?,
        off_route_found: (off_found, key.off_route.len() as u32),
        uncatchable: key.difference.iter().chain(&key.route).filter(|i| !i.catchable).map(|i| i.id.clone()).collect(),
    })
}

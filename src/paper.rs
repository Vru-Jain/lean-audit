//! Numbered statements, their printed proofs, citations and constants, from the paper's text.

use crate::model::Statement;
use anyhow::{anyhow, bail, Context, Result};
use regex::Regex;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

const KINDS: &str = "Definition|Lemma|Proposition|Theorem|Corollary|Remark";
const NUM: &str = r"[A-Z]\.\d+|\d+\.\d+";

static HEADER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^({KINDS}) ({NUM})(?: \(([^)]*)\))?\.(?:\s+(.*))?$")).unwrap());
static DISPLAY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*?)\s*\(([A-Z]\.\d+)\)\s*$").unwrap());
static CITE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"\b({KINDS})s?\s+((?:{NUM})(?:(?:,\s*and\s+|,\s*|\s+and\s+)(?:{NUM}))*)")).unwrap()
});
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(NUM).unwrap());
static INTEGER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d+\b").unwrap());
static LEAN_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z][\w.']*_[\w.']*$").unwrap());

pub fn read_pages(pdf: Option<&Path>, text: Option<&Path>) -> Result<Vec<String>> {
    if let Some(t) = text {
        let s = std::fs::read_to_string(t).with_context(|| format!("reading {}", t.display()))?;
        return Ok(s.split('\u{c}').map(String::from).collect());
    }
    if let Some(p) = pdf {
        // A PDF parser bug must not take the whole audit down; report it and point to --paper-text.
        let read = std::panic::catch_unwind(|| -> Result<Vec<String>> {
            let doc = pdf_oxide::PdfDocument::open(p).map_err(|e| anyhow!("{e}"))?;
            let n = doc.page_count().map_err(|e| anyhow!("{e}"))?;
            (0..n).map(|i| doc.extract_text(i).map_err(|e| anyhow!("page {}: {e}", i + 1))).collect()
        });
        return match read {
            Ok(r) => {
                r.with_context(|| format!("reading {}; pass --paper-text with extracted text instead", p.display()))
            }
            Err(_) => bail!("the PDF parser failed on {}; pass --paper-text with extracted text instead", p.display()),
        };
    }
    bail!("no paper given: pass a PDF or a text file")
}

/// Joins line-break hyphenation, applies NFKC (math italic letters, ligatures), lowercases, collapses
/// whitespace.
pub fn normalize_text(s: &str) -> String {
    let lines: Vec<&str> = s.lines().collect();
    join_lines(&lines).nfkc().collect::<String>().to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn join_lines(lines: &[&str]) -> String {
    let mut out = String::new();
    for l in lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty()) {
        if out.ends_with('-') && l.starts_with(|c: char| c.is_lowercase()) {
            out.pop();
        } else if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(l);
    }
    out
}

/// A page's first line is a running head when it is short and carries the page number.
fn strip_running_head(page_no: usize, page: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = page.lines().collect();
    if let Some(i) = lines.iter().position(|l| !l.trim().is_empty()) {
        let words: Vec<&str> = lines[i].split_whitespace().collect();
        if words.len() <= 8 && words.contains(&page_no.to_string().as_str()) {
            lines.remove(i);
        }
    }
    lines
}

fn cites_in(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in CITE.captures_iter(text) {
        for n in NUMBER.find_iter(&c[2]) {
            let id = format!("{} {}", &c[1], n.as_str());
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

fn constants_in(text: &str) -> BTreeSet<u64> {
    let without_refs = CITE.replace_all(text, " ");
    INTEGER.find_iter(&without_refs).filter_map(|m| m.as_str().parse().ok()).collect()
}

struct Draft<'a> {
    /// Slot reserved in the output when the header was seen, so displays inside it keep paper order.
    slot: usize,
    st: Statement,
    text: Vec<&'a str>,
    proof: Vec<&'a str>,
    in_proof: bool,
}

impl Draft<'_> {
    fn finish(self) -> Statement {
        let mut st = self.st;
        st.text = join_lines(&self.text);
        st.proof = join_lines(&self.proof);
        st.cites = cites_in(&st.proof);
        if st.kind != "Display" {
            st.constants = constants_in(&st.text);
        }
        st
    }
}

fn statement(kind: &str, number: &str, page: u32) -> Statement {
    let id = if kind == "Display" { format!("Display ({number})") } else { format!("{kind} {number}") };
    Statement {
        id,
        kind: kind.to_string(),
        number: number.to_string(),
        title: None,
        header_lean_name: None,
        text: String::new(),
        proof: String::new(),
        page,
        cites: Vec::new(),
        constants: BTreeSet::new(),
    }
}

/// Parses every numbered statement and numbered display before `Appendix <answer_key_appendix>.`.
pub fn parse_statements(pages: &[String], answer_key_appendix: &str) -> Vec<Statement> {
    let stop = format!("Appendix {answer_key_appendix}.");
    let mut out = Vec::new();
    let mut cur: Option<Draft> = None;
    'pages: for (i, page) in pages.iter().enumerate() {
        for line in strip_running_head(i + 1, page) {
            let t = line.trim();
            if t.starts_with(&stop) {
                break 'pages;
            }
            if let Some(h) = HEADER.captures(t) {
                if let Some(d) = cur.take() {
                    let slot = d.slot;
                    out[slot] = d.finish();
                }
                let mut st = statement(&h[1], &h[2], i as u32 + 1);
                if let Some(paren) = h.get(3) {
                    let parts: Vec<&str> = paren.as_str().split(';').map(str::trim).collect();
                    if let Some(last) = parts.last().filter(|p| LEAN_NAME.is_match(p)) {
                        st.header_lean_name = Some(last.to_string());
                    }
                    st.title = parts.first().filter(|p| !LEAN_NAME.is_match(p)).map(|p| p.to_string());
                }
                let rest = h.get(4).map_or("", |m| m.as_str());
                out.push(st.clone());
                cur = Some(Draft { slot: out.len() - 1, st, text: vec![rest], proof: Vec::new(), in_proof: false });
                continue;
            }
            if let Some(d) = cur.as_mut() {
                if let Some(rest) = t.strip_prefix("Proof.") {
                    d.in_proof = true;
                    d.proof.push(rest);
                } else if d.in_proof {
                    d.proof.push(line);
                } else {
                    d.text.push(line);
                }
            }
            if let Some(m) = DISPLAY.captures(t) {
                let mut st = statement("Display", &m[2], i as u32 + 1);
                st.text = m[1].trim().to_string();
                out.push(st);
            }
        }
    }
    if let Some(d) = cur {
        let slot = d.slot;
        out[slot] = d.finish();
    }
    out
}

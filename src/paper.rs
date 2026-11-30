//! Numbered statements, their printed proofs, citations and constants, from the paper's text.

use crate::model::Statement;
use anyhow::{anyhow, bail, Context, Result};
use regex::Regex;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

const KINDS: &str = "Definition|Lemma|Proposition|Theorem|Corollary|Remark";
const NUM: &str = r"[A-Z]\.\d+|\d+\.\d+";

/// A title may hold one level of parentheses: "(standard facts on CAT(0) spaces)". One stray symbol may sit
/// between the title and its period, where the PDF places the radical of a formula on the same line.
static HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^({KINDS}) ({NUM})(?: \(((?:[^()]|\([^()]*\))*)\)[^\w\s.]?)?\s?\.(?:\s+(.*))?$")).unwrap()
});
/// Lines after which a statement's text has ended: a formalization note, or a subsection heading ("F.2. Windows").
static TEXT_END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:Formalization note\.|(?:[A-Z]|\d+)\.\d+\.\s+\p{Lu})").unwrap());
/// shortcut: a statement's text ends at the next header, "Proof." or a TEXT_END line, else after this many
/// words; commentary set between a statement and its proof stays attached until then.
const MAX_STATEMENT_WORDS: usize = 400;
static DISPLAY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*?)\s*\(([A-Z]\.\d+)\)\s*$").unwrap());
/// Some displays come out with the number first: "(F.1) |z, Pz| ≤ ...".
static DISPLAY_LEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\(([A-Z]\.\d+)\)\s+(.+)$").unwrap());
static CITE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"\b({KINDS})s?\s+((?:{NUM})(?:(?:,\s*and\s+|,\s*|\s+and\s+)(?:{NUM}))*)")).unwrap()
});
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(NUM).unwrap());
static INTEGER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d+\b").unwrap());
static LEAN_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z][\w.']*_[\w.']*$").unwrap());

/// A run of text on a page, in PDF coordinates (`y` grows upward).
pub struct Span {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub size: f32,
}

/// The page's lines in reading order. pdf_oxide's own text keeps content-stream order, which on this kind of
/// paper puts a statement's second line before its header. Runs whose vertical centres lie within half an em of
/// the line's largest run share a line (so sub- and superscripts stay on theirs); lines go top to bottom, runs
/// left to right, with a space where the gap is wider than 0.15 em.
pub fn page_text(mut spans: Vec<Span>) -> String {
    let mid = |s: &Span| s.y + s.height / 2.0;
    spans.retain(|s| !s.text.trim().is_empty());
    spans.sort_by(|a, b| mid(b).total_cmp(&mid(a)));
    let mut lines: Vec<(f32, f32, Vec<Span>)> = Vec::new();
    for s in spans {
        let m = mid(&s);
        match lines.last_mut() {
            Some((c, size, l)) if (*c - m).abs() <= 0.5 * size.max(s.size) => {
                if s.size > *size {
                    (*c, *size) = (m, s.size);
                }
                l.push(s);
            }
            _ => lines.push((m, s.size, vec![s])),
        }
    }
    let mut out = String::new();
    for (_, _, mut l) in lines {
        l.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut line = String::new();
        let mut end: Option<f32> = None;
        for s in l {
            if end.is_some_and(|e| s.x - e > 0.15 * s.size) && !line.ends_with(' ') {
                line.push(' ');
            }
            line.push_str(&s.text);
            end = Some(s.x + s.width);
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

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
            (0..n)
                .map(|i| {
                    let spans = doc.extract_spans(i).map_err(|e| anyhow!("page {}: {e}", i + 1))?;
                    Ok(page_text(
                        spans
                            .into_iter()
                            .map(|s| Span {
                                text: s.text,
                                x: s.bbox.x,
                                y: s.bbox.y,
                                width: s.bbox.width,
                                height: s.bbox.height,
                                size: s.font_size,
                            })
                            .collect(),
                    ))
                })
                .collect()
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
    slash_after_base(&join_lines(&lines))
        .nfkc()
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// PDFs draw "≠" as a long solidus (U+0338) followed by "="; a solidus that opens a word moves after the
/// character it overlays, so NFKC composes the pair.
fn slash_after_base(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pending = false;
    let mut prev = ' ';
    for c in s.chars() {
        if c == '\u{338}' && prev.is_whitespace() {
            pending = true;
            continue;
        }
        out.push(c);
        if pending {
            out.push('\u{338}');
            pending = false;
        }
        prev = c;
    }
    out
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

/// A page's first line, when it is short enough to be a running head.
fn head_candidate(page: &str) -> Option<Vec<&str>> {
    let words: Vec<&str> = page.lines().find(|l| !l.trim().is_empty())?.split_whitespace().collect();
    (words.len() <= 8).then_some(words)
}

/// Printed page number minus physical page number. It is 0 unless one other difference beats every rival and is
/// seen on at least two pages and a quarter of them, so a few numbered captions are not taken for running heads.
fn page_offset(pages: &[String]) -> i64 {
    let mut votes: HashMap<i64, usize> = HashMap::new();
    for (i, page) in pages.iter().enumerate() {
        let nums: HashSet<i64> = head_candidate(page).into_iter().flatten().filter_map(|w| w.parse().ok()).collect();
        for n in nums {
            *votes.entry(n - (i as i64 + 1)).or_default() += 1;
        }
    }
    let most = votes.values().copied().max().unwrap_or(0);
    let mut winners = votes.iter().filter(|&(_, &n)| n == most).map(|(&k, _)| k);
    match (winners.next(), winners.next()) {
        (Some(k), None) if most >= 2 && most * 4 >= pages.len() => k,
        _ => 0,
    }
}

/// A page's first line is a running head when it is short and carries the page's printed number.
fn strip_running_head(printed_no: i64, page: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = page.lines().collect();
    if head_candidate(page).is_some_and(|w| w.contains(&printed_no.to_string().as_str())) {
        let i = lines.iter().position(|l| !l.trim().is_empty()).expect("a head candidate has a first line");
        lines.remove(i);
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
    text_closed: bool,
    proof_closed: bool,
}

impl Draft<'_> {
    fn finish(self) -> Statement {
        let mut st = self.st;
        st.text = join_lines(&self.text);
        if st.text.split_whitespace().nth(MAX_STATEMENT_WORDS).is_some() {
            st.text = st.text.split_whitespace().take(MAX_STATEMENT_WORDS).collect::<Vec<_>>().join(" ");
        }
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

/// Parses every numbered statement and numbered display; with `stop_at`, only those before `Appendix <stop_at>.`.
pub fn parse_statements(pages: &[String], stop_at: Option<&str>) -> Vec<Statement> {
    let stop = stop_at.map(|a| format!("Appendix {a}."));
    let mut out = Vec::new();
    let mut cur: Option<Draft> = None;
    // A statement is printed once; a later line that looks like its header is a reference that wrapped.
    let mut seen = HashSet::new();
    let offset = page_offset(pages);
    'pages: for (i, page) in pages.iter().enumerate() {
        for line in strip_running_head(i as i64 + 1 + offset, page) {
            let t = line.trim();
            if stop.as_deref().is_some_and(|s| t.starts_with(s)) {
                break 'pages;
            }
            if let Some(h) = HEADER.captures(t).filter(|h| seen.insert(format!("{} {}", &h[1], &h[2]))) {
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
                cur = Some(Draft {
                    slot: out.len() - 1,
                    st,
                    text: vec![rest],
                    proof: Vec::new(),
                    in_proof: false,
                    text_closed: false,
                    proof_closed: false,
                });
                continue;
            }
            if let Some(d) = cur.as_mut() {
                let proof_line = t.strip_prefix("Proof.").filter(|_| !d.in_proof);
                if proof_line.is_some() || (d.in_proof && !d.proof_closed) {
                    d.in_proof = true;
                    let l = proof_line.unwrap_or(line);
                    // The end mark closes the proof; prose after it belongs to no statement.
                    match l.find('□') {
                        Some(e) => {
                            d.proof.push(&l[..e]);
                            d.proof_closed = true;
                        }
                        None => d.proof.push(l),
                    }
                } else if !d.in_proof && !d.text_closed {
                    if TEXT_END.is_match(t) {
                        d.text_closed = true;
                    } else {
                        d.text.push(line);
                    }
                }
            }
            let display = DISPLAY
                .captures(t)
                .map(|m| (m[2].to_string(), m[1].trim().to_string()))
                .or_else(|| DISPLAY_LEAD.captures(t).map(|m| (m[1].to_string(), m[2].trim().to_string())));
            if let Some((number, text)) = display.filter(|(n, _)| seen.insert(format!("Display ({n})"))) {
                let mut st = statement("Display", &number, i as u32 + 1);
                st.text = text;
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

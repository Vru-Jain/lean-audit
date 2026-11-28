use lean_audit::cli::{analyze, AnalyzeArgs};
use lean_audit::report::render;
use scraper::{ElementRef, Html, Selector};
use std::path::PathBuf;
use std::sync::OnceLock;

const SOURCES: [&str; 5] = ["paper", "lean-source", "lean-docstring", "mathlib-docstring", "computed"];
const VIEWS: [&str; 5] = ["verdict", "flags", "paper-map", "route", "decl"];

fn html() -> &'static str {
    static H: OnceLock<String> = OnceLock::new();
    H.get_or_init(|| {
        let dir = PathBuf::from("fixtures/slop");
        let built = dir.join(".lake/build/lib/lean/Slop.ilean");
        if !built.exists() {
            std::fs::create_dir_all(built.parent().unwrap()).unwrap();
            std::fs::copy("tests/fixtures/slop/Slop.ilean", &built).unwrap();
        }
        let audit = analyze(&AnalyzeArgs {
            dir: dir.clone(),
            export: Some("tests/fixtures/slop/export.ndjson".into()),
            paper_text: Some(dir.join("paper.txt")),
            ..Default::default()
        })
        .unwrap();
        render(&audit)
    })
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).unwrap()
}

/// The nearest ancestor-or-self `data-source` of each non-blank text node under `root`.
fn text_sources(root: ElementRef) -> Vec<(String, Option<String>)> {
    root.descendants()
        .filter_map(|n| n.value().as_text().map(|t| (n, t.trim().to_string())))
        .filter(|(_, t)| !t.is_empty())
        .map(|(n, t)| {
            let src = n
                .ancestors()
                .filter_map(ElementRef::wrap)
                .find_map(|e| e.value().attr("data-source").map(String::from));
            (t, src)
        })
        .collect()
}

#[test]
fn all_five_views_exist() {
    let doc = Html::parse_document(html());
    for v in VIEWS {
        assert!(doc.select(&sel(&format!("#{v}"))).next().is_some(), "missing #{v}");
    }
}

#[test]
fn every_text_node_has_a_known_source() {
    let doc = Html::parse_document(html());
    for v in VIEWS {
        let root = doc.select(&sel(&format!("#{v}"))).next().unwrap();
        for (text, src) in text_sources(root) {
            let src = src.unwrap_or_else(|| panic!("no data-source for {text:?} in #{v}"));
            assert!(SOURCES.contains(&src.as_str()), "unknown source {src} for {text:?}");
        }
    }
    for e in doc.select(&sel("[data-source]")) {
        assert!(SOURCES.contains(&e.value().attr("data-source").unwrap()));
    }
}

fn source_of(doc: &Html, needle: &str) -> String {
    let body = doc.select(&sel("body")).next().unwrap();
    text_sources(body)
        .into_iter()
        .find(|(t, _)| t.contains(needle))
        .and_then(|(_, s)| s)
        .unwrap_or_else(|| panic!("{needle:?} not rendered"))
}

#[test]
fn quoted_text_carries_its_source() {
    let doc = Html::parse_document(html());
    assert_eq!(source_of(&doc, "Every natural number equals itself."), "paper");
    assert_eq!(source_of(&doc, "theorem lem_bound : 14 ≤ 14"), "lean-source");
    assert_eq!(source_of(&doc, "| 0 => 1"), "lean-source", "trusted surface printed in full");
}

#[test]
fn self_contained() {
    let h = html();
    for banned in ["<script src", "<link rel=\"stylesheet\"", "@import", "url(http"] {
        assert!(!h.contains(banned), "found {banned}");
    }
    assert_eq!(h.matches("data:font/woff2;base64,").count(), 3, "three embedded fonts");
}

#[test]
fn critical_flags_come_first() {
    let doc = Html::parse_document(html());
    let sev: Vec<&str> =
        doc.select(&sel("#flags [data-severity]")).filter_map(|e| e.value().attr("data-severity")).collect();
    let first_high = sev.iter().position(|s| *s == "High").expect("a High flag");
    let last_critical = sev.iter().rposition(|s| *s == "Critical").expect("a Critical flag");
    assert!(last_critical < first_high, "{sev:?}");
}

#[test]
fn unaligned_statements_say_so() {
    let doc = Html::parse_document(html());
    let card = doc.select(&sel("#paper-map [data-statement=\"Lemma A.3\"]")).next().expect("A.3 card");
    assert!(card.text().collect::<String>().contains("No Lean counterpart"));
}

#[test]
fn no_em_dashes_in_tool_text() {
    assert!(!html().contains('—'));
}

#[test]
fn statement_parts_are_listed_under_its_declarations() {
    let dir = PathBuf::from("fixtures/slop");
    let mut audit = analyze(&AnalyzeArgs {
        dir: dir.clone(),
        export: Some("tests/fixtures/slop/export.ndjson".into()),
        paper_text: Some(dir.join("paper.txt")),
        ..Default::default()
    })
    .unwrap();
    let row = audit.alignment.iter_mut().find(|r| r.statement == "Lemma A.2").unwrap();
    row.parts.push("Slop.lem_base".into());
    let doc = Html::parse_document(&render(&audit));
    let card = doc.select(&sel(r#"article[data-statement="Lemma A.2"]"#)).next().unwrap();
    let links: Vec<String> = card.select(&sel("details.parts a.dname")).map(|a| a.text().collect()).collect();
    assert_eq!(links, ["Slop.lem_base"]);
}

#[test]
fn binders_read_as_written() {
    use lean_audit::kernel::{Binder, Use};
    use lean_audit::report::binder_line;
    let b = |name: &str, used, head: Option<&str>| Binder {
        name: name.into(),
        used,
        is_prop: None,
        type_head: head.map(String::from),
    };
    assert_eq!(binder_line(&b("inst._@.Paper.Fields.1._hygCtx._hyg.3", Use::Unused, Some("Field"))), "[Field]");
    assert_eq!(binder_line(&b("F", Use::Used, None)), "F");
    assert_eq!(binder_line(&b("_hY", Use::Unused, Some("LE.le"))), "_hY : LE.le");
    assert_eq!(binder_line(&b("h", Use::Unused, Some("LT.lt"))), "h : LT.lt, unused");
}

fn slop_audit() -> lean_audit::model::Audit {
    let dir = PathBuf::from("fixtures/slop");
    analyze(&AnalyzeArgs {
        dir: dir.clone(),
        export: Some("tests/fixtures/slop/export.ndjson".into()),
        paper_text: Some(dir.join("paper.txt")),
        ..Default::default()
    })
    .unwrap()
}

#[test]
fn a_display_without_lean_is_not_marked_high() {
    let mut audit = slop_audit();
    let mut d = audit.statements[0].clone();
    (d.id, d.kind, d.number) = ("Display (A.9)".into(), "Display".into(), "A.9".into());
    audit.statements.push(d);
    let doc = Html::parse_document(&render(&audit));
    let card = doc.select(&sel(r#"article[data-statement="Display (A.9)"]"#)).next().unwrap();
    assert_eq!(card.select(&sel(".sev-High")).count(), 0);
}

#[test]
fn a_route_root_without_a_statement_shows_its_name_once() {
    let mut audit = slop_audit();
    audit.alignment.retain(|r| !r.lean.contains(&"Slop.thm_main".to_string()));
    let doc = Html::parse_document(&render(&audit));
    let s = doc.select(&sel("#route summary")).next().unwrap();
    assert_eq!(s.text().collect::<String>().matches("Slop.thm_main").count(), 1, "{}", s.html());
}

mod common;

#[test]
fn without_a_paper_the_report_says_so() {
    let audit = analyze(&AnalyzeArgs {
        dir: common::plain_dir(),
        export: Some("tests/fixtures/plain/export.ndjson".into()),
        ..Default::default()
    })
    .unwrap();
    let doc = Html::parse_document(&render(&audit));
    let map: String = doc.select(&sel("#paper-map")).next().unwrap().text().collect();
    assert!(map.contains("No paper was given"), "{map}");
    assert_eq!(doc.select(&sel("#paper-map article.st")).count(), 0);
}

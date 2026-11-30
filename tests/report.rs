use lean_audit::cli::{analyze, AnalyzeArgs};
use lean_audit::report::render;
use scraper::{ElementRef, Html, Selector};
use std::path::PathBuf;
use std::sync::OnceLock;

const SOURCES: [&str; 5] = ["paper", "lean-source", "lean-docstring", "mathlib-docstring", "computed"];
const VIEWS: [&str; 6] = ["claim", "definitions", "map", "claims", "flags", "decl"];

fn html() -> &'static str {
    static H: OnceLock<String> = OnceLock::new();
    H.get_or_init(|| {
        let dir = PathBuf::from("fixtures/slop");
        common::place_built("slop", "Slop.ilean");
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
    let card = doc.select(&sel("#claims [data-statement=\"Lemma A.3\"]")).next().expect("A.3 card");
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
    let dir = common::slop_dir();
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
    let card = doc.select(&sel(r#"[data-statement="Display (A.9)"]"#)).next().unwrap();
    assert_eq!(card.select(&sel(".sev-High")).count(), 0);
}

#[test]
fn a_main_theorem_without_a_statement_is_named_once_on_the_map() {
    let mut audit = slop_audit();
    audit.alignment.retain(|r| !r.lean.contains(&"Slop.thm_main".to_string()));
    let doc = Html::parse_document(&render(&audit));
    let n = doc.select(&sel(r#"#map [data-node="Slop.thm_main"]"#)).next().expect("main theorem node");
    assert_eq!(n.text().collect::<String>().matches("thm_main").count(), 1, "{}", n.html());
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
    let claims: String = doc.select(&sel("#claims")).next().unwrap().text().collect();
    assert!(claims.contains("No paper was given"), "{claims}");
    assert_eq!(doc.select(&sel("#claims article.st")).count(), 0);
    // The map still shows how the main theorems are proved, through the documented theorems.
    let nodes: Vec<&str> = doc.select(&sel("#map [data-node]")).filter_map(|e| e.value().attr("data-node")).collect();
    assert!(nodes.contains(&"Plain.main") && nodes.contains(&"Plain.double_le"), "{nodes:?}");
    // Step four points at the map instead of a paper.
    let step4 = doc.select(&sel("#claim ol.steps > li")).nth(3).unwrap();
    assert_eq!(step4.select(&sel("a")).next().unwrap().value().attr("href"), Some("#map"));
    assert!(step4.text().collect::<String>().contains("on the claim map"), "{}", step4.html());
}

#[test]
fn four_guarantee_steps_with_their_results() {
    let doc = Html::parse_document(html());
    let steps: Vec<ElementRef> = doc.select(&sel("#claim ol.steps > li")).collect();
    assert_eq!(steps.len(), 4);
    // The slop fixture uses sorry, native_decide and an axiom of its own.
    assert_eq!(steps[0].value().attr("data-status"), Some("bad"), "the main theorem rests on sorry");
    assert!(steps[0].text().collect::<String>().contains("sorry"), "{}", steps[0].html());
    assert_eq!(steps[1].value().attr("data-status"), Some("bad"));
    assert!(steps[1].text().collect::<String>().contains("sorryAx"));
    assert_eq!(steps[2].value().attr("data-status"), Some("check"));
    let hrefs: Vec<&str> = doc.select(&sel("#claim ol.steps a")).filter_map(|a| a.value().attr("href")).collect();
    assert_eq!(hrefs, ["#map", "#axioms", "#definitions", "#claims"]);
}

#[test]
fn the_main_theorem_is_stated_first() {
    let doc = Html::parse_document(html());
    let claim = doc.select(&sel("#claim")).next().unwrap();
    assert!(source_of_in(claim, "theorem thm_main") == "lean-source");
}

fn source_of_in(root: ElementRef, needle: &str) -> String {
    text_sources(root).into_iter().find(|(t, _)| t.contains(needle)).and_then(|(_, s)| s).unwrap()
}

#[test]
fn the_claim_map_places_every_formalized_statement() {
    let doc = Html::parse_document(html());
    let nodes: Vec<&str> = doc.select(&sel("#map [data-node]")).filter_map(|e| e.value().attr("data-node")).collect();
    for s in ["Lemma A.1", "Lemma A.2", "Proposition A.4", "Theorem A.5"] {
        assert!(nodes.contains(&s), "{s} not on the map: {nodes:?}");
    }
    let absent: String = doc.select(&sel("#map .absent")).flat_map(|e| e.text()).collect();
    assert!(absent.contains("Lemma A.3") && absent.contains("Lemma A.6"), "{absent}");
    let status = |id: &str| {
        doc.select(&sel(&format!(r#"#map [data-node="{id}"]"#))).next().unwrap().value().attr("data-status").unwrap()
    };
    assert_eq!(status("Lemma A.2"), "check", "its constant differs from the paper");
}

#[test]
fn things_to_check_are_grouped_by_kind_with_what_each_means() {
    let doc = Html::parse_document(html());
    let groups: Vec<ElementRef> = doc.select(&sel("#flags .kind-group")).collect();
    assert!(groups.len() >= 5);
    for g in &groups {
        assert!(g.select(&sel("p.what")).next().is_some(), "{}", g.html());
    }
    let bar: Vec<&str> =
        doc.select(&sel("#flags .sevbar [data-filter]")).filter_map(|e| e.value().attr("data-filter")).collect();
    assert_eq!(bar, ["Critical", "High", "Medium", "Low"]);
}

#[test]
fn clean_claims_collapse_to_one_line() {
    let doc = Html::parse_document(html());
    let clean = doc.select(&sel(r#"#claims [data-statement="Theorem A.5"]"#)).next().unwrap();
    assert_eq!(clean.value().name(), "details", "a claim with no warnings starts closed");
    assert!(clean.value().attr("open").is_none());
    let flagged = doc.select(&sel(r#"#claims [data-statement="Lemma A.2"]"#)).next().unwrap();
    assert_eq!(flagged.value().name(), "article");
}

#[test]
fn a_main_theorem_that_names_a_definition_is_shown_with_it() {
    // Comparator-style projects state the main theorem as `theorem main : MainTheorem`; the definition is the claim.
    let mut audit = slop_audit();
    let d = audit.decls.iter_mut().find(|d| d.src.name == "Slop.thm_main").unwrap();
    d.src.signature = "theorem thm_main : StandingHyp".into();
    audit.trusted_surface = vec!["Slop.StandingHyp".into()];
    let doc = Html::parse_document(&render(&audit));
    let claim = doc.select(&sel("#claim")).next().unwrap();
    assert_eq!(source_of_in(claim, "def StandingHyp"), "lean-source");
}

#[test]
fn map_columns_say_how_far_below_the_main_theorems_they_are() {
    let doc = Html::parse_document(html());
    let heads: Vec<String> = doc.select(&sel("#map text.colhead")).map(|t| t.text().collect()).collect();
    assert_eq!(heads, ["Main theorems", "Used directly"]);
    let legend: Vec<String> = doc.select(&sel("#map .legend .key")).map(|k| k.text().collect()).collect();
    assert_eq!(legend, ["no warnings", "Medium warnings", "High or Critical", "no Lean"]);
}

#[test]
fn warnings_come_before_the_long_list_of_claims() {
    let doc = Html::parse_document(html());
    let order: Vec<&str> = doc.select(&sel("main > section")).filter_map(|s| s.value().attr("id")).collect();
    assert_eq!(order, ["claim", "definitions", "map", "flags", "claims"]);
    let toc: Vec<&str> = doc.select(&sel("nav.toc a")).filter_map(|a| a.value().attr("href")).collect();
    assert_eq!(toc, ["#claim", "#definitions", "#map", "#flags", "#claims"]);
}

#[test]
fn benchmark_scores_appear_when_an_answer_key_was_given() {
    let mut audit = slop_audit();
    audit.bench = Some(lean_audit::model::BenchScores {
        align_precision: 0.93,
        align_recall: 0.76,
        differences_caught: (7, 10),
        routes_caught: (2, 5),
        off_route_found: (4, 4),
        uncatchable: vec![],
    });
    let doc = Html::parse_document(&render(&audit));
    let claim: String = doc.select(&sel("#claim")).next().unwrap().text().collect();
    for part in ["93% precise", "76% found", "7 of 10", "2 of 5", "4 of 4"] {
        assert!(claim.contains(part), "{part} missing: {claim}");
    }
}

#[test]
fn the_embedded_data_holds_no_angle_bracket() {
    let mut audit = slop_audit();
    audit.decls[0].src.docstring = Some("<!--<script> in a docstring".into());
    let doc = Html::parse_document(&render(&audit));
    let data = doc.select(&sel("script#data")).next().unwrap().text().collect::<String>();
    assert!(!data.contains('<'), "a `<!--` or `<script` in the data can change how the page parses");
    let esc = format!("{}u003c", char::from(92u8));
    assert!(data.contains(&format!("{esc}!--{esc}script>")));
}

#[test]
fn a_flag_on_a_declaration_reaches_every_statement_it_formalizes() {
    let mut audit = slop_audit();
    audit.alignment.retain(|r| r.statement != "Lemma A.6");
    audit.alignment.push(lean_audit::model::AlignRow {
        statement: "Lemma A.6".into(),
        lean: vec!["Slop.thm_main".into()],
        method: "restatement".into(),
        score: 1.0,
        parts: vec![],
    });
    audit.flags.push(lean_audit::model::Flag::new(
        lean_audit::model::FlagKind::LargeProof,
        Some("Slop.thm_main".into()),
        None,
        "a planted flag".into(),
    ));
    let doc = Html::parse_document(&render(&audit));
    for s in ["Theorem A.5", "Lemma A.6"] {
        let card = doc.select(&sel(&format!(r#"#claims [data-statement="{s}"]"#))).next().unwrap();
        assert!(card.text().collect::<String>().contains("a planted flag"), "{s} misses the flag");
    }
}

#[test]
fn step_one_counts_each_declaration_once() {
    let mut audit = slop_audit();
    for ax in audit.axioms.values_mut() {
        ax.retain(|x| x != "sorryAx");
    }
    let step1 = |a: &lean_audit::model::Audit| {
        let doc = Html::parse_document(&render(a));
        doc.select(&sel("#claim ol.steps > li")).next().unwrap().text().collect::<String>()
    };
    let before = step1(&audit);
    let dup = audit.decls.iter().find(|d| d.kind.is_some()).unwrap().clone();
    audit.decls.push(dup);
    assert_eq!(step1(&audit), before, "Challenge and Solution can both record the same theorem");
}

use lean_audit::model::Statement;
use lean_audit::paper::{normalize_text, page_text, parse_statements, read_pages, Span};
use std::path::Path;

fn fixture() -> Vec<Statement> {
    let pages = read_pages(None, Some(Path::new("fixtures/slop/paper.txt"))).unwrap();
    parse_statements(&pages, Some("Q"))
}

fn get<'a>(st: &'a [Statement], id: &str) -> &'a Statement {
    st.iter().find(|s| s.id == id).unwrap_or_else(|| panic!("{id} not parsed"))
}

#[test]
fn six_statements_and_nothing_from_the_answer_key() {
    let ids: Vec<String> = fixture().into_iter().map(|s| s.id).collect();
    assert_eq!(ids, ["Lemma A.1", "Lemma A.2", "Lemma A.3", "Proposition A.4", "Theorem A.5", "Lemma A.6"]);
}

#[test]
fn header_names_the_lean_theorem() {
    let st = fixture();
    let a1 = get(&st, "Lemma A.1");
    assert_eq!(a1.header_lean_name.as_deref(), Some("lem_base"));
    assert_eq!(a1.title.as_deref(), Some("base"));
    assert_eq!(get(&st, "Theorem A.5").header_lean_name.as_deref(), Some("thm_main"));
    assert_eq!(get(&st, "Lemma A.2").header_lean_name, None);
}

#[test]
fn hyphenation_is_joined() {
    assert_eq!(get(&fixture(), "Lemma A.3").text, "Zero is neutral for addition.");
}

#[test]
fn running_head_is_stripped() {
    let st = fixture();
    let a4 = get(&st, "Proposition A.4");
    assert!(!a4.text.contains("SLOP PAPER"), "{}", a4.text);
    assert_eq!(a4.page, 2);
    assert!(st.iter().all(|s| !s.proof.contains("SLOP PAPER")));
}

#[test]
fn citations_in_order() {
    assert_eq!(get(&fixture(), "Proposition A.4").cites, ["Lemma A.3", "Lemma A.2"]);
    assert_eq!(get(&fixture(), "Theorem A.5").cites, ["Lemma A.1", "Lemma A.2", "Proposition A.4"]);
}

#[test]
fn plural_citations_expand() {
    let pages = vec!["Theorem B.1. X.\nProof. By Lemmas A.3 and A.4, and Proposition A.5.\n".to_string()];
    assert_eq!(parse_statements(&pages, Some("Q"))[0].cites, ["Lemma A.3", "Lemma A.4", "Proposition A.5"]);
}

#[test]
fn constants_exclude_own_number_and_citations() {
    let st = fixture();
    assert_eq!(get(&st, "Lemma A.2").constants.iter().copied().collect::<Vec<_>>(), [16]);
    assert!(get(&st, "Lemma A.1").constants.is_empty());
}

#[test]
fn numbered_displays_are_statements() {
    let pages = vec!["Lemma B.1. Text.\nProof. We have\nx + y = z (B.2)\nso done.\n".to_string()];
    let st = parse_statements(&pages, Some("Q"));
    let d = get(&st, "Display (B.2)");
    assert_eq!(d.text, "x + y = z");
    let ids: Vec<&str> = st.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["Lemma B.1", "Display (B.2)"], "paper order");
}

#[test]
fn normalization() {
    assert_eq!(normalize_text("Corol-\nlary 𝑚 ﬁ"), "corollary m fi");
    assert_eq!(normalize_text("  Two\n  lines  "), "two lines");
    assert_eq!(normalize_text("Let 2 \u{338}= 0"), "let 2 ≠ 0", "PDFs set the slash before the sign");
}

fn span(text: &str, x: f32, y: f32, width: f32) -> Span {
    Span { text: text.into(), x, y, width, height: 10.0, size: 10.0 }
}

#[test]
fn lines_are_rebuilt_from_positions() {
    // Content-stream order is not reading order; "2" is a superscript 3 pt above its line.
    let spans = vec![
        span("second line", 72.0, 700.0, 50.0),
        span("x", 72.0, 714.0, 5.0),
        span("2", 77.5, 717.0, 3.0),
        span("is first.", 84.0, 714.0, 40.0),
    ];
    assert_eq!(page_text(spans), "x2 is first.\nsecond line\n");
}

#[test]
fn a_repeated_header_is_a_reference() {
    let pages = vec!["Lemma B.1. Real.\nProof. Uses\nLemma B.1. again.\n".to_string()];
    let st = parse_statements(&pages, Some("Q"));
    assert_eq!(st.len(), 1);
    assert!(st[0].proof.contains("again"), "{}", st[0].proof);
}

#[test]
fn titles_may_contain_parentheses() {
    let pages = vec!["Lemma C.4 (standard facts on CAT(0) spaces). Let Y be a space.\n".to_string()];
    let st = parse_statements(&pages, Some("Q"));
    assert_eq!(st[0].id, "Lemma C.4");
    assert_eq!(st[0].title.as_deref(), Some("standard facts on CAT(0) spaces"));
    assert_eq!(st[0].text, "Let Y be a space.");
}

#[test]
fn statement_text_stops_at_notes_headings_and_a_word_cap() {
    let pages = vec!["Theorem B.1. Claim.\nFormalization note. Lean differs.\nProof. Done.\n".to_string()];
    let st = parse_statements(&pages, Some("Q"));
    assert_eq!(st[0].text, "Claim.");
    assert_eq!(st[0].proof, "Done.");
    let pages = vec!["Theorem B.1. Claim.\nB.2. Next part. Prose.\n".to_string()];
    assert_eq!(parse_statements(&pages, Some("Q"))[0].text, "Claim.");
    let pages = vec![format!("Theorem B.1. {}\n", "word ".repeat(450))];
    assert_eq!(parse_statements(&pages, Some("Q"))[0].text.split_whitespace().count(), 400);
}

#[test]
fn a_stray_symbol_before_the_header_period_is_tolerated() {
    // The radical of a formula on the same line can be placed after the title.
    let pages = vec!["Lemma B.1 (number of symbols)√ . There is k.\n".to_string()];
    let st = parse_statements(&pages, Some("Q"));
    assert_eq!((st[0].id.as_str(), st[0].text.as_str()), ("Lemma B.1", "There is k."));
}

#[test]
fn display_numbers_may_lead_the_line() {
    let pages = vec!["Lemma B.1. Text.\nProof. We have\n(F.1) |z| ≤ C(n).\nso done.\n".to_string()];
    assert_eq!(get(&parse_statements(&pages, Some("Q")), "Display (F.1)").text, "|z| ≤ C(n).");
}

#[test]
fn a_proof_ends_at_its_end_mark() {
    let pages = vec!["Theorem B.1. Claim.\nProof. By Lemma A.1. □\nLater prose cites Lemma A.2.\n".to_string()];
    assert_eq!(parse_statements(&pages, Some("Q"))[0].cites, ["Lemma A.1"]);
}

#[test]
#[ignore = "needs the vp-vnp checkout at C:\\Users\\vrush\\Projects\\formal-math"]
fn vpvnp_pdf() {
    let pdf = Path::new(r"C:\Users\vrush\Projects\formal-math\vp-vnp\paper.pdf");
    let st = parse_statements(&read_pages(Some(pdf), None).unwrap(), Some("Q"));
    let numbered = st.iter().filter(|s| s.kind != "Display").count();
    eprintln!("vp-vnp: {numbered} numbered statements, {} displays", st.len() - numbered);
    assert!(numbered >= 70, "Table 3 numbers 64, the introduction 6 more, plus Remark N.6; got {numbered}");
    assert_eq!(get(&st, "Theorem 1.1").header_lean_name.as_deref(), Some("thm_allfields"));
    for id in ["Lemma C.4", "Lemma F.2", "Definition G.1", "Display (F.1)"] {
        get(&st, id);
    }
    assert!(get(&st, "Proposition A.5").text.contains("spectral point that respects every triple"));
    assert!(get(&st, "Definition J.1").text.starts_with("A program"), "{}", get(&st, "Definition J.1").text);
    assert!(st.iter().all(|s| !s.id.contains(" Q.")));
}

#[test]
fn an_appendix_is_parsed_unless_an_answer_key_names_it() {
    let pages = vec!["Lemma A.1. First.\nAppendix Q. More results\nLemma Q.1. Second.\n".to_string()];
    let ids = |stop| parse_statements(&pages, stop).into_iter().map(|s| s.id).collect::<Vec<_>>();
    assert_eq!(ids(None), ["Lemma A.1", "Lemma Q.1"]);
    assert_eq!(ids(Some("Q")), ["Lemma A.1"]);
}

#[test]
fn running_heads_are_stripped_when_printed_numbers_are_offset() {
    // A title page without a number: physical page 2 is printed 1, page 3 is printed 2, and so on.
    let pages = vec![
        "A paper\nby someone\n".to_string(),
        "1 SHORT TITLE\nLemma A.1. Small claim\n".to_string(),
        "AUTHOR 2\ncontinued here.\n".to_string(),
        "3 SHORT TITLE\nLemma A.2. Another claim.\n".to_string(),
    ];
    let st = parse_statements(&pages, None);
    assert_eq!(st[0].text, "Small claim continued here.");
    assert_eq!(st[1].text, "Another claim.");
}

#[test]
fn tied_page_offsets_strip_nothing() {
    // Offsets +1 and -1 get two votes each, so neither is the paper's, whichever the map yields first.
    let pages = ["Lemma A.1. Start.", "3 up", "4 up", "3 down", "4 down"].map(String::from);
    assert_eq!(parse_statements(&pages, None)[0].text, "Start. 3 up 4 up 3 down 4 down");
}

#[test]
fn two_matching_captions_in_a_long_paper_are_not_running_heads() {
    let mut pages = vec!["Lemma A.1. Start.".to_string()];
    pages.extend((2..=40).map(|p| match p {
        10 => "Table 1".to_string(),
        11 => "Table 2".to_string(),
        _ => "more".to_string(),
    }));
    let st = parse_statements(&pages, None);
    assert!(st[0].text.contains("Table 1 Table 2"), "{}", st[0].text);
}

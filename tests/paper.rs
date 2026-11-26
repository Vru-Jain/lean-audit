use lean_audit::model::Statement;
use lean_audit::paper::{normalize_text, parse_statements, read_pages};
use std::path::Path;

fn fixture() -> Vec<Statement> {
    let pages = read_pages(None, Some(Path::new("fixtures/slop/paper.txt"))).unwrap();
    parse_statements(&pages, "Q")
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
    assert_eq!(parse_statements(&pages, "Q")[0].cites, ["Lemma A.3", "Lemma A.4", "Proposition A.5"]);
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
    let st = parse_statements(&pages, "Q");
    let d = get(&st, "Display (B.2)");
    assert_eq!(d.text, "x + y = z");
    let ids: Vec<&str> = st.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["Lemma B.1", "Display (B.2)"], "paper order");
}

#[test]
fn normalization() {
    assert_eq!(normalize_text("Corol-\nlary 𝑚 ﬁ"), "corollary m fi");
    assert_eq!(normalize_text("  Two\n  lines  "), "two lines");
}

#[test]
#[ignore = "needs the vp-vnp checkout at C:\\Users\\vrush\\Projects\\formal-math"]
fn vpvnp_pdf() {
    let pdf = Path::new(r"C:\Users\vrush\Projects\formal-math\vp-vnp\paper.pdf");
    let st = parse_statements(&read_pages(Some(pdf), None).unwrap(), "Q");
    let numbered = st.iter().filter(|s| s.kind != "Display").count();
    eprintln!("vp-vnp: {numbered} numbered statements, {} displays", st.len() - numbered);
    assert!(numbered >= 65, "pdf_oxide found 69 headers in a spike, pypdf 72; got {numbered}");
    assert_eq!(get(&st, "Theorem 1.1").header_lean_name.as_deref(), Some("thm_allfields"));
    assert!(st.iter().all(|s| !s.id.contains(" Q.")));
}

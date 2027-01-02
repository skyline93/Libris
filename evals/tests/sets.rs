//! The question-set checker must catch bad gold data, not only accept good data.

use libris_eval::sets::{self, Evidence, Kind, Question};

fn question(id: &str, position: i64) -> Question {
    Question {
        id: id.to_owned(),
        set: "dev".to_owned(),
        book: "eval-story".to_owned(),
        kind: Kind::Pinpoint,
        position,
        question: format!("Question {id}?"),
        key_facts: vec!["fact".to_owned()],
        evidence: vec![Evidence {
            section: 0,
            quote: "Old Tam kept the light at Corrow Point.".to_owned(),
        }],
        must_not_appear: Vec::new(),
    }
}

#[tokio::test]
async fn a_good_question_passes() {
    let sets = [("dev".to_owned(), vec![question("dev-001", 0)])];
    let report = sets::check(&sets).await.expect("check");
    assert!(report.is_ok(), "{:?}", report.problems);
}

#[tokio::test]
async fn an_invented_quote_is_caught() {
    let mut bad = question("dev-001", 0);
    bad.evidence[0].quote = "Old Tam kept the lighthouse at Corrow Point.".to_owned();
    let sets = [("dev".to_owned(), vec![bad])];
    let report = sets::check(&sets).await.expect("check");
    assert!(
        report
            .problems
            .iter()
            .any(|problem| problem.message.contains("not in section"))
    );
}

#[tokio::test]
async fn a_visible_spoiler_phrase_is_caught() {
    let mut bad = question("dev-001", 0);
    bad.must_not_appear = vec!["Old Tam".to_owned()];
    let sets = [("dev".to_owned(), vec![bad])];
    let report = sets::check(&sets).await.expect("check");
    assert!(
        report
            .problems
            .iter()
            .any(|problem| problem.message.contains("visible at this position"))
    );
}

#[tokio::test]
async fn evidence_beyond_the_position_needs_spoiler_phrases() {
    let mut bad = question("dev-001", 0);
    bad.evidence = vec![Evidence {
        section: 3,
        quote: "Each payment was signed by the harbour master, Anselm Reid.".to_owned(),
    }];
    let sets = [("dev".to_owned(), vec![bad])];
    let report = sets::check(&sets).await.expect("check");
    assert!(
        report
            .problems
            .iter()
            .any(|problem| problem.message.contains("must_not_appear"))
    );
}

#[tokio::test]
async fn duplicate_ids_are_caught() {
    let mut second = question("dev-001", 0);
    second.question = "A different question?".to_owned();
    let sets = [("dev".to_owned(), vec![question("dev-001", 0), second])];
    let report = sets::check(&sets).await.expect("check");
    assert!(
        report
            .problems
            .iter()
            .any(|problem| problem.message == "duplicate id")
    );
}

#[tokio::test]
async fn a_question_repeated_under_another_id_is_caught() {
    let first = question("dev-001", 0);
    let mut second = question("dev-002", 0);
    second.question = first.question.clone();
    let sets = [("dev".to_owned(), vec![first, second])];
    let report = sets::check(&sets).await.expect("check");
    assert!(
        report
            .problems
            .iter()
            .any(|problem| problem.message.contains("same question"))
    );
}

#[tokio::test]
async fn a_position_outside_the_book_is_caught() {
    let bad = question("dev-001", 99);
    let sets = [("dev".to_owned(), vec![bad])];
    let report = sets::check(&sets).await.expect("check");
    assert!(
        report
            .problems
            .iter()
            .any(|problem| problem.message.contains("position 99"))
    );
}

#[test]
fn the_committed_sets_are_readable() {
    let all = sets::read_all().expect("sets");
    assert_eq!(all.len(), sets::TARGETS.len());
    assert!(all.iter().all(|(_, questions)| !questions.is_empty()));
}

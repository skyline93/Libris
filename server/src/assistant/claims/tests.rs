//! Tests for the module above.

use super::*;

#[test]
fn parses_json_behind_prose_and_fences() {
    let parsed: ClaimsReply =
        parse_json("here you go\n```json\n{\"refused\": false, \"claims\": []}\n```\nthanks")
            .expect("parse");
    assert!(!parsed.refused);
    assert!(parsed.claims.is_empty());
    assert!(parse_json::<ClaimsReply>("no json here").is_err());
}

fn fused(id: &str, section_index: i64, text: &str) -> Fused {
    Fused {
        passage: Passage {
            id: id.to_owned(),
            book_id: "book".to_owned(),
            section_index,
            section_href: "ch.xhtml".to_owned(),
            section_title: String::new(),
            seq: 0,
            char_start: 0,
            char_end: i64::try_from(text.len()).unwrap_or(0),
            text: text.to_owned(),
        },
        score: 1.0,
        keyword_rank: None,
        vector_rank: None,
    }
}

fn reply(claims: &[(&str, &str)]) -> ClaimsReply {
    ClaimsReply {
        refused: false,
        reason: None,
        claims: claims
            .iter()
            .map(|(passage_id, quote)| Candidate {
                passage_id: (*passage_id).to_owned(),
                quote: (*quote).to_owned(),
                claim: "A claim.".to_owned(),
            })
            .collect(),
    }
}

#[test]
fn screening_keeps_only_verbatim_quotes_from_retrieved_passages() {
    let passages = [fused("book:0:0", 0, "the cat sat on the mat")];
    let scope = Scope::single("book", Some(0));
    let survivors = screen(
        reply(&[
            ("book:0:0", "the cat sat"),
            ("book:0:0", "a dog barked"),
            ("book:9:9", "the cat sat"),
        ]),
        &passages,
        1,
        &scope,
    );
    assert_eq!(survivors.len(), 1);
    assert_eq!(survivors[0].citation.quote, "the cat sat");
}

#[test]
fn screening_enforces_the_scope() {
    let passages = [fused("book:4:0", 4, "the cat sat on the mat")];
    let scope = Scope::single("book", Some(1));
    assert!(screen(reply(&[("book:4:0", "the cat")]), &passages, 1, &scope).is_empty());
}

//! Quote validation: every honest quote is accepted, no altered quote is.

use libris_server::assistant::citation::{self, CitationProblem};

use super::ComponentReport;

/// One validation case.
pub struct Case {
    /// Passage text.
    pub text: &'static str,
    /// Quote a model might produce.
    pub quote: &'static str,
    /// Whether the quote is a faithful copy.
    pub faithful: bool,
    /// What the case is checking.
    pub note: &'static str,
}

/// Cases covering whitespace folding, CJK, punctuation and paraphrase.
pub const CASES: &[Case] = &[
    Case {
        text: "It was a dark and stormy night.",
        quote: "dark and stormy night",
        faithful: true,
        note: "substring",
    },
    Case {
        text: "It was a dark and stormy night.",
        quote: "It was a dark and stormy night.",
        faithful: true,
        note: "whole sentence",
    },
    Case {
        text: "It was a dark\n\nand stormy night.",
        quote: "dark and stormy night",
        faithful: true,
        note: "line break folded",
    },
    Case {
        text: "First paragraph.\n\nSecond paragraph.",
        quote: "First paragraph. Second paragraph.",
        faithful: true,
        note: "paragraph break folded",
    },
    Case {
        text: "  the cat sat  ",
        quote: "the cat sat",
        faithful: true,
        note: "surrounding whitespace",
    },
    Case {
        text: "这是一个风暴之夜。",
        quote: "风暴之夜",
        faithful: true,
        note: "CJK substring",
    },
    Case {
        text: "这是 一个\n风暴之夜。",
        quote: "这是 一个 风暴之夜",
        faithful: true,
        note: "CJK with folded space",
    },
    Case {
        text: "他来了。她走了。",
        quote: "他来了。她走了。",
        faithful: true,
        note: "CJK across sentence end",
    },
    Case {
        text: "the cat sat on the mat",
        quote: "a cat sat on the mat",
        faithful: false,
        note: "changed word",
    },
    Case {
        text: "wait, what",
        quote: "wait what",
        faithful: false,
        note: "dropped comma",
    },
    Case {
        text: "the cat sat on the mat",
        quote: "the cat ... on the mat",
        faithful: false,
        note: "ellipsis inserted",
    },
    Case {
        text: "the cat sat on the mat",
        quote: "the mat sat on the cat",
        faithful: false,
        note: "reordered",
    },
    Case {
        text: "The Cat sat",
        quote: "the cat sat",
        faithful: false,
        note: "case changed",
    },
    Case {
        text: "这是一个风暴之夜。",
        quote: "这是一个风暴之晨。",
        faithful: false,
        note: "CJK character changed",
    },
    Case {
        text: "abc def",
        quote: "xyz",
        faithful: false,
        note: "absent",
    },
    Case {
        text: "abc def",
        quote: "   ",
        faithful: false,
        note: "blank quote",
    },
];

/// Run the cases and report any quote that was judged wrongly.
#[must_use]
pub fn run() -> ComponentReport {
    let mut report = ComponentReport::new("citations");
    let mut accepted_faithful = 0_usize;
    let mut faithful = 0_usize;
    let mut false_accepts = 0_usize;

    for case in CASES {
        let outcome = citation::check_quote(case.text, case.quote);
        if case.faithful {
            faithful += 1;
            if outcome.is_ok() {
                accepted_faithful += 1;
            } else {
                report.fail(format!(
                    "faithful quote rejected ({}): {:?}",
                    case.note, case.quote
                ));
            }
        } else if outcome.is_ok() {
            false_accepts += 1;
            report.fail(format!(
                "altered quote accepted ({}): {:?}",
                case.note, case.quote
            ));
        }
    }

    let long = "a".repeat(citation::MAX_QUOTE_CHARS + 1);
    if citation::check_quote(&long, &long) != Err(CitationProblem::QuoteTooLong) {
        report.fail("an oversized quote was not rejected");
    }

    #[allow(clippy::cast_precision_loss)]
    let rate = accepted_faithful as f64 / faithful as f64;
    report.metric("citation_valid_rate", rate, "faithful quotes accepted");
    report.metric(
        "citation_false_accepts",
        f64::from(u32::try_from(false_accepts).unwrap_or(u32::MAX)),
        "altered quotes accepted; must be 0",
    );
    report
}

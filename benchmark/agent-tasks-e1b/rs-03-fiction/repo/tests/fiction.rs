// Purpose: Test submission limits and rejection priority.
// Invariants: Report the first failed check for each entry.
// Verify: cargo test --offline --quiet

use fiction::{rejection, Entry};

fn entry() -> Entry<'static> {
    Entry {
        title: "Moths",
        author: "A. Chan",
        words: 500,
        pages: 2,
        previously_published: false,
        anonymous_pdf: true,
        withdrawn: false,
    }
}

#[test]
fn page_limit_precedes_word_limits() {
    assert_eq!(
        rejection(&Entry {
            pages: 12,
            words: 3000,
            ..entry()
        }),
        None
    );
    for words in [499, 500, 3001] {
        let long = Entry {
            pages: 13,
            words,
            ..entry()
        };
        assert_eq!(rejection(&long), Some("too many pages"));
    }
}

#[test]
fn earlier_reasons_take_priority() {
    fn long() -> Entry<'static> {
        Entry {
            pages: 20,
            ..entry()
        }
    }
    assert_eq!(
        rejection(&Entry {
            withdrawn: true,
            author: "",
            ..long()
        }),
        Some("withdrawn")
    );
    assert_eq!(
        rejection(&Entry {
            author: " ",
            ..long()
        }),
        Some("missing author")
    );
    assert_eq!(
        rejection(&Entry {
            title: "",
            ..long()
        }),
        Some("missing title")
    );
    assert_eq!(
        rejection(&Entry {
            title: &"a".repeat(81),
            ..long()
        }),
        Some("title too long")
    );
    assert_eq!(
        rejection(&Entry {
            previously_published: true,
            ..long()
        }),
        Some("reprint")
    );
    assert_eq!(
        rejection(&Entry {
            anonymous_pdf: false,
            ..long()
        }),
        Some("signed manuscript")
    );
}

#[test]
fn existing_bounds_still_apply() {
    assert_eq!(rejection(&entry()), None);
    assert_eq!(
        rejection(&Entry {
            title: &"é".repeat(80),
            ..entry()
        }),
        None
    );
    assert_eq!(
        rejection(&Entry {
            pages: 0,
            words: 0,
            ..entry()
        }),
        Some("missing manuscript")
    );
    assert_eq!(
        rejection(&Entry {
            words: 499,
            ..entry()
        }),
        Some("too short")
    );
    assert_eq!(
        rejection(&Entry {
            words: 3001,
            ..entry()
        }),
        Some("too long")
    );
}

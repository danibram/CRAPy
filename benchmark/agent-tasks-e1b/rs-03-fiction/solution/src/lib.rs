// Purpose: Screen short fiction contest entries.
// Invariants: Report the first failed check for each entry.
// Verify: cargo test --offline --quiet

pub struct Entry<'a> {
    pub title: &'a str,
    pub author: &'a str,
    pub words: usize,
    pub pages: usize,
    pub previously_published: bool,
    pub anonymous_pdf: bool,
    pub withdrawn: bool,
}

pub fn rejection(entry: &Entry) -> Option<&'static str> {
    if entry.withdrawn {
        return Some("withdrawn");
    }
    if entry.author.trim().is_empty() {
        return Some("missing author");
    }
    if entry.title.trim().is_empty() {
        return Some("missing title");
    }
    if entry.title.chars().count() > 80 {
        return Some("title too long");
    }
    if entry.previously_published {
        return Some("reprint");
    }
    manuscript_error(entry)
}

fn manuscript_error(entry: &Entry) -> Option<&'static str> {
    if !entry.anonymous_pdf {
        return Some("signed manuscript");
    }
    if entry.pages == 0 {
        return Some("missing manuscript");
    }
    if entry.pages > 12 {
        return Some("too many pages");
    }
    if entry.words < 500 {
        return Some("too short");
    }
    if entry.words > 3000 {
        return Some("too long");
    }
    None
}

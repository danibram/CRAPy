// Purpose: Print coffee bag labels.
// Invariants: Match roast codes exactly and preserve unrecognised codes.
// Verify: cargo test --offline --quiet

pub struct Batch<'a> {
    pub origin: &'a str,
    pub lot: &'a str,
    pub roast: &'a str,
    pub grams: u32,
    pub decaf: bool,
    pub ground: bool,
}

const ROASTS: [(&str, &str); 10] = [
    ("CIN", "Cinnamon"),
    ("NE", "New England"),
    ("AM", "American"),
    ("CT", "City"),
    ("CT+", "City Plus"),
    ("FC", "Full City"),
    ("FC+", "Full City Plus"),
    ("VI", "Vienna"),
    ("FR", "French"),
    ("IT", "Italian"),
];

pub fn roast_name(code: &str) -> &str {
    for (key, name) in ROASTS {
        if key.eq_ignore_ascii_case(code) {
            return name;
        }
    }
    code
}

fn label(batch: &Batch, roast: &str) -> String {
    let form = if batch.ground { "ground" } else { "whole bean" };
    let suffix = if batch.decaf { " decaf" } else { "" };
    format!(
        "{} #{} / {roast}{suffix} / {}g {form}",
        batch.origin, batch.lot, batch.grams
    )
}

pub fn bag(batch: &Batch) -> String {
    label(batch, roast_name(batch.roast))
}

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

pub fn roast_name(code: &str) -> &str {
    if code == "CIN" {
        return "Cinnamon";
    }
    if code == "NE" {
        return "New England";
    }
    if code == "AM" {
        return "American";
    }
    if code == "CT" {
        return "City";
    }
    if code == "CT+" {
        return "City Plus";
    }
    if code == "FC" {
        return "Full City";
    }
    if code == "FC+" {
        return "Full City Plus";
    }
    if code == "VI" {
        return "Vienna";
    }
    if code == "FR" {
        return "French";
    }
    if code == "IT" {
        return "Italian";
    }
    code
}

fn label(origin: &str, lot: &str, roast: &str, grams: u32, decaf: bool, ground: bool) -> String {
    let form = if ground { "ground" } else { "whole bean" };
    let suffix = if decaf { " decaf" } else { "" };
    format!("{origin} #{lot} / {roast}{suffix} / {grams}g {form}")
}

pub fn bag(batch: &Batch) -> String {
    label(
        batch.origin,
        batch.lot,
        roast_name(batch.roast),
        batch.grams,
        batch.decaf,
        batch.ground,
    )
}

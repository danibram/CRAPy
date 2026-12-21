// Purpose: Test roast codes and bag labels.
// Invariants: Match roast codes exactly and preserve unrecognised codes.
// Verify: cargo test --offline --quiet

use roastery::{bag, roast_name, Batch};

#[test]
fn expand_only_known_codes() {
    assert_eq!(roast_name("CIN"), "Cinnamon");
    assert_eq!(roast_name("NE"), "New England");
    assert_eq!(roast_name("AM"), "American");
    assert_eq!(roast_name("CT"), "City");
    assert_eq!(roast_name("CT+"), "City Plus");
    assert_eq!(roast_name("FC"), "Full City");
    assert_eq!(roast_name("FC+"), "Full City Plus");
    assert_eq!(roast_name("VI"), "Vienna");
    assert_eq!(roast_name("FR"), "French");
    assert_eq!(roast_name("IT"), "Italian");
    assert_eq!(roast_name("fr"), "fr");
    assert_eq!(roast_name(" FC"), " FC");
}

#[test]
fn keep_lot_number_and_options_on_each_bag() {
    let first = Batch {
        origin: "Kenya",
        lot: "004",
        roast: "FC+",
        grams: 250,
        decaf: false,
        ground: false,
    };
    assert_eq!(bag(&first), "Kenya #004 / Full City Plus / 250g whole bean");
    let second = Batch {
        decaf: true,
        roast: "House",
        ..first
    };
    assert_eq!(bag(&second), "Kenya #004 / House decaf / 250g whole bean");
    let third = Batch {
        ground: true,
        grams: 500,
        ..first
    };
    assert_eq!(bag(&third), "Kenya #004 / Full City Plus / 500g ground");
}

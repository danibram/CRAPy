// Purpose: Test spool order across panels.
// Invariants: Disabled panels and empty rows contribute no thread.
// Verify: cargo test --offline --quiet

use loom::{
    spool_list, Panel,
    Row::{self, Gap, Weave},
};

fn panel(rows: Vec<Row>) -> Panel {
    Panel {
        enabled: true,
        rows,
    }
}

#[test]
fn include_zero_and_skip_returning_colours() {
    let stripe = panel(vec![Weave(0), Weave(0), Weave(2), Weave(2), Weave(0)]);
    assert_eq!(spool_list(&[stripe]), vec![0, 2]);
}

#[test]
fn list_colours_in_first_use_order_across_panels() {
    let pattern = [
        panel(vec![Gap, Weave(4), Gap, Weave(4)]),
        Panel {
            enabled: false,
            rows: vec![Weave(3)],
        },
        panel(vec![]),
        panel(vec![Gap, Weave(4), Weave(9), Weave(1), Weave(4)]),
    ];
    assert_eq!(spool_list(&pattern), vec![4, 9, 1]);
}

#[test]
fn no_thread_for_an_empty_pattern() {
    assert!(spool_list(&[]).is_empty());
    assert!(spool_list(&[panel(vec![Gap])]).is_empty());
}

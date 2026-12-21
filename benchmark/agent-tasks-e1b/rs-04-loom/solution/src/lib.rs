// Purpose: List the spools a loom operator needs in weaving order.
// Invariants: Disabled panels and empty rows contribute no thread.
// Verify: cargo test --offline --quiet

use std::collections::HashSet;

pub enum Row {
    Weave(u8),
    Gap,
}

pub struct Panel {
    pub enabled: bool,
    pub rows: Vec<Row>,
}

pub fn spool_list(pattern: &[Panel]) -> Vec<u8> {
    let mut seen = HashSet::new();
    let mut spools = Vec::new();
    for panel in pattern {
        if !panel.enabled {
            continue;
        }
        for row in &panel.rows {
            let Row::Weave(colour) = *row else {
                continue;
            };
            if seen.insert(colour) {
                spools.push(colour);
            }
        }
    }
    spools
}

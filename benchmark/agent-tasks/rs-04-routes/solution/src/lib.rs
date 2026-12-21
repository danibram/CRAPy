// Purpose: Choose a delivery slot in route priority order.
// Invariants: The dispatcher takes the first qualifying slot on an active route, including an exact match.
// Verify: cargo test --offline --quiet

use std::collections::BTreeSet;

pub struct Stop {
    pub postcode: u32,
    pub slots: BTreeSet<u16>,
}

pub struct Route {
    pub active: bool,
    pub stops: Vec<Stop>,
}

pub fn next_slot(routes: &[Route], postcode: u32, earliest: u16) -> Option<u16> {
    for route in routes {
        if !route.active {
            continue;
        }
        for stop in &route.stops {
            if stop.postcode != postcode {
                continue;
            }
            if let Some(&slot) = stop.slots.range(earliest..).next() {
                return Some(slot);
            }
        }
    }
    None
}

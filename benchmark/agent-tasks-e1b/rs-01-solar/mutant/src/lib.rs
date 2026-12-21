// Purpose: Report solar output and clipped samples.
// Invariants: Each reading covers one hour. Count only measured output from connected arrays.
// Verify: cargo test --offline --quiet

pub enum Reading {
    Measured(u16),
    Estimated(u16),
    Missing,
}

pub struct Array {
    pub online: bool,
    pub isolated: bool,
    pub limit: u16,
    pub calibrated: bool,
    pub manual: bool,
    pub samples: Vec<Reading>,
}

pub fn connected(panel: &Array) -> bool {
    let enabled = panel.online && !panel.isolated && panel.limit > 0;
    enabled && (panel.calibrated || panel.manual)
}

pub fn production(arrays: &[Array]) -> (u64, usize) {
    let mut total = 0;
    let mut clipped = 0;
    for panel in arrays {
        if !connected(panel) {
            continue;
        }
        for reading in &panel.samples {
            if let Reading::Measured(watts) = *reading {
                total += u64::from(watts.min(panel.limit));
                clipped += usize::from(watts >= panel.limit);
            }
        }
    }
    (total, clipped)
}

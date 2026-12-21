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
    panel.online && !panel.isolated && panel.limit > 0 && (panel.calibrated || panel.manual)
}

pub fn production(arrays: &[Array]) -> (u64, usize) {
    let mut total = 0;
    let mut clipped = 0;
    for panel in arrays {
        if connected(panel) {
            for reading in &panel.samples {
                if let Reading::Measured(watts) = reading {
                    if *watts > panel.limit {
                        total += u64::from(panel.limit);
                        clipped += 1;
                    } else {
                        total += u64::from(*watts);
                    }
                }
            }
        }
    }
    (total, clipped)
}

// Purpose: Calculate payable minutes across weekly time sheets.
// Invariants: Holiday time pays double. Only ordinary time counts toward the weekly overtime threshold.
// Verify: cargo test --offline --quiet

#[derive(Clone)]
pub struct Shift {
    pub approved: bool,
    pub minutes: u32,
    pub holiday: bool,
}

pub fn paid_minutes(weeks: &[Vec<Shift>]) -> u32 {
    let mut total = 0;
    for week in weeks {
        if week.is_empty() {
            continue;
        }
        let mut regular = 0;
        for shift in week {
            if shift.approved {
                if shift.holiday {
                    total += shift.minutes * 2;
                } else {
                    regular += shift.minutes;
                }
            }
        }
        if regular > 2400 {
            total += 2400 + (regular - 2400) * 3 / 2;
        } else {
            total += regular;
        }
    }
    total
}

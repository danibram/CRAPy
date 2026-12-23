// Purpose: Calculate payable minutes across weekly time sheets.
// Invariants: Holiday time pays double. Only ordinary time counts toward the weekly overtime threshold.
// Verify: cargo test --offline --quiet

#[derive(Clone)]
pub struct Shift {
    pub approved: bool,
    pub minutes: u32,
    pub holiday: bool,
}

fn weekly_minutes(week: &[Shift]) -> u32 {
    let mut regular = 0;
    let mut holiday = 0;
    for shift in week {
        if !shift.approved {
            continue;
        }
        if shift.holiday {
            holiday += shift.minutes;
        } else {
            regular += shift.minutes;
        }
    }
    let overtime = regular.saturating_sub(2400);
    regular.min(2400) + overtime / 2 * 3 + holiday * 2
}

pub fn paid_minutes(weeks: &[Vec<Shift>]) -> u32 {
    let mut total = 0;
    for week in weeks {
        total += weekly_minutes(week);
    }
    total
}

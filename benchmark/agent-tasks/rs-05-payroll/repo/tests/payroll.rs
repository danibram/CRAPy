// Purpose: Test payable minutes across weekly time sheets.
// Invariants: Holiday time pays double. Only ordinary time counts toward the weekly overtime threshold.
// Verify: cargo test --offline --quiet

use payroll::{paid_minutes, Shift};

fn regular(minutes: u32) -> Shift {
    Shift {
        approved: true,
        minutes,
        holiday: false,
    }
}

#[test]
fn weekly_threshold_resets_and_rounding_happens_after_the_premium() {
    let full_week: Vec<_> = vec![regular(480); 5];
    let mut long_week: Vec<_> = vec![regular(480); 5];
    long_week.push(regular(61));
    assert_eq!(paid_minutes(&[full_week, vec![], long_week]), 4891);
    assert_eq!(paid_minutes(&[]), 0);
}

#[test]
fn fractional_overtime_accumulates_within_one_week_only() {
    let mut week = vec![regular(480); 5];
    week.push(regular(31));
    assert_eq!(paid_minutes(&[week.clone(), week.clone()]), 4892);
    week.push(regular(31));
    assert_eq!(paid_minutes(&[week]), 2493);
}

#[test]
fn holiday_time_never_pushes_regular_time_into_overtime() {
    let holiday = Shift {
        holiday: true,
        ..regular(300)
    };
    let pending = Shift {
        approved: false,
        ..regular(120)
    };
    let pending_holiday = Shift {
        approved: false,
        ..holiday.clone()
    };
    let mut week: Vec<_> = vec![regular(450); 5];
    week.extend([holiday, pending, pending_holiday]);
    assert_eq!(paid_minutes(&[week]), 2850);
}

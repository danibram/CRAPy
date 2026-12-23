// Purpose: Test taxi fares in cents for a monthly statement.
// Invariants: Distance rounds up to 100 m. Only full waiting minutes count. Vouchers exclude tolls.
// Verify: cargo test --offline --quiet

use fares::{statement, Ride};

fn standard() -> Ride {
    Ride {
        meters: 1000,
        waiting_seconds: 59,
        night: false,
        airport: false,
        tolls: 0,
        voucher: 0,
    }
}

#[test]
fn distance_rounds_up_but_wait_rounds_down() {
    assert_eq!(statement(&[]), 0);
    assert_eq!(statement(&[standard()]), 450);
    let longer = Ride {
        meters: 1001,
        ..standard()
    };
    let waiting = Ride {
        waiting_seconds: 60,
        ..standard()
    };
    assert_eq!(statement(&[longer]), 465);
    assert_eq!(statement(&[waiting]), 485);
}

#[test]
fn surcharges_and_vouchers_apply_per_trip() {
    let airport = Ride {
        airport: true,
        voucher: 50,
        ..standard()
    };
    let night = Ride {
        night: true,
        tolls: 70,
        ..standard()
    };
    assert_eq!(statement(&[airport]), 900);
    assert_eq!(statement(&[night]), 670);
    let free = Ride {
        voucher: 1000,
        tolls: 90,
        ..standard()
    };
    assert_eq!(statement(&[standard(), free]), 540);
}

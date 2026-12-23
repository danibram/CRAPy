// Purpose: Test array eligibility and clipping.
// Invariants: Each reading covers one hour. Count only measured output from connected arrays.
// Verify: cargo test --offline --quiet

use solar::{
    connected, production, Array,
    Reading::{Estimated, Measured, Missing},
};

fn roof() -> Array {
    Array {
        online: true,
        isolated: false,
        limit: 500,
        calibrated: true,
        manual: false,
        samples: vec![
            Measured(600),
            Missing,
            Measured(500),
            Estimated(800),
            Measured(0),
            Measured(320),
        ],
    }
}

#[test]
fn clip_only_above_each_arrays_own_limit() {
    let shed = Array {
        limit: 300,
        ..roof()
    };
    assert_eq!(production(&[roof()]), (1320, 1));
    assert_eq!(production(&[roof(), shed]), (2220, 4));
    assert_eq!(production(&[]), (0, 0));
}

#[test]
fn manual_mode_substitutes_for_calibration_only() {
    fn manual() -> Array {
        Array {
            calibrated: false,
            manual: true,
            ..roof()
        }
    }
    assert!(connected(&manual()));
    assert_eq!(production(&[manual()]), (1320, 1));
    let excluded = [
        Array {
            calibrated: false,
            ..roof()
        },
        Array {
            online: false,
            ..manual()
        },
        Array {
            isolated: true,
            ..manual()
        },
        Array {
            limit: 0,
            ..manual()
        },
    ];
    assert!(!excluded.iter().any(connected));
    assert_eq!(production(&excluded), (0, 0));
}

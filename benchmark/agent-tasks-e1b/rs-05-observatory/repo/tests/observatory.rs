// Purpose: Test exposure limits for both filters.
// Invariants: Narrowband exposures can ignore the Moon separation requirement.
// Verify: cargo test --offline --quiet

use observatory::{observable, Target};

fn clear() -> Target {
    Target {
        altitude: 30,
        sun_altitude: -18,
        moon_distance: 45,
        narrowband: false,
        cloud_percent: 0,
    }
}

#[test]
fn cloud_limit_applies_to_both_filters() {
    for narrowband in [false, true] {
        let target = Target {
            narrowband,
            cloud_percent: 20,
            ..clear()
        };
        assert!(observable(&target));
        assert!(!observable(&Target {
            cloud_percent: 21,
            ..target
        }));
        assert!(!observable(&Target {
            cloud_percent: 100,
            ..target
        }));
    }
}

#[test]
fn narrowband_waives_only_moon_distance() {
    assert!(observable(&clear()));
    assert!(!observable(&Target {
        moon_distance: 44,
        ..clear()
    }));
    let near = Target {
        narrowband: true,
        moon_distance: 10,
        cloud_percent: 20,
        ..clear()
    };
    assert!(observable(&near));
    assert!(!observable(&Target {
        altitude: 29,
        ..near
    }));
    assert!(!observable(&Target {
        sun_altitude: -17,
        ..near
    }));
    assert!(!observable(&Target {
        cloud_percent: 21,
        ..near
    }));
}

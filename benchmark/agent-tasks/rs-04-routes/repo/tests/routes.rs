// Purpose: Test delivery slot selection across routes.
// Invariants: The dispatcher takes the first qualifying slot on an active route, including an exact match.
// Verify: cargo test --offline --quiet

use routes::{next_slot, Route, Stop};

fn routes() -> Vec<Route> {
    vec![
        Route {
            active: false,
            stops: vec![Stop {
                postcode: 8010,
                slots: [10].into(),
            }],
        },
        Route {
            active: true,
            stops: vec![
                Stop {
                    postcode: 8011,
                    slots: [11].into(),
                },
                Stop {
                    postcode: 8010,
                    slots: [8, 12, 16].into(),
                },
            ],
        },
        Route {
            active: true,
            stops: vec![Stop {
                postcode: 8010,
                slots: [9, 18].into(),
            }],
        },
    ]
}

#[test]
fn route_priority_outranks_clock_order() {
    assert_eq!(next_slot(&routes(), 8010, 9), Some(12));
    assert_eq!(next_slot(&routes(), 8010, 12), Some(12));
    assert_eq!(next_slot(&routes(), 8010, 13), Some(16));
    assert_eq!(next_slot(&routes(), 8010, 17), Some(18));
}

#[test]
fn a_full_stop_does_not_rule_out_the_rest_of_the_route() {
    let mut schedule = routes();
    schedule[1].stops.push(Stop {
        postcode: 8010,
        slots: [19].into(),
    });
    assert_eq!(next_slot(&schedule, 8010, 17), Some(19));
}

#[test]
fn no_service_outside_the_route_or_after_last_slot() {
    assert_eq!(next_slot(&routes(), 8020, 8), None);
    assert_eq!(next_slot(&routes(), 8010, 19), None);
    assert_eq!(next_slot(&[], 8010, 9), None);
}

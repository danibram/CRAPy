// Purpose: Test webhook retry eligibility.
// Invariants: Retry only transient errors before expiry and wait until the requested timestamp.
// Verify: cargo test --offline --quiet

use webhooks::{should_retry, Delivery};

fn pending(status: u16) -> Delivery {
    Delivery {
        status,
        attempts: 4,
        expired: false,
        retry_after: None,
    }
}

#[test]
fn only_throttling_and_server_errors_are_transient() {
    for status in [429, 500, 503, 599] {
        assert!(should_retry(&pending(status), 100));
    }
    for status in [200, 400, 428, 430, 499, 600] {
        assert!(!should_retry(&pending(status), 100));
    }
}

#[test]
fn retry_after_is_inclusive() {
    for status in [429, 503] {
        assert!(should_retry(&pending(status), 0));
        let job = Delivery {
            retry_after: Some(100),
            ..pending(status)
        };
        assert!(!should_retry(&job, 99));
        assert!(should_retry(&job, 100));
        assert!(should_retry(&job, 101));
    }
}

#[test]
fn expiry_and_attempt_limit_each_stop_delivery() {
    for status in [429, 503] {
        let expired = Delivery {
            expired: true,
            ..pending(status)
        };
        let exhausted = Delivery {
            attempts: 5,
            ..pending(status)
        };
        assert!(!should_retry(&expired, 100));
        assert!(!should_retry(&exhausted, 100));
    }
}

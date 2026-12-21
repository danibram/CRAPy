// Purpose: Test payout validation and error priority.
// Invariants: Report the first error. Account checks precede amount and reference checks.
// Verify: cargo test --offline --quiet

use payouts::{validate, Payout};

fn request() -> Payout<'static> {
    Payout {
        frozen: false,
        verified: true,
        beneficiary: "Ana",
        currency: "EUR",
        cents: 100,
        balance: 500,
        daily_limit: 300,
        reference: "Order 987",
    }
}

#[test]
fn account_checks_take_priority() {
    let frozen = Payout {
        frozen: true,
        verified: false,
        cents: 0,
        ..request()
    };
    assert_eq!(validate(&frozen), Err("account frozen"));
    assert_eq!(
        validate(&Payout {
            verified: false,
            ..request()
        }),
        Err("verification required")
    );
    assert_eq!(
        validate(&Payout {
            beneficiary: "  ",
            ..request()
        }),
        Err("missing beneficiary")
    );
    assert_eq!(
        validate(&Payout {
            currency: "USD",
            ..request()
        }),
        Err("unsupported currency")
    );
    assert_eq!(
        validate(&Payout {
            currency: "GBP",
            ..request()
        }),
        Ok(())
    );
}

#[test]
fn fixing_one_error_reveals_the_next_in_order() {
    let mut payout = Payout {
        verified: false,
        beneficiary: "",
        currency: "USD",
        cents: 0,
        reference: "",
        ..request()
    };
    assert_eq!(validate(&payout), Err("verification required"));
    payout.verified = true;
    assert_eq!(validate(&payout), Err("missing beneficiary"));
    payout.beneficiary = "Ana";
    assert_eq!(validate(&payout), Err("unsupported currency"));
    payout.currency = "GBP";
    assert_eq!(validate(&payout), Err("empty payout"));
}

#[test]
fn amount_limits_include_both_endpoints() {
    assert_eq!(validate(&request()), Ok(()));
    let full = Payout {
        cents: 300,
        balance: 300,
        ..request()
    };
    assert_eq!(validate(&full), Ok(()));
    for (cents, message) in [
        (0, "empty payout"),
        (99, "below minimum"),
        (301, "limit exceeded"),
        (501, "insufficient funds"),
    ] {
        assert_eq!(
            validate(&Payout {
                cents,
                reference: "",
                ..request()
            }),
            Err(message)
        );
    }
}

#[test]
fn reference_requires_text_and_fits_in_35_bytes() {
    for (reference, result) in [
        (" ", Err("missing reference")),
        (&"a".repeat(35), Ok(())),
        (&"é".repeat(18), Err("reference too long")),
    ] {
        assert_eq!(
            validate(&Payout {
                reference,
                ..request()
            }),
            result
        );
    }
}

// Purpose: Check webhook retry eligibility.
// Invariants: Retry only transient errors before expiry and wait until the requested timestamp.
// Verify: cargo test --offline --quiet

pub struct Delivery {
    pub status: u16,
    pub attempts: u8,
    pub expired: bool,
    pub retry_after: Option<u64>,
}

pub fn should_retry(delivery: &Delivery, now: u64) -> bool {
    let transient = delivery.status == 429 || (500..600).contains(&delivery.status);
    !delivery.expired
        && delivery.attempts < 5
        && transient
        && now >= delivery.retry_after.unwrap_or_default()
}

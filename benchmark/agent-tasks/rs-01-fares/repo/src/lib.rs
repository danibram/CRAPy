// Purpose: Calculate taxi fares in cents for a monthly statement.
// Invariants: Distance rounds up to 100 m. Only full waiting minutes count. Vouchers exclude tolls.
// Verify: cargo test --offline --quiet

pub struct Ride {
    pub meters: u32,
    pub waiting_seconds: u32,
    pub night: bool,
    pub airport: bool,
    pub tolls: u32,
    pub voucher: u32,
}

fn ride_cost(
    meters: u32,
    waiting_seconds: u32,
    night: bool,
    airport: bool,
    tolls: u32,
    voucher: u32,
) -> u32 {
    let distance = meters.div_ceil(100) * 15;
    let wait = waiting_seconds / 60 * 35;
    let pickup = if night { 450 } else { 300 };
    let surcharge = if airport { 500 } else { 0 };
    (pickup + distance + wait + surcharge).saturating_sub(voucher) + tolls
}

pub fn statement(rides: &[Ride]) -> u32 {
    let mut total = 0;
    for r in rides {
        total += ride_cost(
            r.meters,
            r.waiting_seconds,
            r.night,
            r.airport,
            r.tolls,
            r.voucher,
        );
    }
    total
}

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

fn ride_cost(ride: &Ride) -> u32 {
    let Ride {
        meters,
        waiting_seconds,
        night,
        airport,
        tolls,
        voucher,
    } = *ride;
    let distance = meters.div_ceil(100) * 15;
    let wait = waiting_seconds / 60 * 35;
    let pickup = if night { 450 } else { 300 };
    let surcharge = if airport { 500 } else { 0 };
    (pickup + distance + wait + surcharge).saturating_sub(voucher) + tolls
}

pub fn statement(rides: &[Ride]) -> u32 {
    rides.iter().map(ride_cost).sum()
}

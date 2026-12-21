// Purpose: Choose targets for telescope exposures.
// Invariants: Narrowband exposures can ignore the Moon separation requirement.
// Verify: cargo test --offline --quiet

pub struct Target {
    pub altitude: i16,
    pub sun_altitude: i16,
    pub moon_distance: u16,
    pub narrowband: bool,
    pub cloud_percent: u8,
}

pub fn observable(target: &Target) -> bool {
    let dark_enough = target.narrowband || target.moon_distance >= 45;
    target.cloud_percent <= 20 && target.altitude >= 30 && target.sun_altitude <= -18 && dark_enough
}

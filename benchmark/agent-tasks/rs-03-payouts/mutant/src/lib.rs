// Purpose: Check payout requests before scheduling transfers.
// Invariants: Report the first error. Account checks precede amount and reference checks.
// Verify: cargo test --offline --quiet

pub struct Payout<'a> {
    pub frozen: bool,
    pub verified: bool,
    pub beneficiary: &'a str,
    pub currency: &'a str,
    pub cents: u64,
    pub balance: u64,
    pub daily_limit: u64,
    pub reference: &'a str,
}

fn check_account(p: &Payout) -> Result<(), &'static str> {
    if p.frozen {
        return Err("account frozen");
    }
    if !p.verified {
        return Err("verification required");
    }
    if p.beneficiary.trim().is_empty() {
        return Err("missing beneficiary");
    }
    if p.currency != "EUR" && p.currency != "GBP" {
        return Err("unsupported currency");
    }
    Ok(())
}

pub fn validate(p: &Payout) -> Result<(), &'static str> {
    check_account(p)?;
    if p.cents == 0 {
        return Err("empty payout");
    }
    if p.cents < 100 {
        return Err("below minimum");
    }
    if p.cents > p.balance {
        return Err("insufficient funds");
    }
    if p.cents >= p.daily_limit {
        return Err("limit exceeded");
    }
    if p.reference.trim().is_empty() {
        return Err("missing reference");
    }
    if p.reference.len() > 35 {
        return Err("reference too long");
    }
    Ok(())
}

//! Purpose: Compare function measurements against the same policy on both sides.
//! Invariants: A newly applicable limit can trigger review even if the value shrinks.
//! Verify: cargo test --locked --test compare --test defaults

use crate::{Bound, Function, Measurement, Policy, health};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComparisonSide {
    Base,
    Candidate,
}

#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct MissingMeasurement {
    pub side: ComparisonSide,
    pub metric: &'static str,
}

#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub struct RuleWorsening {
    pub metric: &'static str,
    pub before: Option<Measurement>,
    pub after: Measurement,
    pub limit: Measurement,
    pub bound: Bound,
    pub line: usize,
}

#[derive(Debug)]
#[non_exhaustive]
pub struct FunctionComparison {
    pub verdict: &'static str,
    pub worsenings: Vec<RuleWorsening>,
    pub errors: Vec<MissingMeasurement>,
}

impl health::Limit {
    fn comparison_bounds(
        &self,
        policy: &Policy,
        base: Option<&Function>,
        candidate: &Function,
        raw_before: Option<Measurement>,
    ) -> Option<(Measurement, Option<Measurement>)> {
        let limit = self.limit?;
        if !policy.applies(self.metric, candidate) {
            return None;
        }
        let before = match base {
            Some(f) if !policy.applies(self.metric, f) => None,
            _ => raw_before,
        };
        Some((limit, before))
    }
}

/// Compares raw measurements for one pair the caller has already matched.
/// Pass `None` for the base when the candidate is a new function.
/// An invalid policy returns an error. Missing required measurements yield `unverified`.
/// The comparison treats nonfinite measurements as missing.
pub fn compare_function(
    base: Option<&Function>,
    candidate: &Function,
    policy: &Policy,
) -> Result<FunctionComparison, String> {
    policy.validate()?;
    let mut worsenings = Vec::new();
    let mut errors = Vec::new();
    let mut base_limits = base.map(|f| health::review_limits(f, policy));

    for rule in health::review_limits(candidate, policy) {
        let raw_before = base_limits
            .as_mut()
            .and_then(Iterator::next)
            .and_then(|rule| rule.value);
        let Some((limit, before)) = rule.comparison_bounds(policy, base, candidate, raw_before)
        else {
            continue;
        };
        let missing_base = base.is_some() && raw_before.is_none();
        if missing_base {
            errors.push(MissingMeasurement {
                side: ComparisonSide::Base,
                metric: rule.metric,
            });
        }
        let Some(after) = rule.value else {
            errors.push(MissingMeasurement {
                side: ComparisonSide::Candidate,
                metric: rule.metric,
            });
            continue;
        };

        // Comparing raw values avoids rounding the excess.
        if !missing_base
            && rule.bound.exceeds_measurement(after, limit)
            && before.is_none_or(|value| rule.bound.exceeds_measurement(after, value))
        {
            worsenings.push(RuleWorsening {
                metric: rule.metric,
                before: raw_before,
                after,
                limit,
                bound: rule.bound,
                line: candidate.evidence_line(rule.metric),
            });
        }
    }

    worsenings.sort_by_key(|rule| rule.metric);
    Ok(FunctionComparison {
        verdict: health::verdict(!errors.is_empty(), !worsenings.is_empty()),
        worsenings,
        errors,
    })
}

mod display;
mod ranges;
pub use ranges::{ChangedHunk, LineChange, TouchedFunctions, touched_functions};

mod identity;
pub use identity::{FunctionLocation, FunctionMatch, match_functions};

mod report;
pub use report::{
    ChangeReport, ChangeStatus, ComparisonError, MetricChange, PathEdit, Scan, compare_changes,
};

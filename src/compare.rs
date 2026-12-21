use crate::{Bound, Function, Measurement, Policy, health};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComparisonSide {
    Base,
    Candidate,
}

#[derive(Debug, PartialEq, Eq)]
pub struct MissingMeasurement {
    pub side: ComparisonSide,
    pub metric: &'static str,
}

#[derive(Debug, PartialEq)]
pub struct RuleWorsening {
    pub metric: &'static str,
    pub before: Option<Measurement>,
    pub after: Measurement,
    pub limit: Measurement,
    pub bound: Bound,
    pub line: usize,
}

#[derive(Debug)]
pub struct FunctionComparison {
    pub verdict: &'static str,
    pub worsenings: Vec<RuleWorsening>,
    pub errors: Vec<MissingMeasurement>,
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
        let before = base_limits
            .as_mut()
            .and_then(Iterator::next)
            .and_then(|rule| rule.value);
        let Some(limit) = rule.limit else { continue };
        let missing_base = base.is_some() && before.is_none();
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
                before,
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

mod ranges;
pub use ranges::{ChangedHunk, LineChange, TouchedFunctions, touched_functions};

mod identity;
pub use identity::{FunctionLocation, FunctionMatch, match_functions};

mod report;
pub use report::{
    ChangeReport, ChangeStatus, ComparisonError, MetricChange, PathEdit, Scan, compare_changes,
};

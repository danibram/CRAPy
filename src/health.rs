//! Purpose: Score functions and evaluate structural and optional limits.
//! Invariants: Scans and comparisons use the same review limits. Only passing functions warn.
//! Verify: cargo test --locked --test defaults --test compare --test cli

use crate::{FileReport, Function, HealthModel, LengthWarning, Policy, scoring};

struct Signal {
    metric: &'static str,
    smell: &'static str,
    value: usize,
    limit: usize,
    enabled: bool,
}

impl Signal {
    fn enabled(&self) -> bool {
        self.enabled
    }

    fn requires_review(&self, f: &Function, p: &Policy) -> bool {
        self.enabled && self.value > self.limit && p.applies(self.metric, f)
    }

    fn warning_limit(
        &self,
        f: &Function,
        p: &Policy,
        length: Option<&LengthWarning>,
    ) -> Option<usize> {
        let configured = match (self.metric, length, &p.warn) {
            ("code_lines", Some(rule), _) => rule.applies(f).then_some(rule.code_lines),
            (_, _, Some(warn)) => warn.get(self.metric).copied(),
            _ => None,
        };
        configured.or((self.metric == "code_lines").then_some(p.code_lines))
    }

    fn penalty(&self) -> u128 {
        let scale = self.limit.max(1);
        let excess = self.value.saturating_sub(self.limit).min(scale);
        (100 * excess as u128).div_ceil(scale as u128)
    }
}

fn signals(f: &Function, p: &Policy) -> [Signal; 7] {
    macro_rules! signal {
        ($field:ident, $smell:literal) => {
            signal!($field, $smell, true, p.$field)
        };
        ($field:ident, $smell:literal, $fallback:expr) => {
            signal!(
                $field,
                $smell,
                p.$field.is_some(),
                p.$field.unwrap_or($fallback)
            )
        };
        ($field:ident, $smell:literal, $enabled:expr, $limit:expr) => {
            Signal {
                metric: stringify!($field),
                smell: $smell,
                value: f.$field,
                limit: $limit,
                enabled: $enabled,
            }
        };
    }
    [
        signal!(cyclomatic, "complex_method", Policy::STRICT_CYCLOMATIC),
        signal!(cognitive, "high_cognitive_complexity"),
        signal!(parameters, "many_arguments", Policy::STRICT_PARAMETERS),
        signal!(code_lines, "long_method"),
        signal!(nesting, "deep_nesting"),
        signal!(
            max_boolean_operators,
            "complex_condition",
            Policy::STRICT_BOOLEAN_OPERATORS
        ),
        signal!(identical_branches, "identical_branches"),
    ]
}

#[cfg(test)]
pub(crate) fn metric_names() -> [&'static str; 7] {
    signals(&Function::default(), &Policy::default()).map(|s| s.metric)
}

pub(crate) fn validate_warnings(policy: &Policy) -> Result<(), String> {
    for (lang, warning) in &policy.length_warnings {
        warning.validate_length(lang, policy)?;
        for (name, value, max) in [
            ("min_cyclomatic", warning.min_cyclomatic, policy.cyclomatic),
            (
                "min_cognitive",
                warning.min_cognitive,
                Some(policy.cognitive),
            ),
            ("min_nesting", warning.min_nesting, Some(policy.nesting)),
        ] {
            let Some(max) = max else { continue };
            if value.is_some_and(|v| v > max) {
                return Err(format!("length_warnings.{lang}.{name} cannot exceed {max}"));
            }
        }
    }
    let rules = signals(&Function::default(), policy);
    for (name, &limit) in policy.warn.iter().flatten() {
        let Some(rule) = rules.iter().find(|s| s.metric == name) else {
            return Err(format!("Unknown structural metric warn.{name}"));
        };
        if rule.enabled && limit >= rule.limit {
            return Err(format!(
                "warn.{name} must be below the review limit of {}",
                rule.limit
            ));
        }
    }
    Ok(())
}

impl LengthWarning {
    fn validate_length(&self, lang: &str, policy: &Policy) -> Result<(), String> {
        if !matches!(lang, "javascript" | "typescript" | "go" | "python" | "rust") {
            return Err(format!("Unsupported language in length_warnings.{lang}"));
        }
        if self.code_lines >= policy.code_lines {
            return Err(format!(
                "length_warnings.{lang}.code_lines must be below {}",
                policy.code_lines
            ));
        }
        Ok(())
    }

    fn applies(&self, f: &Function) -> bool {
        self.min_cyclomatic.is_none_or(|n| f.cyclomatic >= n)
            && self.min_cognitive.is_none_or(|n| f.cognitive >= n)
            && self.min_nesting.is_none_or(|n| f.nesting >= n)
    }
}

pub(crate) fn score_file(file: &mut FileReport, policy: &Policy, model: HealthModel) {
    let mut totals: scoring::Values = [0; 7];
    for f in &mut file.functions {
        let rules = signals(f, policy);
        match model {
            HealthModel::V1 => {
                f.experimental = None;
                let loss = rules.iter().map(Signal::penalty).sum::<u128>();
                f.structural_health = 100.0 - loss.div_ceil(rules.len() as u128) as f64;
            }
            HealthModel::V2 | HealthModel::V3 | HealthModel::V3Language => {
                let values = rules.map(|s| s.value);
                scoring::score(f, &file.language, values, model);
                if file.language == "java" {
                    for (total, value) in totals.iter_mut().zip(values) {
                        *total += value;
                    }
                }
            }
        }
    }
    if model != HealthModel::V1 && file.language == "java" && !file.functions.is_empty() {
        file.estimates = scoring::java_estimates(totals);
        if matches!(model, HealthModel::V3 | HealthModel::V3Language) {
            file.objective_estimates = scoring::java_objectives(&file.functions, totals);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bound {
    Min,
    Max,
}

impl Bound {
    fn as_str(self) -> &'static str {
        match self {
            Self::Min => "min",
            Self::Max => "max",
        }
    }

    fn exceeds<T: PartialOrd>(self, value: T, limit: T) -> bool {
        match self {
            Self::Min => value < limit,
            Self::Max => value > limit,
        }
    }

    pub(crate) fn exceeds_measurement(self, value: Measurement, limit: Measurement) -> bool {
        match (value, limit) {
            (Measurement::Count(v), Measurement::Count(l)) => self.exceeds(v, l),
            (Measurement::Value(v), Measurement::Value(l)) => self.exceeds(v, l),
            _ => unreachable!("a rule uses the same measurement type for its value and limit"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Measurement {
    Count(usize),
    Value(f64),
}

impl Measurement {
    fn as_f64(self) -> f64 {
        match self {
            Self::Count(n) => n as f64,
            Self::Value(v) => v,
        }
    }
}

pub(crate) struct Limit {
    pub metric: &'static str,
    pub value: Option<Measurement>,
    pub bound: Bound,
    pub limit: Option<Measurement>,
}

impl Limit {
    fn max_count(metric: &'static str, value: usize, limit: Option<usize>) -> Self {
        Self {
            metric,
            value: Some(Measurement::Count(value)),
            bound: Bound::Max,
            limit: limit.map(Measurement::Count),
        }
    }

    fn value(metric: &'static str, value: Option<f64>, bound: Bound, limit: Option<u32>) -> Self {
        Self {
            metric,
            value: value.map(Measurement::Value),
            bound,
            limit: limit.map(|n| Measurement::Value(f64::from(n))),
        }
    }
}

fn optional_limits(f: &Function, p: &Policy) -> [Limit; 6] {
    [
        Limit::max_count("exits", f.exits, p.exits),
        Limit::max_count("fan_out", f.fan_out, p.fan_out),
        Limit::value(
            "maintainability",
            f.maintainability,
            Bound::Min,
            p.min_maintainability,
        ),
        Limit::value(
            "halstead_volume",
            f.halstead_volume,
            Bound::Max,
            p.max_halstead_volume,
        ),
        Limit::value(
            "halstead_difficulty",
            f.halstead_difficulty,
            Bound::Max,
            p.max_halstead_difficulty,
        ),
        Limit::value("crap", f.crap, Bound::Max, p.max_crap),
    ]
}

pub(crate) fn review_limits(f: &Function, p: &Policy) -> impl Iterator<Item = Limit> {
    let optional = optional_limits(f, p).into_iter().map(|mut rule| {
        rule.value = rule.value.filter(|value| match value {
            Measurement::Count(_) => true,
            Measurement::Value(value) => value.is_finite(),
        });
        rule
    });
    signals(f, p)
        .into_iter()
        .filter(Signal::enabled)
        .map(|s| Limit::max_count(s.metric, s.value, Some(s.limit)))
        .chain(optional)
}

struct Finding {
    file: String,
    line: usize,
    function: String,
    metric: &'static str,
    value: f64,
    bound: &'static str,
    limit: f64,
}

impl Finding {
    fn for_function(self, f: &Function) -> crate::Finding {
        crate::Finding {
            owner: f.id.clone(),
            file: self.file,
            line: self.line,
            function: self.function,
            metric: self.metric,
            value: self.value,
            bound: self.bound,
            limit: self.limit,
        }
    }
}

pub fn evaluate(
    f: &mut Function,
    p: &Policy,
    length: Option<&LengthWarning>,
    file: &str,
    findings: &mut Vec<crate::Finding>,
    warnings: &mut Vec<crate::Finding>,
    errors: &mut Vec<String>,
) {
    let rules = signals(f, p);
    let before = findings.len();
    let mut incomplete = false;
    let finding = |metric, value, bound, limit, line| Finding {
        file: file.into(),
        line,
        function: f.name.clone(),
        metric,
        value,
        bound,
        limit,
    };
    for s in &rules {
        if s.requires_review(f, p) {
            f.smells.push(s.smell);
            let line = f.evidence_line(s.metric);
            let row = finding(s.metric, s.value as f64, "max", s.limit as f64, line);
            findings.push(row.for_function(f));
        }
    }
    for Limit {
        metric,
        value,
        bound,
        limit,
    } in optional_limits(f, p)
    {
        let Some(limit) = limit.map(Measurement::as_f64) else {
            continue;
        };
        match value.map(Measurement::as_f64) {
            None => {
                incomplete = true;
                errors.push(format!(
                    "{file}:{} {}: required metric {metric} unavailable",
                    f.line, f.name
                ));
            }
            Some(v) if bound.exceeds(v, limit) => {
                let row = finding(metric, v, bound.as_str(), limit, f.line);
                findings.push(row.for_function(f));
            }
            _ => {}
        }
    }
    let review = findings.len() > before;
    f.verdict = verdict(incomplete, review);
    if !review && !incomplete {
        for s in rules {
            if let Some(limit) = s.warning_limit(f, p, length)
                && s.value > limit
            {
                let line = f.evidence_line(s.metric);
                let row = finding(s.metric, s.value as f64, "max", limit as f64, line);
                warnings.push(row.for_function(f));
            }
        }
    }
}

pub fn verdict(incomplete: bool, review: bool) -> &'static str {
    if incomplete {
        "unverified"
    } else if review {
        "review"
    } else {
        "continue"
    }
}

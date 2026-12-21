use crate::{FileReport, Finding, Function, HealthModel, LengthWarning, Policy, scoring};

struct Signal {
    metric: &'static str,
    smell: &'static str,
    value: usize,
    limit: usize,
}

impl Signal {
    fn penalty(&self) -> u128 {
        let scale = self.limit.max(1);
        let excess = self.value.saturating_sub(self.limit).min(scale);
        (100 * excess as u128).div_ceil(scale as u128)
    }
}

fn signals(f: &Function, p: &Policy) -> [Signal; 7] {
    macro_rules! signal {
        ($field:ident, $smell:literal) => {
            Signal {
                metric: stringify!($field),
                smell: $smell,
                value: f.$field,
                limit: p.$field,
            }
        };
    }
    [
        signal!(cyclomatic, "complex_method"),
        signal!(cognitive, "high_cognitive_complexity"),
        signal!(parameters, "many_arguments"),
        signal!(code_lines, "long_method"),
        signal!(nesting, "deep_nesting"),
        signal!(max_boolean_operators, "complex_condition"),
        signal!(identical_branches, "identical_branches"),
    ]
}

#[cfg(test)]
pub(crate) fn metric_names() -> [&'static str; 7] {
    signals(&Function::default(), &Policy::default()).map(|s| s.metric)
}

pub(crate) fn validate_warnings(policy: &Policy) -> Result<(), String> {
    for (lang, warning) in &policy.length_warnings {
        if !matches!(
            lang.as_str(),
            "javascript" | "typescript" | "go" | "python" | "rust"
        ) {
            return Err(format!("Unsupported language in length_warnings.{lang}"));
        }
        if warning.code_lines >= policy.code_lines {
            return Err(format!(
                "length_warnings.{lang}.code_lines must be below {}",
                policy.code_lines
            ));
        }
        for (name, value, max) in [
            ("min_cyclomatic", warning.min_cyclomatic, policy.cyclomatic),
            ("min_cognitive", warning.min_cognitive, policy.cognitive),
            ("min_nesting", warning.min_nesting, policy.nesting),
        ] {
            if value.is_some_and(|v| v > max) {
                return Err(format!("length_warnings.{lang}.{name} cannot exceed {max}"));
            }
        }
    }
    let rules = signals(&Function::default(), policy);
    for (name, &limit) in &policy.warn {
        let Some(rule) = rules.iter().find(|s| s.metric == name) else {
            return Err(format!("Unknown structural metric warn.{name}"));
        };
        if limit >= rule.limit {
            return Err(format!(
                "warn.{name} must be below the review limit of {}",
                rule.limit
            ));
        }
    }
    Ok(())
}

impl LengthWarning {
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
        .map(|s| Limit::max_count(s.metric, s.value, Some(s.limit)))
        .chain(optional)
}

pub fn evaluate(
    f: &mut Function,
    p: &Policy,
    length: Option<&LengthWarning>,
    file: &str,
    findings: &mut Vec<Finding>,
    warnings: &mut Vec<Finding>,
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
        if s.value > s.limit {
            f.smells.push(s.smell);
            findings.push(finding(
                s.metric,
                s.value as f64,
                "max",
                s.limit as f64,
                f.evidence_line(s.metric),
            ));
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
                findings.push(finding(metric, v, bound.as_str(), limit, f.line));
            }
            _ => {}
        }
    }
    let review = findings.len() > before;
    f.verdict = verdict(incomplete, review);
    if !review && !incomplete && (length.is_some() || !p.warn.is_empty()) {
        for s in rules {
            let threshold = match (s.metric, length) {
                ("code_lines", Some(rule)) => rule.applies(f).then_some(rule.code_lines),
                _ => p.warn.get(s.metric).copied(),
            };
            if let Some(limit) = threshold
                && s.value > limit
            {
                warnings.push(finding(
                    s.metric,
                    s.value as f64,
                    "max",
                    limit as f64,
                    f.evidence_line(s.metric),
                ));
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

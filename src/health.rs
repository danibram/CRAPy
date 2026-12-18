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

type Limit = (&'static str, Option<f64>, &'static str, Option<f64>);

fn exceeds(bound: &str, value: f64, limit: f64) -> bool {
    match bound {
        "min" => value < limit,
        _ => value > limit,
    }
}

fn optional_limits(f: &Function, p: &Policy) -> [Limit; 6] {
    [
        (
            "exits",
            Some(f.exits as f64),
            "max",
            p.exits.map(|n| n as f64),
        ),
        (
            "fan_out",
            Some(f.fan_out as f64),
            "max",
            p.fan_out.map(|n| n as f64),
        ),
        (
            "maintainability",
            f.maintainability,
            "min",
            p.min_maintainability.map(f64::from),
        ),
        (
            "halstead_volume",
            f.halstead_volume,
            "max",
            p.max_halstead_volume.map(f64::from),
        ),
        (
            "halstead_difficulty",
            f.halstead_difficulty,
            "max",
            p.max_halstead_difficulty.map(f64::from),
        ),
        ("crap", f.crap, "max", p.max_crap.map(f64::from)),
    ]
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
    for (metric, value, bound, limit) in optional_limits(f, p) {
        let Some(limit) = limit else { continue };
        match value {
            None => {
                incomplete = true;
                errors.push(format!(
                    "{file}:{} {}: required metric {metric} unavailable",
                    f.line, f.name
                ));
            }
            Some(v) if exceeds(bound, v, limit) => {
                findings.push(finding(metric, v, bound, limit, f.line));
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

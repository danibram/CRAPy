//! Purpose: Compute structural health and model estimates from function metrics.
//! Invariants: V2 is the default model. Its point losses sum to 100 minus health.
//! Verify: cargo test --locked --lib scoring::tests

mod objectives;
use crate::Function;
pub(crate) use objectives::java_objectives;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum HealthModel {
    V1,
    #[default]
    V2,
    V3,
    V3Language,
}

impl HealthModel {
    pub fn id(self) -> &'static str {
        match self {
            Self::V1 => "crapy-structural-v1",
            Self::V2 => "crapy-structural-v2",
            Self::V3 => "crapy-structural-v3",
            Self::V3Language => "crapy-structural-v3-language",
        }
    }
}

impl std::str::FromStr for HealthModel {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "v1" => Ok(Self::V1),
            "v2" => Ok(Self::V2),
            "v3" => Ok(Self::V3),
            "v3-language" => Ok(Self::V3Language),
            _ => Err("expected v1, v2, v3 or v3-language"),
        }
    }
}

#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct Contribution {
    pub metric: &'static str,
    pub points: f64,
}

#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct Estimate {
    pub model: &'static str,
    pub value: f64,
    pub intercept: f64,
    pub contributions: Vec<Contribution>,
}

const N: usize = 7;
pub(crate) type Values = [usize; N];

#[derive(Deserialize)]
struct Regression {
    id: String,
    intercept: f64,
    slopes: [f64; N],
}

#[derive(Deserialize)]
struct Models {
    metrics: [String; N],
    scales: [f64; N],
    csharp_method: Regression,
    java_file: [Regression; 2],
}

static MODELS: LazyLock<Models> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../profiles/models-v2.json")).expect("valid embedded models")
});

fn contributions(terms: impl Iterator<Item = (&'static str, f64)>) -> Vec<Contribution> {
    let mut entries: Vec<_> = terms
        .filter(|(_, value)| *value > 0.0)
        .map(|(metric, points)| Contribution { metric, points })
        .collect();
    entries.sort_by(|a, b| b.points.total_cmp(&a.points));
    entries
}

impl Estimate {
    fn from_terms(
        model: &'static str,
        intercept: f64,
        terms: impl Iterator<Item = (&'static str, f64)>,
    ) -> Self {
        let mut total = 0.0;
        let contributions = contributions(terms.inspect(|(_, points)| total += points));
        Self {
            model,
            value: (intercept + total).clamp(0.0, 1.0),
            intercept,
            contributions,
        }
    }
}

fn named_terms(points: [f64; N]) -> impl Iterator<Item = (&'static str, f64)> {
    MODELS.metrics.iter().map(String::as_str).zip(points)
}

impl Regression {
    fn predict(&'static self, counts: Values) -> Estimate {
        let terms = std::array::from_fn(|i| self.slopes[i] * (counts[i] as f64).ln_1p());
        Estimate::from_terms(&self.id, self.intercept, named_terms(terms))
    }
}

pub(crate) fn score(f: &mut Function, language: &str, values: Values, model: HealthModel) {
    if language == "csharp" {
        f.estimates.push(MODELS.csharp_method.predict(values));
    }
    if matches!(model, HealthModel::V3 | HealthModel::V3Language) {
        let applied = crate::dimensions::score(f, language, model);
        f.applied_health_model = Some(applied.id());
        if applied != HealthModel::V2 {
            return;
        }
    }
    score_v2(f, values);
}

fn score_v2(f: &mut Function, values: Values) {
    const BASELINE: Values = [1, 0, 0, 1, 0, 0, 0];
    let load: [f64; N] = std::array::from_fn(|i| {
        let extra = values[i].saturating_sub(BASELINE[i]) as f64;
        extra.ln_1p() / (MODELS.scales[i] - BASELINE[i] as f64).ln_1p()
    });
    let factor = 100.0 / (N as f64 + load.iter().sum::<f64>());
    f.structural_health = N as f64 * factor;
    f.health_points_lost = contributions(named_terms(load.map(|x| x * factor)));
}

pub(crate) fn java_estimates(totals: Values) -> Vec<Estimate> {
    MODELS
        .java_file
        .iter()
        .map(|model| model.predict(totals))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_metrics_match_the_analyzer() {
        let names = crate::health::metric_names();
        assert_eq!(MODELS.metrics, names);
        assert!(MODELS.scales.iter().all(|v| v.is_finite() && *v >= 1.0));
        for model in MODELS.java_file.iter().chain([&MODELS.csharp_method]) {
            assert!(model.intercept.is_finite());
            assert!(model.slopes.iter().all(|v| v.is_finite() && *v >= 0.0));
        }
    }

    #[test]
    fn all_seven_counts_reduce_health_and_explain_the_loss() {
        let mut f = Function::default();
        for index in 0..N {
            let mut values = [1, 0, 0, 1, 0, 0, 0];
            score_v2(&mut f, values);
            assert_eq!(f.structural_health, 100.0);
            for count in [2, 3, 200, usize::MAX] {
                let previous = f.structural_health;
                values[index] = count;
                score_v2(&mut f, values);
                assert!(f.structural_health > 0.0 && f.structural_health < previous);
                let loss = f.health_points_lost.iter().map(|v| v.points).sum::<f64>();
                assert!((loss + f.structural_health - 100.0).abs() < 1e-10);
            }
        }
    }
}

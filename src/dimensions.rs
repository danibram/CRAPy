//! Purpose: Break down v3 structural health by dimension.
//! Invariants: Functions without experimental measurements fall back to v2.
//! Verify: cargo test --locked --lib dimensions::tests

use crate::{Contribution, Function, HealthModel};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct Dimension {
    pub name: &'static str,
    pub health: f64,
    pub points_lost: f64,
}

#[derive(Deserialize)]
struct Profile {
    scales: BTreeMap<String, f64>,
}

static PROFILE: LazyLock<Profile> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../profiles/models-v3.json")).expect("valid v3 profile")
});

#[derive(Deserialize)]
struct LanguageProfiles {
    languages: BTreeMap<String, Profile>,
}

static LANGUAGES: LazyLock<LanguageProfiles> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../profiles/models-v3-language.json"))
        .expect("valid v3 language profiles")
});

fn term(profile: &Profile, metric: &'static str, count: usize) -> Contribution {
    let baseline = usize::from(matches!(metric, "cyclomatic" | "simple_statements"));
    let scale = profile.scales[metric];
    let load = (count.saturating_sub(baseline) as f64).ln_1p() / (scale - baseline as f64).ln_1p();
    Contribution {
        metric,
        points: load,
    }
}

#[derive(Default)]
struct Breakdown {
    dimensions: Vec<Dimension>,
    terms: Vec<Contribution>,
}

impl Breakdown {
    fn group<const N: usize>(&mut self, name: &'static str, terms: [Contribution; N]) {
        let load = terms.iter().map(|t| t.points).sum::<f64>() / N as f64;
        self.dimensions.push(Dimension {
            name,
            health: 100.0 / (1.0 + load),
            points_lost: load,
        });
        for mut term in terms {
            if term.points > 0.0 {
                term.points /= N as f64;
                self.terms.push(term);
            }
        }
    }

    fn apply(mut self, f: &mut Function) {
        let n = self.dimensions.len() as f64;
        let load = self.dimensions.iter().map(|d| d.points_lost).sum::<f64>();
        let factor = 100.0 / (n + load);
        for d in &mut self.dimensions {
            d.points_lost *= factor;
        }
        for t in &mut self.terms {
            t.points *= factor;
        }
        self.terms.sort_by(|a, b| b.points.total_cmp(&a.points));
        f.structural_health = n * factor;
        f.health_points_lost = self.terms;
        f.health_dimensions = self.dimensions;
    }
}

pub(crate) fn score(f: &mut Function, language: &str, model: HealthModel) -> HealthModel {
    let Some(x) = &f.experimental else {
        return HealthModel::V2;
    };
    let key = if language == "tsx" {
        "typescript"
    } else {
        language
    };
    let (applied, profile) = if model == HealthModel::V3Language
        && let Some(local) = LANGUAGES.languages.get(key)
    {
        (model, local)
    } else {
        (HealthModel::V3, &*PROFILE)
    };
    macro_rules! metric {
        ($source:ident.$field:ident) => {
            term(profile, stringify!($field), $source.$field)
        };
    }
    let mut result = Breakdown::default();
    result.group(
        "control_flow",
        [
            metric!(f.cyclomatic),
            metric!(f.cognitive),
            metric!(f.nesting),
        ],
    );
    result.group(
        "expressions",
        [
            metric!(f.max_boolean_operators),
            metric!(x.max_expression_operators),
        ],
    );
    result.group(
        "local_data",
        [
            metric!(f.parameters),
            metric!(x.local_dependency_edges),
            metric!(x.local_reassignments),
        ],
    );
    result.group("size", [metric!(x.simple_statements)]);
    let branches = metric!(f.identical_branches);
    let statements = metric!(x.local_duplicate_statements);
    let strongest = if branches.points >= statements.points {
        branches
    } else {
        statements
    };
    result.group("duplication", [strongest]);
    result.apply(f);
    applied
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Experimental;

    #[test]
    fn each_input_has_a_finite_monotone_load_above_baseline() {
        assert_eq!(PROFILE.scales.len(), 11);
        for (metric, scale) in &PROFILE.scales {
            let baseline = usize::from(matches!(
                metric.as_str(),
                "cyclomatic" | "simple_statements"
            ));
            assert!(scale.is_finite() && *scale > baseline as f64);
            assert_eq!(term(&PROFILE, metric, baseline).points, 0.0);
            let mut last = 0.0;
            for x in [baseline + 1, 10, 1000, usize::MAX] {
                let value = term(&PROFILE, metric, x).points;
                assert!(value.is_finite() && value > last);
                last = value;
            }
        }
    }

    #[test]
    fn duplicate_signals_share_one_dimension() {
        let mut f = Function {
            identical_branches: 1,
            experimental: Some(Experimental::default()),
            ..Default::default()
        };
        assert_eq!(score(&mut f, "go", HealthModel::V3), HealthModel::V3);
        assert_eq!(f.structural_health, 5.0 * (100.0 / 6.0));
        for count in [1, 2, 3] {
            f.experimental.as_mut().unwrap().local_duplicate_statements = count;
            let previous = f.structural_health;
            assert_eq!(score(&mut f, "go", HealthModel::V3), HealthModel::V3);
            assert_eq!(f.health_points_lost.len(), 1);
            if count <= 2 {
                assert_eq!(f.structural_health, previous);
            } else {
                assert!(f.structural_health < previous);
                assert_eq!(f.health_points_lost[0].metric, "local_duplicate_statements");
            }
        }
    }
}

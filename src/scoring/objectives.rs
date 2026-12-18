use super::{Estimate, HealthModel, MODELS, Values};
use crate::Function;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Deserialize)]
struct Objective {
    id: String,
    intercept: f64,
    slopes: BTreeMap<String, f64>,
}

#[derive(Deserialize)]
struct Profile {
    models: [Objective; 3],
}

static PROFILE: LazyLock<Profile> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../profiles/java-objectives.json"))
        .expect("valid Java objective models")
});

pub(crate) fn java_objectives(functions: &[Function], totals: Values) -> Vec<Estimate> {
    let mut inputs: BTreeMap<&str, f64> = MODELS
        .metrics
        .iter()
        .zip(totals)
        .map(|(key, value)| (key.as_str(), value as f64))
        .collect();
    if functions.is_empty() {
        return Vec::new();
    }
    for f in functions {
        if f.applied_health_model != Some(HealthModel::V3.id()) || f.health_dimensions.len() != 5 {
            return Vec::new();
        }
        for d in &f.health_dimensions {
            *inputs.entry(d.name).or_default() += (100.0 - d.health) / 100.0;
        }
    }
    for value in inputs.values_mut() {
        *value = value.ln_1p();
    }
    PROFILE
        .models
        .iter()
        .map(|model| {
            let terms = model
                .slopes
                .iter()
                .map(|(name, slope)| (name.as_str(), slope * inputs[name.as_str()]));
            Estimate::from_terms(&model.id, model.intercept, terms)
        })
        .collect()
}

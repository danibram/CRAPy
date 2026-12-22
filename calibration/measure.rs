//! Purpose: Measure source files for the calibration study.
//! Invariants: Both modes emit the published study header before any measurements.
//! Verify: cargo build --locked --example measure && python3 -I tests/acceptance/cr077_study.py

use crapy::measure_source;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

fn write_header(out: &mut impl Write) -> io::Result<()> {
    #[derive(Deserialize)]
    struct StudyReport {
        header: Value,
    }

    let study: StudyReport =
        serde_json::from_str(include_str!("../research/threshold-results.json"))?;
    writeln!(out, "{}", study.header)?;
    out.flush()
}

fn measure(line: &str, experimental: bool) -> Result<Value, String> {
    let (path, code): (String, String) = serde_json::from_str(line).map_err(|e| e.to_string())?;
    let file = measure_source(&path, &code)?;
    let rows = file
        .functions
        .iter()
        .map(|f| {
            let mut row = json!([
                f.line,
                f.end,
                f.body_fingerprint(),
                f.cyclomatic,
                f.cognitive,
                f.parameters,
                f.code_lines,
                f.nesting,
                f.max_boolean_operators,
                f.identical_branches
            ]);
            if experimental {
                let mut metrics = json!(f.experimental);
                if let Some(fields) = metrics.as_object_mut() {
                    fields.insert("tokens".into(), json!(f.tokens));
                    fields.insert("halstead_difficulty".into(), json!(f.halstead_difficulty));
                }
                row.as_array_mut().unwrap().push(metrics);
            }
            row
        })
        .collect::<Vec<_>>();
    Ok(
        json!({"language":file.language,"grammar":file.grammar_version,"engine":file.engine,"syntax_adaptations":file.syntax_adaptations,"rows":rows}),
    )
}

fn main() -> io::Result<()> {
    let experimental = std::env::args().nth(1).as_deref() == Some("--experimental");
    let mut out = io::stdout().lock();
    write_header(&mut out)?;
    for line in io::stdin().lock().lines() {
        let line = line?;
        let result = std::panic::catch_unwind(|| measure(&line, experimental))
            .unwrap_or_else(|_| Err("Engine panic".into()))
            .unwrap_or_else(|error| json!({"error":error}));
        writeln!(out, "{result}")?;
        out.flush()?;
    }
    Ok(())
}

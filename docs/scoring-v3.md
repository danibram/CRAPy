# Five dimensions of structural health

Use v3 to investigate which part of a function accounts for its score. V2 remains the default. The [comparison with human judgments](../research/scoring-v3.md) found weaker agreement with comprehension errors under v3. Both models leave the decision to the same policy.

```sh
cargo build --release --locked
./target/release/crapy examples/Review.cs --health-model v3 --explain
./target/release/crapy examples/Review.cs --health-model v3 --json
```

[EstimateDays](../examples/Review.cs) scores 70.71 under v3 and passes the default policy. The following two columns answer different questions. Health describes each dimension in isolation. Points lost measure its share of the overall deduction.

| Dimension | Health out of 100 | Points lost overall |
| --- | ---: | ---: |
| `control_flow` | 59.87 | 9.48 |
| `expressions` | 61.06 | 9.02 |
| `local_data` | 77.69 | 4.06 |
| `size` | 67.77 | 6.73 |
| `duplication` | 100.00 | 0.00 |

Here the first two dimensions account for 18.50 of the 29.29 points lost. The method's five simple statements account for 6.73 points. The separate C# predictor still estimates long-method severity at 0.1982. It uses the original features, including body lines. An edit that changes only line breaks can still change this estimate or trigger a line limit.

## Calculate a score from one function

The [Rust implementation](../src/dimensions.rs) uses eleven counts. The table gives each count followed by its fixed reference. The [metric definitions](experimental.md) describe the syntax that the analyzer recognizes.

| Dimension | Counts and references | Combine scaled counts |
| --- | --- | --- |
| Control flow | Cyclomatic complexity 20.5, cognitive complexity 30, nesting 4 | Mean |
| Expressions | Maximum boolean operators 2, maximum expression operators 4.5 | Mean |
| Local data | Parameters 4, local dependency edges 8.5, reassignments 5 | Mean |
| Size | Simple statements 29.5 | Single term |
| Duplication | Identical branches 1, repeated statements 2.5 | Maximum |

Cyclomatic complexity and simple statements each have a baseline of one. All other baselines are zero. A count at its reference contributes one unit of load. Larger counts continue to increase the load.

```text
term = log1p(max(0, count - baseline)) / log1p(reference - baseline)
load = combine the terms in one dimension as shown above
dimension health = 100 / (1 + load)
factor = 100 / (5 + sum of all five loads)
overall health = 5 × factor
points lost by a dimension = load × factor
```

The overall formula takes the mean of the five loads before converting to health. Each dimension has equal influence at the same load. For a mean of three terms, each term contributes its scaled value times the factor divided by three. For duplication, the same statement can appear in both identical branches. Only the larger scaled signal contributes. Identical branches take precedence on a tie.

The [embedded profile](../profiles/models-v3.json) fixes the references. The corpus determined their scale. We chose the grouping, equal influence, baseline and transformation. No human study established universal weights for those choices. A larger control-flow deduction can help a reviewer decide where to look. It cannot establish that the code is incorrect or that a refactor preserves behavior.

## Read the result in Devflow

Rust callers can pass `HealthModel::V3` to `analyze_with_model`. Check the exit code and findings to decide whether to continue. CRAPy never consults Git history or other functions to score a function.

- The report's `health_model` records the request. Under v3, each function also has an `applied_health_model`.
- Functions with [experimental measurements](experimental.md) use `crapy-structural-v3`. Each entry in `health_dimensions` has `name`, `health` and `points_lost`. The usual `health_points_lost` list attributes the same loss by metric. Sum either breakdown once. Display rounding can affect the last decimal.
- For other grammars the function uses `crapy-structural-v2` and omits `health_dimensions`. Text reports name the affected files. A mixed scan's health distribution can include both models. Group by applied model before comparing scores.
- V1 and v2 retain their existing JSON fields. Java file estimates and C# method estimates use the [same fitted models](scoring.md) in v2 and v3. The verdict, policy checks and exit codes follow the [same rules](architecture.md).

The collector can miss language-specific syntax even when a grammar has coverage. Local variable tracking is lexical. Operator counts can overlap, and a single long call chain can fit in one statement. These limitations matter when interpreting a high score.

## Language-specific references

Pass `--health-model v3-language` or `HealthModel::V3Language` for the same formula with [fixed counts for each language](../profiles/models-v3-language.json). For example, 30 simple statements reach the JavaScript reference. The TypeScript reference is 24. A function can lose different points for the same count in these two languages. Compare scores within one language and model.

```sh
./target/release/crapy examples/mixed --health-model v3-language --explain
./target/release/crapy examples/mixed --health-model v3-language --json
```

| Grammar | Applied health model |
| --- | --- |
| JavaScript including JSX, TypeScript including TSX, Go, Python, Rust | `crapy-structural-v3-language` |
| C, C++, C#, Java | `crapy-structural-v3` |
| Other supported grammars | `crapy-structural-v2` |

Read each file's `language` alongside each function's `applied_health_model`. TSX uses the TypeScript references. The CLI names files that use a fallback. Java file estimates still use global v3. Thresholds, coverage and verdicts follow the same rules in every mode.

The [holdout study](../research/language-profiles.md) measures the changes in score. The [external comparison](../research/external-validation.md) found no consistent improvement in agreement with readers. We kept v2 as the default.

## Java file estimates

Run the [shipping example](../examples/Shipping.java) to see how individual measurements affect a file estimate.

```sh
./target/release/crapy examples/Shipping.java --health-model v3 --explain
./target/release/crapy examples/Shipping.java --health-model v3 --json
```

The report keeps the original `estimates` for compatibility. With v3, `files[].objective_estimates` adds three experimental predictions for a Java file. Higher values indicate greater expected difficulty or stronger agreement with splitting the class. The scores estimate human ratings on a 0 to 1 scale. They have no pass threshold.

| Model | Question | Example value |
| --- | --- | ---: |
| `java_file.maintenance_difficulty.v1` | How difficult would this file be to maintain? | 0.2229 |
| `java_file.perceived_difficulty.v1` | How difficult would reviewers expect it to be to understand? | 0.2452 |
| `java_file.split_class.v1` | How strongly would reviewers favor splitting the class? | 0.1925 |

For the splitting estimate, cognitive complexity adds 0.1012 and duplication adds 0.0709. The example repeats `return base + 10` in the same method. Each prediction adds all reported contributions to its own intercept and clips the result to the range from zero to one. The final `v1` in the model ID identifies the first fit of that predictor.

The [Rust implementation](../src/scoring/objectives.rs) aggregates all measured functions in the file, including nested types. Files with no measured functions or incomplete v3 coverage omit the field. The model never reads other files. The [calibration study](../research/objectives.md) explains why these weights apply only to Java files and why a predicted file rating cannot tell us whether somebody understood an individual method.

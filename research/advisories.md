# What popular projects warn about

We added optional warnings to CRAPy. The [example profile](../profiles/advisory-v1/length.toml) warns above 40 code lines on functions that pass every review check. The default still calls for review above 60. The warning preserves all scores and verdicts. Teams can try a stricter threshold before deciding whether to adopt it.

The [follow-up study](warning-calibration.md) tested language-specific rules against fresh blind AI votes on 46 additional projects. It produced a [second opt-in profile](../profiles/advisory-v2/length.toml) for JavaScript, TypeScript, Go, Python and Rust.

## Evidence behind the change

[Muñoz Barón, Wyrich and Wagner](https://arxiv.org/abs/2007.12520) analyzed about 24,000 evaluations of 427 snippets. Cognitive complexity tracked reading time and subjective ratings more consistently than correctness. A [second empirical study](https://doi.org/10.1016/j.jss.2022.111561) found similar prediction performance with and without cognitive complexity when traditional measures were available. Neither result tells us when a reviewer will ask for a change. We kept the seven existing checks and measured the extra work a stricter rule would create.

We inspected the following releases from the [training corpus](../calibration/corpus.tsv). These are examples of project choices. We read configuration files and measured source without running the projects or their linters. A setting in one file cannot establish what every CI job enforces.

| Language | What the repositories configure | What we took from it |
| --- | --- | --- |
| JavaScript | [Chart.js 4.4.8](https://github.com/chartjs/Chart.js/blob/v4.4.8/.eslintrc.yml#L24-L28) warns at complexity 10 and 30 statements. [Node 22.14.0](https://github.com/nodejs/node/blob/v22.14.0/eslint.config.mjs#L145-L151) treats unnecessary `else` after a return as an error. | A numeric warning can coexist with stricter structural rules. CRAPy counts code lines separately from statements. |
| TypeScript | [RxJS 7.8.2](https://github.com/ReactiveX/rxjs/blob/7.8.2/.eslintrc#L27-L28) warns above complexity 8 and treats depth over 5 as an error. [tRPC 10.45.2](https://github.com/trpc/trpc/blob/v10.45.2/.eslintrc.js#L81) sets a three-parameter maximum. | We tried 8 and 3 as separate advisory limits with CRAPy's own counters. Counting rules can differ between analyzers. |
| Go | [GORM 1.25.12](https://github.com/go-gorm/gorm/blob/v1.25.12/.golangci.yml#L1-L5) enables cyclop. [Caddy 2.9.1](https://github.com/caddyserver/caddy/blob/v2.9.1/.golangci.yml#L63-L85) lists it among disabled linters. | Leave extra complexity warnings opt-in. |
| Python | [FastAPI 0.115.11](https://github.com/fastapi/fastapi/blob/0.115.11/pyproject.toml#L192-L206) ignores C901. [Pydantic 2.10.6](https://github.com/pydantic/pydantic/blob/v2.10.6/pyproject.toml#L191-L208) configures McCabe at 14 but its selection list omits C901. | Avoid assuming a configured limit is an active check. CRAPy enables each warning explicitly. |
| Rust | [rust-analyzer 2025-03-10](https://github.com/rust-lang/rust-analyzer/blob/2025-03-10/Cargo.toml#L178-L215) warns on the Clippy complexity group and allows too many arguments. [Cargo 0.86.0](https://github.com/rust-lang/cargo/blob/0.86.0/Cargo.toml#L127-L134) sets individual lint levels. | Let teams choose metrics separately. Clippy's complexity group covers many rules and supplies no single numeric threshold here. |

## Warning volume on the ten releases

Each row covers the roots listed in the [report](advisories.json). We applied the [corpus filters](../calibration/corpus.py), included grammar retries and counted each nonempty function body once within its project. We parsed 2,141 of 2,145 eligible files. Cargo had one rejected file and rust-analyzer had three. We left those files out of the function counts. The ten projects contributed to earlier calibration, so these counts describe workload only.

| Repository | Functions | Default reviews | Lines > 40 | Cyclomatic > 8 | Parameters > 3 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Chart.js | 986 | 37 | 13 | 24 | 94 |
| Node | 6,704 | 508 | 34 | 113 | 284 |
| RxJS | 850 | 17 | 0 | 3 | 10 |
| tRPC | 651 | 21 | 4 | 5 | 0 |
| GORM | 515 | 96 | 3 | 6 | 10 |
| Caddy | 2,077 | 234 | 15 | 41 | 21 |
| FastAPI | 252 | 64 | 1 | 1 | 30 |
| Pydantic | 1,655 | 210 | 11 | 33 | 103 |
| rust-analyzer | 19,754 | 1,225 | 408 | 217 | 526 |
| Cargo | 4,790 | 362 | 56 | 88 | 120 |
| Total | 38,234 | 2,774 | 545 | 531 | 1,198 |

The three warning columns are separate experiments. They can overlap. Each counts only functions that passed the defaults. For example, the parameter warning adds no work in tRPC but adds 30 functions in FastAPI. One Rust project accounts for 408 of 545 length warnings.

## Comparison with strict AI consensus

We reused the [blind AI study](ai-strict.md) with 573 consensus decisions on 600 functions. Each cell gives extra warnings on functions where the AI reviewers requested a change, followed by extra warnings on functions they accepted. These are raw counts. A match does not establish that the reviewers objected to that particular metric.

| Language | Lines > 40 | Cyclomatic > 8 | Parameters > 3 |
| --- | ---: | ---: | ---: |
| JavaScript | 3 / 1 | 1 / 2 | 0 / 4 |
| TypeScript | 4 / 3 | 2 / 2 | 1 / 3 |
| Go | 1 / 3 | 1 / 4 | 0 / 1 |
| Python | 1 / 1 | 2 / 1 | 0 / 12 |
| Rust | 4 / 3 | 3 / 2 | 0 / 1 |
| Total | 13 / 11 | 9 / 11 | 1 / 21 |

The default missed 37 AI requests. The length warning surfaced 13 of those and 11 additional accepted functions. The 40-line alternative came from an earlier study. We examined the other two limits after seeing these votes. This exploratory comparison reuses the panel and provides no independent evidence for changing the defaults. The audit continues to count all 37 misses.

## Reproduction

Use the [calibration environment](review.md#reproduce-the-study). The first check compares the release CLI with the archived decisions, a blocking 40-line limit and the advisory profile. The second [recomputes the tables](../calibration/advisories.py) from the pinned releases and strict AI votes. Neither command needs human votes.

```sh
P=target/calibration/env/bin/python
cargo build --locked --release --example measure --bin crapy
"$P" calibration/ai_strict.py --check
"$P" calibration/advisories.py --check
```

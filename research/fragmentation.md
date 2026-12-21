# E2. Distinguish extraction from fragmentation

The frozen candidate **passed** E2 on ten Python tasks. It penalized nine trivial splits, rewarded nine genuine extractions and penalized one genuine extraction. The candidate stays outside the CRAPy binary.

## Decision

We fixed the formula and decision rule on 2026-12-21 at 23:11:26 UTC, before anyone wrote the examples. Each task contributes one comparison per split against its own base. Ties count in neither direction. A measure must meet all three thresholds.

| Measure | Trivial splits penalized | Genuine extractions improved | Genuine extractions penalized | Passes |
| --- | ---: | ---: | ---: | --- |
| Required out of 10 | At least 8 | At least 8 | At most 1 | |
| Candidate cost | 9 | 9 | 1 | Yes |
| v2 task loss | 8 | 0 | 10 | No |
| v2 worst health | 0 | 10 | 0 | No |

The candidate sums `cognitive² / 20` over the entry function and all its helpers. Each helper adds `1 + max(0, parameters - 2)`. Lower cost wins. The primary comparison, v2 task loss, sums `100 - structural_health` over the same functions. Lower loss wins. V2 worst health takes the minimum health across those functions. Higher health wins.

## Where the candidate went wrong

- In `refund`, the trivial split passes a partial rate to `finish`. Both functions still need the notice period, and `finish` mixes insurance adjustments with fee collection. Splitting cognitive complexity from 12 into 4 and 8 cuts the complexity term from 7.20 to 4.00. The four-parameter helper costs 3, so the split wins by 0.20.
- In `import_row`, the CSV reader requires `import_row(row, number)` to return `(number, status)`. Extracting `order_status(sku, units)` separates validation from line numbering. All 12 cognitive points move to the helper. The complexity term stays at 7.20 and the helper adds 1. The candidate charges for a call without recognizing the caller's contract.

## Scores by task

Each cell lists the base, trivial split and genuine extraction in that order. The table rounds to two decimals. The [record](fragmentation.json) keeps six-decimal scores and the cognitive complexity and parameter count of every function.

| Task | Candidate cost | v2 task loss | v2 worst health |
| --- | ---: | ---: | ---: |
| `parking` | 7.20 / 8.20 / 4.60 | 35.01 / 40.81 / 61.27 | 64.99 / 64.99 / 67.87 |
| `access` | 9.80 / 15.80 / 6.00 | 39.39 / 64.39 / 65.79 | 60.61 / 60.61 / 67.07 |
| `validate_codes` | 7.20 / 8.20 / 4.05 | 35.38 / 41.18 / 58.01 | 64.62 / 64.62 / 69.76 |
| `appointment` | 11.25 / 17.25 / 7.45 | 36.65 / 61.65 / 62.03 | 63.35 / 63.35 / 65.87 |
| `checkout` | 8.45 / 10.25 / 6.25 | 38.93 / 64.90 / 67.36 | 61.07 / 61.51 / 63.85 |
| `refund` | 7.20 / 7.00 / 4.70 | 39.23 / 66.71 / 66.89 | 60.77 / 62.89 / 64.95 |
| `import_row` | 7.20 / 15.20 / 8.20 | 37.33 / 37.33 / 48.96 | 62.67 / 62.67 / 62.73 |
| `count_alerts` | 7.20 / 10.20 / 4.65 | 31.39 / 31.39 / 52.26 | 68.61 / 68.61 / 70.48 |
| `response_hours` | 11.25 / 12.30 / 7.25 | 39.32 / 54.91 / 66.74 | 60.68 / 60.68 / 65.02 |
| `baggage` | 11.25 / 12.30 / 6.85 | 36.43 / 52.01 / 63.25 | 63.57 / 63.57 / 66.06 |

## Limits and reproduction

One AI model wrote the [ten examples](../benchmark/fragmentation.py) and another reviewed the labels. Neither saw the formula. All three variants matched their task's oracle on all 1,556 inputs across the ten tasks. These examples can rule out a measure. They cannot establish that it works on real code.

We used CRAPy 0.2.1 at `54b571d3c173b978f981876037dcd7039f18a8cf` with the default policy, Rust 1.94.0 and Python 3.14.5 on macOS arm64. We included all ten tasks without sampling or exclusions. Run from the repository root.

```sh
cargo build --locked --release -q
python3 benchmark/fragmentation_score.py
python3 -m unittest discover -s benchmark -p 'test_fragmentation*.py'
```

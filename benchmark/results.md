# Refactoring benchmark results

Both implementations matched the oracle on 1,982 input cases across 16 Python pairs. The expected directions are hypotheses. See [the protocol](README.md) for interpretation.

| Model | Expected change in worst health | Expected change in total loss | Conflicting directions |
| --- | ---: | ---: | ---: |
| v1 | 8 of 16 | 8 of 16 | 0 |
| v2 | 10 of 16 | 11 of 16 | 3 |
| v3 | 13 of 16 | 14 of 16 | 3 |
| v3-language | 13 of 16 | 14 of 16 | 3 |

Higher worst health and lower total loss count as improvements. Each cell runs from before to after. An asterisk marks a direction that differs from the hypothesis.

| Task | Expected | Inputs | v1 worst | v1 loss | v2 worst | v2 loss | v3 worst | v3 loss | v3-language worst | v3-language loss |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| guard_clauses | improve | 20 | 100.00 → 100.00 * | 0.00 → 0.00 * | 68.76 → 73.02 | 31.24 → 26.98 | 76.58 → 78.97 | 23.42 → 21.03 | 76.32 → 78.99 | 23.68 → 21.01 |
| remove_identical_branches | improve | 7 | 85.00 → 100.00 | 15.00 → 0.00 | 72.03 → 94.20 | 27.97 → 5.80 | 74.91 → 97.21 | 25.09 → 2.79 | 75.04 → 97.94 | 24.96 → 2.06 |
| share_assignment | improve | 7 | 100.00 → 100.00 * | 0.00 → 0.00 * | 80.93 → 81.39 | 19.07 → 18.61 | 75.47 → 85.35 | 24.53 → 14.65 | 75.00 → 85.74 | 25.00 → 14.26 |
| remove_reassignment | improve | 25 | 100.00 → 100.00 * | 0.00 → 0.00 * | 78.64 → 91.11 | 21.36 → 8.89 | 76.98 → 92.07 | 23.02 → 7.93 | 77.31 → 92.31 | 22.69 → 7.69 |
| factor_guard | improve | 50 | 90.00 → 100.00 | 10.00 → 0.00 | 66.74 → 74.26 | 33.26 → 25.74 | 70.32 → 77.55 | 29.68 → 22.45 | 69.51 → 77.13 | 30.49 → 22.87 |
| flatten_loop | improve | 781 | 100.00 → 100.00 * | 0.00 → 0.00 * | 72.05 → 69.52 * | 27.95 → 30.48 * | 77.77 → 72.24 * | 22.23 → 27.76 * | 77.17 → 71.19 * | 22.83 → 28.81 * |
| name_expression | improve | 21 | 100.00 → 100.00 * | 0.00 → 0.00 * | 94.20 → 92.29 * | 5.80 → 7.71 * | 86.39 → 86.61 | 13.61 → 13.39 | 84.78 → 86.28 | 15.22 → 13.72 |
| extract_responsibilities | improve | 360 | 100.00 → 100.00 * | 0.00 → 0.00 * | 71.39 → 76.47 | 28.61 → 54.84 * | 70.28 → 81.61 | 29.72 → 42.21 * | 70.26 → 80.84 | 29.74 → 41.77 * |
| forwarding_layers | worsen | 21 | 100.00 → 100.00 * | 0.00 → 0.00 * | 94.20 → 94.20 * | 5.80 → 17.39 | 93.51 → 93.51 * | 6.49 → 12.07 | 93.37 → 93.37 * | 6.63 → 10.75 |
| fragment_gap | worsen | 25 | 100.00 → 100.00 * | 0.00 → 0.00 * | 79.08 → 82.00 * | 20.92 → 35.77 | 80.57 → 85.63 * | 19.43 → 26.65 | 80.72 → 85.13 * | 19.28 → 25.79 |
| add_identical_branches | worsen | 21 | 100.00 → 85.00 | 0.00 → 15.00 | 94.20 → 72.03 | 5.80 → 27.97 | 93.51 → 72.69 | 6.49 → 27.31 | 93.37 → 72.33 | 6.63 → 27.67 |
| rename | tie | 125 | 100.00 → 100.00 | 0.00 → 0.00 | 78.44 → 78.44 | 21.56 → 21.56 | 81.26 → 81.26 | 18.74 → 18.74 | 81.02 → 81.02 | 18.98 → 18.98 |
| comment | tie | 125 | 100.00 → 100.00 | 0.00 → 0.00 | 78.44 → 78.44 | 21.56 → 21.56 | 81.26 → 81.26 | 18.74 → 18.74 | 81.02 → 81.02 | 18.98 → 18.98 |
| relocate | tie | 125 | 100.00 → 100.00 | 0.00 → 0.00 | 78.44 → 78.44 | 21.56 → 21.56 | 81.26 → 81.26 | 18.74 → 18.74 | 81.02 → 81.02 | 18.98 → 18.98 |
| wrap_expression | tie | 125 | 100.00 → 100.00 | 0.00 → 0.00 | 78.44 → 75.83 * | 21.56 → 24.17 * | 81.26 → 81.26 | 18.74 → 18.74 | 81.02 → 81.02 | 18.98 → 18.98 |
| pack_statements | tie | 144 | 100.00 → 100.00 | 0.00 → 0.00 | 88.31 → 91.11 * | 11.69 → 8.89 * | 83.88 → 83.88 | 16.12 → 16.12 | 84.49 → 84.49 | 15.51 → 15.51 |

## Experimental measurements

The table sums nesting area, repeated statements, body lines and tokens across each task. Expression complexity uses the largest operator count. A missing measurement appears as n/a.

| Task | Nesting area | Max expression operators | Repeated statements | Body lines | Tokens |
| --- | ---: | ---: | ---: | ---: | ---: |
| guard_clauses | 48 → 25 | 1 → 1 | 0 → 0 | 7 → 7 | 27 → 29 |
| remove_identical_branches | 32 → 0 | 0 → 0 | 1 → 0 | 4 → 1 | 32 → 10 |
| share_assignment | 27 → 16 | 0 → 0 | 1 → 0 | 5 → 4 | 44 → 33 |
| remove_reassignment | 8 → 0 | 1 → 1 | 0 → 0 | 5 → 1 | 16 → 9 |
| factor_guard | 0 → 0 | 9 → 4 | 0 → 0 | 1 → 1 | 24 → 10 |
| flatten_loop | 39 → 32 | 1 → 4 | 0 → 0 | 6 → 6 | 23 → 25 |
| name_expression | 0 → 0 | 8 → 2 | 0 → 0 | 1 → 2 | 26 → 13 |
| extract_responsibilities | 46 → 29 | 3 → 3 | 0 → 0 | 11 → 9 | 50 → 51 |
| forwarding_layers | 0 → 0 | 1 → 1 | 0 → 0 | 1 → 3 | 4 → 14 |
| fragment_gap | 8 → 8 | 1 → 1 | 0 → 0 | 4 → 5 | 15 → 24 |
| add_identical_branches | 0 → 15 | 1 → 1 | 0 → 1 | 1 → 4 | 4 → 15 |
| rename | 0 → 0 | 3 → 3 | 0 → 0 | 1 → 1 | 8 → 8 |
| comment | 0 → 0 | 3 → 3 | 0 → 0 | 1 → 1 | 8 → 8 |
| relocate | 0 → 0 | 3 → 3 | 0 → 0 | 1 → 1 | 8 → 8 |
| wrap_expression | 0 → 0 | 3 → 3 | 0 → 0 | 1 → 4 | 10 → 10 |
| pack_statements | 0 → 0 | 1 → 1 | 0 → 0 | 3 → 1 | 14 → 16 |

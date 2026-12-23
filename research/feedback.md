# CR-066. How feedback changed the code

CRAPy's feedback led to code that two models preferred over code written with test results alone. Extraction hints showed no added gain. They lost 9 of 12 tasks against CRAPy's findings alone. A single sentence asking for maintainable code did about as well as the hints. The E8 protocol did not include a direct comparison of `crapy` and `sentence`.

We ran `claude-sonnet-5-6` three times per arm on 12 tasks written for E8, six in Python and six in TypeScript. These results do not extend to other models, other languages or large repositories.

## What the agent saw

In all four arms, the agent ran `./check` before and after editing. In `none` and `sentence`, it saw only test results. The prompt for `sentence` added "Leave the code you touch easy to maintain." In `crapy` and `hints`, the agent also saw CRAPy's findings and warnings. Only `hints` suggested which lines to extract.

## Blind comparisons

For each task and repeat, `claude-opus-5-6` and `gpt-6.3-astra` saw the request and the two final versions without tests or arm labels. Each judge saw both orders. A change of answer counted as a tie. The judges changed their answers in 19 of 288 decisions and agreed on 130 of 144 comparisons after that adjustment.

| First arm vs second | Wins | Losses | Ties | Order changes | Judges agreed |
| --- | ---: | ---: | ---: | ---: | ---: |
| crapy vs none | 12 of 12 | 0 of 12 | 0 of 12 | 0 of 72 | 36 of 36 |
| hints vs none | 12 of 12 | 0 of 12 | 0 of 12 | 1 of 72 | 35 of 36 |
| hints vs crapy | 1 of 12 | 9 of 12 | 2 of 12 | 7 of 72 | 31 of 36 |
| hints vs sentence | 4 of 12 | 6 of 12 | 2 of 12 | 11 of 72 | 28 of 36 |

We scored each judge's decision as +1 for the first arm, -1 for the second or 0 for a tie. Across both judges and three repeats, a positive sum meant a win for the first arm, a negative sum a loss and zero a tie.

Before collecting votes, we required at least eight task wins, at most two losses and at least as many trials passing both test suites as the other arm. Both `crapy` and `hints` cleared that bar against `none`. To show an added gain, `hints` also had to clear it against `crapy`.

## Complexity left behind

We measured the most complex function in each trial's final code. Every task started with a function above the default cognitive complexity limit of 20, at 22 to 29.

| Arm | Above 20 | Median |
| --- | ---: | ---: |
| none | 33 of 36 | 29.5 |
| sentence | 13 of 36 | 13 |
| crapy | 0 of 36 | 9 |
| hints | 0 of 36 | 11 |

In `crapy` and `hints`, `./check` failed while a function stayed above the limit. These counts show that the agent acted on the findings. The blind comparisons show whether the result was better.

## Trial totals

All 144 trials passed the original and hidden tests. In 13 sessions the runner stopped the process group after the agent's final reply, causing exit code 143. No trial hit the 900-second or $1 limit. The service never interrupted the study.

| Arm | Passed both | Seconds | Cost in USD | Checks | Checks showing hints | Exit 143 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| none | 36 of 36 | 615.8 | 2.8701 | 80 | 0 | 2 |
| sentence | 36 of 36 | 874.7 | 3.7215 | 88 | 0 | 6 |
| crapy | 36 of 36 | 829.5 | 3.4855 | 85 | 0 | 1 |
| hints | 36 of 36 | 835.2 | 3.5751 | 91 | 36 | 4 |

## Why the hints may have lost

The hint names specific lines to extract and says "Stop here" once both functions meet the limits. The agent may have stopped there. Across 36 matched pairs, peak cognitive complexity with hints was higher than with findings alone in 18, lower in 9 and unchanged in 9. Maximum nesting increased in 8 and never decreased. The maximum parameter count among new functions averaged 2.22 in both arms. These counts cannot establish why the agent stopped.

## Replay

Run `python3 -I tests/acceptance/cr066.py` from the repository root to recompute the decision offline. [The study record](feedback.json) includes the trials, token counts, function counts, complexity measurements and all 576 votes with reasons.

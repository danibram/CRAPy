# Independent review decisions

We reserved this study for future validation. The [five-language decision](ai-strict.md) uses strict AI consensus and can proceed without these forms. No human votes have entered this study. The [frozen protocol](confirmation.json) covers 291 functions across 30 [source releases](../calibration/confirmation.tsv). The [evaluator](../calibration/confirmation.py) compares decisions without fitting a threshold to these votes. It leaves the CLI unchanged.

The [AI experiment](ai-review.md) used the same task IDs in a separate vote archive. Both the offline form and the human importer reject votes marked as AI. Older exports lack a reviewer type and the importer still accepts them. File labels cannot authenticate a reviewer.

## Reviewing a function

Open the local HTML file in a browser. Choose a language and a distinct alias. Judge whether you would ask for a structural change before accepting the function. Ignore formatting, naming and behavioral correctness for this question. Choose insufficient context when the excerpt does not support a decision. A request requires a reason.

Review independently. Do not read the analyst's key, other reviewers' votes or the rules below before voting. You can cover one language. Download your JSON before closing the tab. To continue, reopen the page and use "Retomar desde JSON". The page runs offline. Keep the latest export for each reviewer when files overlap. It cannot verify the identity behind an alias.

## Assigning reviews

The preparation command writes `target/reviews/confirmation/batches.zip`. It contains 30 standalone HTML files with up to ten functions each. JavaScript, Go and Rust have five batches each, TypeScript has eight and Python has seven. The batches preserve the original order within each language and cover every function once.

Give each batch to two different people who know that language. Each reviewer should keep the same alias across batches and return the JSON from each file. The page locks the alias after the first download or import. The complete form and the batches share task IDs. Assign each person a given function only once across both formats.

## Sampling and scope

Each language has six projects absent from both the original corpus and the 720 archived decisions. We screened source releases for readable archives and enough measurable functions in each length band. This selection favors projects the parser can handle. For example, the JavaScript screen encountered many rejected files in older Babel and GraphQL.js releases. Use the separate [parser audit](quality-audit.md) for parsing rates.

We excluded generated files, tests and repeated bodies under the [corpus filters](../calibration/corpus.py). We also removed bodies seen in the original sample of the same language, including training, holdout and archive cases. We sample functions with 1 to 5, 6 to 15, 16 to 40 and 41 to 110 measured body lines. A snippet includes the original lines from the start to the end of the function. Nested functions can appear in both a parent and a separate excerpt. The code can reveal a project's identity.

| Language | Functions | Default flags | Additional candidate flags |
| --- | ---: | ---: | ---: |
| JavaScript | 48 | 11 | 0 |
| TypeScript | 79 | 11 | 31 |
| Go | 48 | 13 | 0 |
| Python | 68 | 14 | 20 |
| Rust | 48 | 10 | 0 |

An initial draw of two functions per project and band produced only one extra flag in each candidate language. Before collecting votes, we split each band into functions newly flagged by the candidate and all others. We sampled up to two from each nonempty group with seed 437. The table counts sampled flags. It cannot estimate their frequency in ordinary work.

The [proposed rules](review-signals.md) add a flag above four local dependency edges in TypeScript or 14 simple statements in Python. The three other languages use the default alone. For each project and band, each group receives its original fraction of the eligible functions in that band. Its weight is divided equally among its cases with consensus. Thus projects count equally and each band within a project counts equally. The raw counts and unweighted rates remain visible under `raw`.

## Decision criteria

Each function needs votes from at least two distinct aliases. Two matching decisions and no opposing decision establish consensus. An abstention contributes no decision. The evaluator reports missing votes, absent consensus for a whole group or fewer than two projects for either outcome before computing the comparison.

We use the [audit targets](quality-audit.md#acceptance-criteria) of at least 0.65 balanced accuracy, 0.60 sensitivity and 0.60 specificity. A new rule must also have a positive lower bound for the change in balanced accuracy across 2,000 paired project resamples. We require an improvement after removing each project in turn. Six projects provide limited precision. Reviewer dependence, selective abstentions and project selection remain sources of uncertainty. Meeting these working targets does not authorize an automatic merge or a default policy change.

## Reproduction

Use the [calibration environment](review.md#reproduce-the-study). The first preparation can fetch pinned archives for both the original corpus and this study. The commands verify the frozen sample and create a local HTML file and a separate analyst's key. Share only the HTML file with reviewers.

The `--check` command also runs the release CLI on the original files. For all 291 functions it verifies the source range, language profile, seven policy counts and default verdict. It checks the extra metric and proposed decision in TypeScript and Python. These checks cover implementation consistency. Only the votes can tell us whether reviewers agree with the decisions.

```sh
P=target/calibration/env/bin/python
cargo build --locked --release --example measure --bin crapy
"$P" calibration/confirmation.py --prepare
"$P" calibration/confirmation.py --check
open target/reviews/confirmation/index.html
```

Keep these exports separate from the [pilot ballots](review.md#blind-review). The importer verifies the key and study identifiers and rejects repeated votes from an alias. To evaluate the downloaded files, run the following command.

```sh
"$P" calibration/confirmation.py --votes ~/Downloads/crapy-4717fb71-*.json
```

You can also run `"$P" calibration/confirmation.py --directory ~/Downloads`. This reads matching exports in that directory and accepts an empty set. The `missing_votes_by_batch` field counts how many more submissions each batch needs for two per function. An abstention counts as a submission. The consensus check still requires two matching decisions and no opposing decision.

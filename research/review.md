# Calibrating the review decision

Keep the current policy. We tested 720 functions from 356 repositories against decisions recorded on pull requests. The default limits flagged 90 of 206 functions linked to requests for structural changes. They also flagged 158 of 514 functions linked to approvals. Even in this selected sample, passing the limits missed more than half the requests.

A review state applies to the whole PR. An inline comment tells us which function the reviewer discussed. We use that combination as indirect evidence. The [blind review](#blind-review) asks about a specific function directly. This report contains no new votes from that exercise.

The [follow-up study](review-signals.md) checks five more measurements, excludes the held-out reviewers from training and prepares a second blind sample. Only 20 request and approval pairs in this archive share a language, project and reviewer.

## Results on held-out repositories

Each cell under a decision rule reports balanced accuracy, the mean of the fraction of requests flagged and the fraction of approvals passed. A rule that always flags or always passes scores 0.500. Each function contributes one observation. Some repositories appear in more than one language.

| Language | Repositories | Requests | Approvals | Default | Lines alone | Scale all limits | Change one limit |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| JavaScript | 32 | 19 | 31 | 0.533 | 0.216 | 0.525 | 0.565 |
| TypeScript | 141 | 80 | 183 | 0.566 | 0.463 | 0.566 | 0.586 |
| Go | 57 | 38 | 84 | 0.576 | 0.598 | 0.559 | 0.526 |
| Python | 96 | 39 | 139 | 0.552 | 0.533 | 0.499 | 0.435 |
| Rust | 50 | 30 | 77 | 0.588 | 0.601 | 0.440 | 0.493 |

The default caught 38 of 95 requests about reuse, 31 of 58 about simplification and 21 of 53 about splitting or inlining code. A function can meet every local limit while duplicating work in another file. These data do not establish which individual metric triggered the reviewer.

Changing one limit per language helped JavaScript and TypeScript in the full comparison. In JavaScript, the new rule flagged two fewer approvals while still catching 8 of 19 requests. In TypeScript, it flagged 14 fewer approvals but missed three more requests. The full-sample fit raised the line limit from 60 to 120 for both languages. These fits use the entire sample and do not supply the held-out results.

Both gains reversed when we repeated the experiment without the largest project for each language. Removing six JavaScript cases from `github/gh-aw` gave 0.551 for the default and 0.511 for changing one limit. Removing 31 TypeScript cases from `liam-hq/liam` gave 0.555 and 0.497. The [full report](review-results.json) includes the omitted projects, fitted limits, classification counts and paired intervals. We did not ship new blocking limits.

## How we matched reviews to functions

We used [AIDev v5 by Hao Li, Haoxiang Zhang and Ahmed E. Hassan](https://huggingface.co/datasets/hao-li/AIDev/tree/b8dc67df93e7c11f6f20c84129db7232eb1ec253), distributed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The [loader](../calibration/review_data.py) joins and filters three tables, matches source snapshots and derives the [observations](review-observations.json). The input hashes and review IDs identify the originals. The repository excludes comment text and source snapshots.

1. Join `pr_reviews`, `pr_review_comments` and `pull_request` by review and PR IDs. Require the same account on the review and the root inline comment. Keep user accounts other than the PR author and screen bot-like handles. Account type cannot establish who wrote each comment or whether the reviewer used automation. AIDev attributes these PRs to coding agents.
2. Keep comments ending on an added line. For `APPROVED`, accept a discussion on that line as a comparison case. Approval can include suggested changes. For `CHANGES_REQUESTED`, use the English search terms in the loader to find possible structural requests. This excludes many other requests. We never infer approval from a merge, silence or lack of comments.
3. Fetch the original file at the comment's `original_commit_id`. Check the new side of the diff through the anchor against the source, allowing CRLF normalization. Select the unique innermost function containing the line. This rule can assign a discussion of an enclosing function to a callback. It cannot resolve the reviewer's intent from a line number.
4. Codex classified the candidate requests from comment excerpts before comparing scores. The [locked assessments](../calibration/review-lock.tsv) distinguish requests to reuse shared logic, simplify local expressions or control flow, and change function boundaries. We omitted ambiguous cases, explicit nits, formatting, documentation and behavior-only changes. This classification has no independent second rater. The GitHub decision comes from the original account. The reason labels are Codex interpretations.
5. Keep the earliest eligible comment per PR, breaking timestamp ties by comment ID. Remove repeated bodies within each language. A later approval cannot add another observation for a selected PR.

The query returned 1,789 candidate comments on 1,445 source versions. Of those versions, 42 were unavailable and two exceeded the one-million-byte limit. At comment level we lost 48 to unavailable sources, two to size, three to parser errors, three to diff mismatch, 363 to missing or ambiguous ranges and three to empty or generated code. We omitted 280 requests outside the rubric and 367 further anchors on selected PRs. No repeated body remained across selected PRs.

This sample overrepresents code that attracted discussion. A request can cover multiple issues, and reviewers can recur across projects. The sample cannot estimate review prevalence, the chance that an ordinary function will be rejected, or a safe threshold for automatic acceptance.

## Can the archive supply two reviewers per function?

We checked this before selecting one comment per PR. Of 8,156 inline comments that passed the account, decision, language and added-line filters, four of 5,273 PR, file and commit combinations had comments from multiple accounts. After the structural search, just one of 1,445 combinations had two accounts. They commented on different Go functions.

The [overlap check](../calibration/review_overlap.py) also compares identical function excerpts across revisions, paths and PRs. It uses the same task ID as the blind form, including language, body fingerprint and source lines with normalized line endings. Of the 1,789 candidate comments, 1,367 mapped to 1,273 distinct excerpts. We included mapped comments even when the later classification omitted them. Each excerpt had just one account. None matched a task in the 291-function [human study](confirmation.md) or the 600-function [strict AI study](ai-strict.md).

| Language | Mapped comments | Distinct excerpts | Excerpts with two or more accounts |
| --- | ---: | ---: | ---: |
| JavaScript | 86 | 83 | 0 |
| TypeScript | 501 | 464 | 0 |
| Go | 231 | 224 | 0 |
| Python | 330 | 310 | 0 |
| Rust | 219 | 192 | 0 |

These counts apply to the selected comments. The search can miss requests expressed in other terms. Even two accounts discussing the same code would not establish blind, independent review. The [report](review-overlap.json) stores aggregate counts and input hashes. To reproduce it after setting up the environment below, run the following commands.

```sh
"$P" calibration/confirmation.py --prepare
"$P" calibration/ai_strict.py --prepare
"$P" calibration/review_overlap.py --check
```

## Fitting protocol

The [evaluator](../calibration/review.py) uses the seven default structural counts in [measurement order](../calibration/corpus.py). Each language has its own leave-one-repository-out comparison. Each fold chooses a candidate on training projects only. We pool the held-out predictions for the table. The decision uses strict greater-than for every limit. Health scores and optional policy checks play no part.

- The line baseline tries 60, 40, 30, 20, 15, 10, 5, 0, 90 and 120 lines.
- The joint rule multiplies every limit by 1, 1.25, 0.75, 1.5, 0.5, 2 or 0.25 and rounds down. Identical branches retain a limit of zero.
- The follow-up experiment changes one limit at a time with the same factors. We added this comparison after inspecting the joint rule. It needs confirmation on new data.
- Ties favor the first candidate in the listed order, starting with the default. Single-limit ties within a factor follow measurement order. Maximizing balanced accuracy gives the same weight to each outcome. A team with different review costs may prefer another trade-off.

The paired intervals resample complete projects 2,000 times with seed 437. They describe changes in balanced accuracy relative to the default using the existing held-out predictions. Training sets overlap. The intervals omit uncertainty from refitting, comment classification and selection of candidate rules. We skip draws missing one class. We also refit without the project with the most observations in each language.

## Reproduce the study

Use Python 3.13 and the [pinned packages](../calibration/requirements.txt). The short check reads the committed measurements and needs no source downloads. The full replay needs the Rust measurement binary, curl, three Parquet files totaling about 901 MB and the pinned GitHub files. Downloads stay in `target/reviews`. The loader reads project source as text and never runs it.

```sh
P=target/calibration/env/bin/python
test -x "$P" || uv venv --python 3.13 target/calibration/env
uv pip install --python "$P" -r calibration/requirements.txt
"$P" calibration/review.py --check
cargo build --release --locked --example measure --bin crapy
"$P" calibration/review.py --replay --check
"$P" -m unittest discover -s calibration
```

Omit `--check` to rewrite results. With `--replay` the script also regenerates observations. A changed snapshot or a missing file that previously matched stops replay. A cached unavailable status keeps the original exclusion.

## Blind review

[The ballot builder](../calibration/ballot.py) draws 12 functions per language with seed 437. Six come from different archived PR projects and six from the [reserved corpus](../calibration/corpus.tsv), two per project. It excludes repeated bodies and skips generated files. The archive sample tests agreement with the proxy. The corpus sample broadens the mix of code. The small pilot measures agreement and missing context. It cannot establish a production threshold.

```sh
"$P" calibration/ballot.py --prepare
open target/reviews/blind/index.html
```

Reviewers use the local Spanish form independently. The page shows the language and original function lines. It hides repository metadata, previous decisions and scores. The code itself can contain identifying text. Keep `key.json` with the analyst. The page makes no network requests. It keeps votes in memory until the tab closes. Each reviewer chooses a distinct alias and downloads a JSON file before leaving. Keep the latest export per reviewer when votes overlap.

The question asks whether to request structural changes before accepting the function. Reviewers can accept, request a change with a reason, or say they lack context. An alias identifies a ballot by convention. The tool cannot verify that two aliases represent different people.

```sh
"$P" calibration/ballot.py --votes target/reviews/votes/*.json
```

The importer checks study and task IDs, rejects duplicate votes, and counts abstentions and disagreements separately. A function needs two matching decisive votes and no opposing vote to enter this analysis. The report compares direct votes with the archived decisions where available. It fits the direct decisions separately and reports `insufficient_projects` unless each class appears in at least two projects. No blind votes enter the historical results.

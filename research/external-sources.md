# External evidence for five languages

The TypeScript experiment tests whether people can summarize four programs. The JavaScript study tests differences between coding styles. The Python sample contains readability ratings from many repositories. Go readers scored snippets and Rust readers answered tracing questions. None of the studies asks whether a reviewer would block a change or split a Java class. Those questions need different labels.

| Source | Published material checked | Unit of evidence |
| --- | --- | --- |
| [Flint, Dyer and Sharif](https://arxiv.org/abs/2602.04824) | Four TypeScript tasks, each with and without type annotations | Correctness of a participant's summary of one task |
| [How Readable](https://howreadable.com/experiment/) | 36 pairs of JavaScript snippets across six constructs | Aggregate time or accuracy for a construct and variant |
| [CodeQual](https://github.com/dannybrahman/codequal-dataset) | 240 Python submissions from CodeSearchNet with 720 readability ratings | A reader's rating of a submission |
| [Go readability survey](https://github.com/piternet/code-readability-thesis/tree/374c113682c9bcf5a2ccbd026d4f7b795cc0e7a8) | 12 snippets and 79 complete survey rows | A rating of one snippet |
| [Profiling Programming Language Learning](https://arxiv.org/abs/2401.01257) | 64 Rust tracing questions with answer keys and accuracy | Accuracy for one tracing program |

The counts here describe the source material before CRAPy filters it. The [validation results](external-validation.md) give the final counts and comparisons. The [earlier calibration](objectives.md) used Java and C# judgments. The five studies below provide separate evidence. We checked named repositories against [the corpus used for structural scales](../calibration/corpus.tsv). A repository name check cannot rule out code copied between projects.

## TypeScript comprehension

[The study](https://arxiv.org/pdf/2602.04824) describes how the authors reformatted source files and varied type annotations. [The replication package](https://zenodo.org/records/17315820) contains the [tasks and scoring artifacts](https://zenodo.org/api/records/17315820/files/replication-pkg.zip/content) separately from the much larger eye-tracking archive.

The file `tasks/comprehension/original/sources.md` traces the four tasks to [dynamo-types](https://github.com/balmbees/dynamo-types/blob/c0834b2493fa75b1d965678df1dcc0a535419c80/src/query/batch_get.ts), [codacy-eslint](https://github.com/codacy/codacy-eslint/blob/7df699a21ea4190f394a0b3a48c6ec74deaf10bb/src/convertResults.ts), a [file operations gist](https://gist.github.com/masonkmeyer/340c251b46440839f80e372b4f59ed09) and a [vector gist](https://gist.github.com/Leopotam/64b958d9362e6d9edf142296962f932b). None of these sources appears in the corpus manifest. Use the study variants that participants saw. Exclude bundled dependencies, training exercises and bug localization tasks.

The authors' `analyses/rq2.py` takes the final result from `rater_3_tiebreak` in the comprehension validation JSON. We counted 56 correct summaries and 32 incorrect summaries from 22 participants. The paper reports that the researchers brought in a second human rater after poor agreement with model judgments on comprehension. Human agreement rose from 0.42 to 0.90 after discussion.

The same people saw multiple tasks. The 88 answers cover only four independent code tasks. Keep both versions of each task together and avoid assigning a program-wide outcome to every function in the file.

## JavaScript reading time and accuracy

[The protocol](https://howreadable.com/experiment/methodology.html) randomly assigned one version of an ES5 exercise to each reader. Participants predicted the final value of a variable. The authors measured reading time only for correct predictions and removed outliers. [The results](https://howreadable.com/results/) describe 545 participants.

The [snippet page](https://howreadable.com/snippets/) includes only experiments with statistically significant results. Each published construct has six pairs. The six result tables give aggregate differences. Treating every pair as a new human observation would multiply the apparent evidence.

For chained calls, 89.2% of responses were correct and correct readers took 30.5 seconds on average. For intermediate variables the figures were 93.8% and 39.3 seconds. Speed and accuracy favor different variants. Keep these outcomes separate. The exercises are study examples without repository identifiers.

## Python readability

[CodeQual's archive](https://zenodo.org/api/records/17765078/files/codequal_dataset.zip/content) contains five test files. We counted 656 submissions and 655 with human ratings. One CodeNet row lacks the human field. The [authors](https://github.com/dannybrahman/codequal-dataset) describe separate synthetic training and validation labels.

Use `codesearchnet/test.jsonl` for a repository-based comparison. Each row has a source string in `submission`, a repository in `metadata.repository_name` and three individual votes under `human_scores[].scores.readability`. The 240 submissions name 156 repositories after lowercasing. None matched a project in the structural corpus by that check. The readers gave 612 of 720 votes a four or five on a five-point scale. The sample contains little evidence near the low end.

A rating covers the submitted code as shown. Preserve that boundary when a submission contains nested functions. Readability alone cannot establish whether a reader could correctly predict behavior.

## Go readability

The [survey archive](https://github.com/piternet/code-readability-thesis/tree/374c113682c9bcf5a2ccbd026d4f7b795cc0e7a8/data) contains two versions of the ratings. The workbook's `Raw results` sheet has 79 complete rows in 12 rating columns. We mapped the columns in order to `1.go` through `12.go` and assumed a higher rating meant more readable code. We ignored free text and respondent details. The `Snippet rating results` sheet and `training_data.csv` instead have 81 scores per snippet. Even the distributions differ. We report the CSV comparison separately. The two tables cannot count as independent samples.

We inspected the twelve pinned snippets. Numbers 3, 6, 8, 10, 11 and 12 contain complete function declarations. The others contain fragments. Snippet 9 contains a function literal inside a larger fragment, so measuring that literal alone would misrepresent the task. Two retained snippets, 6 and 8, contain bodies matching the Kubernetes holdout. That project contributed no reference counts.

## Rust tracing

We used the source archive in [Crichton and Krishnamurthi's replication package](https://zenodo.org/records/10798571). The loader reads chapter quiz TOML and `data/irt_df.json` from the compressed archive. It selects only `Tracing` items with an explicit program and a boolean `answer.doesCompile`. It joins each question ID to one aggregate row and checks that the accuracy times the response count agrees with an integer number of correct answers.

The authors' `notebooks/irt.py` computes `acc` and `N` from correctness and count by question. We use these observed aggregates. We ignore fitted difficulty and discrimination parameters. Each question gets one vote in the comparison. The count of responses includes repeated readers across questions. The archive's question IDs link the published programs to their aggregates. They cannot establish that every historical reader saw byte-identical text.

## Other candidates

- [Torres et al.](https://www.sciencedirect.com/science/article/pii/S0164121223001267) publish [JavaScript experiments on confusing constructs](https://github.com/rbonifacio/AtomsJS/tree/1955335dc785f28772c0e99533609fdceb48b496/package). Their Latin square study pairs a stimulus PDF with survey results. Verify the transcription and mapping of each variant before testing it. The separate repository study counts occurrences of patterns without measuring reader comprehension.
- [CoReEval](https://github.com/Cwendkuuni/CoReEval) assembles existing readability studies for Java, Python and CUDA alongside model judgments. Count each original snippet once and check its boundaries before using it as a function. Repeated model evaluations provide no extra human votes.
- [The JavaScript and TypeScript repository comparison](https://arxiv.org/abs/2203.11115) uses cognitive complexity per line as an indicator of understandability. CRAPy already measures cognitive complexity. Agreement with that indicator would say little about how people understood the code.

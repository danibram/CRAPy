# Human judgments for calibrating CRAPy

A developer can understand a method and still want to split its class. CRAPy therefore keeps comprehension, maintenance difficulty and refactoring priority as separate outcomes. The counts below describe the published files before CRAPy checks source ranges, parses the code and filters duplicates. The [download manifest](../calibration/human-lock.tsv) records the inputs and SHA-256 hashes. The [loader](../calibration/human.py) joins the judgments to measurements. The [analysis](human-calibration.md) compares models and the [experiment report](human-results.json) gives retained counts and errors per project.

| Source | Published unit | Human evidence | What it can test |
| --- | --- | --- | --- |
| [Scalabrino et al.](https://dibt-research.unimol.it/report/understandability-tse/) | 50 Java methods in 10 projects | 444 evaluations by 63 people | Can people answer questions about the method? Do they think they understand it? |
| [Schnappinger, Fietzke and Pretschner](https://doi.org/10.6084/m9.figshare.12801215) | 304 public Java class files in five projects | At least three experts per file | Is the class maintainable? Is its meaning clear? Should a developer split it up? |
| [Luburić et al.](https://zenodo.org/records/6520056) | 2,574 C# methods in eight projects | At least two annotators per method | How urgently does a long method need restructuring in an active module? |

These sources cover two languages. They provide no direct label for a general Devflow decision to block a change. A method can pass all seven structural checks and still be difficult to understand because of names, missing domain context or an unfamiliar API.

## Comprehension of Java methods

The [journal paper by Scalabrino et al.](https://sscalabrino.github.io/files/2019/TSE2019AutomaticallyAssessingCode.pdf) and the [raw evaluation CSV](https://dibt-research.unimol.it/report/understandability-tse/files/RQ1/understandability.csv) agree on 444 evaluations by 63 participants. The [project page](https://dibt-research.unimol.it/report/understandability-tse/) still reports 396 evaluations. Use the CSV for counts and the [system revisions](https://dibt-research.unimol.it/report/understandability-tse/files/systems.csv) for source matching.

The authors selected five methods per project with 30 to 70 effective lines. Their line count excludes comments and blank lines. This selection limits what the study can tell us about very short or very long functions. Each method contributes one observation after averaging its responses.

| CSV field | Meaning | Limitation |
| --- | --- | --- |
| `PBU` | Whether the participant claimed to understand the method | Of the 309 positive responses, 16 scored zero on the questions. |
| `AU` | Fraction of three [verification questions](https://dibt-research.unimol.it/report/understandability-tse/files/verification_questions.txt) answered correctly | In 135 evaluations, participants reported that they could not understand the method. The study assigned zero without asking the questions. This score depends in part on the self-report. |
| `TNPU` | Seconds before declaring understanding | All 135 negative self-reports lack this value. Using only complete times would exclude those attempts. |

The two outcomes in CRAPy use one minus the mean of `AU` and one minus the mean of `PBU`. Higher values indicate greater difficulty. An evaluation split by project tests transfer to unseen code. The same participants can rate methods across projects.

## Maintainability and class decomposition in Java

The [ICSME study by Schnappinger, Fietzke and Pretschner](https://ieeexplore.ieee.org/document/9240684) involved 70 professionals and 519 classes across nine projects. Its [public release](https://doi.org/10.6084/m9.figshare.12801215) contains five source archives. We counted 74 ArgoUML files, 73 each from Art of Illusion, JSweet and JUnit 4, and 11 from Diary Management in the [label CSV](https://ndownloader.figshare.com/files/24262691).

The [authors' instructions](https://ndownloader.figshare.com/files/24815633) describe four probabilities for each question. They estimate consensus after accounting for evaluator error. Treating the most probable category as certain would discard disagreement. The [loader](../calibration/human.py) uses the expected category divided by three. Equal spacing between categories is a modeling assumption.

- For `overall` and `understandability`, agreement indicates that the class is maintainable or clear. The expected category rises as these judgments worsen.
- For `modularization`, agreement means the reviewer recommends splitting the class. Reverse the scale so higher scores indicate a stronger recommendation.
- Keep one target per file. Assigning the same judgment to every method would count large classes many times and imply that reviewers had identified particular methods.

Experts estimated future maintenance effort from individual files. The study did not track actual hours spent on maintenance. The authors used static metrics to prioritize the files presented to reviewers, including length, nesting and complexity. The frequency of negative ratings in this sample cannot establish a typical project's review rate.

## Refactoring priority for long C# methods

The [Clean-CaDET release by Luburić et al.](https://zenodo.org/records/6520056) includes separate workbooks for methods and classes. We counted the final labels in column W of the [method workbook](https://zenodo.org/records/6520056/files/DataSet_Long%20Method.xlsx?download=1). The [study](https://doi.org/10.1016/j.scico.2023.102999) and its [annotation rubric](https://doi.org/10.36227/techrxiv.14159183.v4) connect the judgments to the maintenance work the authors recommend.

| Severity | Methods | Meaning for the long-method issue |
| ---: | ---: | --- |
| 0 | 1,924 | The method needs no change for this reason. |
| 1 | 417 | Improve it during routine work. |
| 2 | 182 | Give the refactoring high priority if the module is under active development. |
| 3 | 51 | An active module requires dedicated redesign work. |

The workbook gives source links, project snapshots and individual votes. Two source links diverge from their listed project revisions. One points to a branch and the other to a different commit. The final annotation for OpenRA's `ScrollPanelWidget.UpdateSmoothScrolling` is zero despite one vote each for zero and one. The loader uses the authors' final labels and divides by three. A score of two thirds denotes severity 2 on that scale. It does not estimate a probability.

The 233 high or critical cases concern one specific smell. The rubric allows annotators to consider structure, responsibility and semantics. A model trained on these labels cannot establish whether a developer should rename an API, move a method or restructure a class for another reason.

The [external validation study](external-validation.md) tests fixed scores against separate TypeScript, JavaScript, Go, Python and Rust samples. Its [source catalogue](external-sources.md) explains the available human judgments.

## Other sources screened

| Source | Useful evidence | Reason to keep it separate |
| --- | --- | --- |
| [Madeyski and Lewowski, MLCQ](https://zenodo.org/records/3666840) | Java reviewers rated individual smells. [CRAPy's first study](methodology.md#check-one-rule-against-human-judgments) used majority votes on method length. | The original experiment grouped all nonzero severities. It cannot distinguish routine improvement from urgent work. |
| [Nandani, Saad and Sharma, DACOS](https://zenodo.org/records/7570428) | The [study](https://arxiv.org/abs/2303.08729) reports 2,197 complex-method and 1,634 long-parameter-list samples. The main SQL file contains human annotations and the release includes source files. | Useful for checking individual rules. The extended set uses metric thresholds to assign labels. Using it as human evidence would reward reproducing those thresholds. |
| [Palomba et al., HIST study II](https://doi.org/10.6084/m9.figshare.1157374) | The [study](https://www.cs.wm.edu/~denys/pubs/TSE%2715-MSRSmells.pdf) asked developers whether classes needed refactoring. The [archive](https://ndownloader.figshare.com/files/1684507) includes 78 responses in `answersProvided.csv`. | The answers identify projects and detection groups but omit file paths and method ranges. A blank refactoring answer cannot be treated as a negative vote. |
| [Nunes, Sharma and Figueiredo, MaRV](https://zenodo.org/records/14450098) | Two reviewers assessed each of 693 before-and-after pairs from Java repositories. | Judging a proposed transformation requires seeing its result. These pairs do not provide a representative set of unchanged methods that reviewers would leave alone. |
| [Zid et al., Python functional constructs](https://zenodo.org/records/10554377) | The [controlled experiment](https://mdipenta.github.io/files/ICSE24_funcExperiment.pdf) involved 209 developers. The archive contains tasks, source snippets and outcomes for alternative implementations. | Useful for a separate experiment on language constructs. Some tasks use top-level statements. Keep variants of each task together to prevent leakage. |

## Review decisions for Devflow

The [review study](review.md) uses archived PR decisions and comments as indirect evidence. The [blind review pilot](review.md#blind-review) collects direct votes separately.

For a direct decision, ask reviewers whether a specific function needs a structural change before work continues. Record the reason and allow reviewers to indicate insufficient context. Include both routine code and generated functions from the languages Devflow checks. Hide the score and threshold violations while reviewers decide. Preserve individual votes, the exact source and its project identifier so the next experiment can measure disagreement and reserve whole projects for testing.

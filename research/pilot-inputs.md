# CR-021 pilot input lock

The five revisions in [pilot.tsv](../calibration/pilot.tsv) cover TypeScript, Python, Go and Rust. The lock uses seed **437**. It records input independence before tuning or labeling. E4 findings, labels and threshold verdicts remain pending.

## Independence and eligibility

The identity check uses 549 GitHub repository names from the six historical calibration manifests and the cases in both review audits. The GraphQL records resolve them to 549 repository IDs, including 13 renamed repositories and two forks. The check compares casefolded requested and canonical names, repository IDs and direct fork parents. Each pilot REST record identifies a non-fork and pins the commit and tree. The generator verifies each archive SHA-256 and GitHub tar PAX commit before it reads source.

The generator uses the preregistered roots and `corpus.eligible`. That filter excludes paths outside the roots, hidden paths, tests, fixtures, vendor and other excluded directories, and unsupported extensions. Files over 1,000,000 bytes and files with a generated marker in their first 1,024 bytes are also excluded. The generator freezes the sorted path and content-hash pairs for every project before parsing. UTF-8 and parser failures stay in the eligible denominator. Successful parses with syntax adaptations count as parsed, and the record retains their adaptation names.

The historical body index combines one serial scan of 144 hash-verified archives and both review audit case sets. It uses the study dependency lock and the existing measurement executable. TypeScript and TSX share the TypeScript body index. The pilot excludes bodies with missing fingerprints or zero code lines, same-language bodies in the historical index, and subsequent same-language copies. The first novel occurrence wins in TSV project order, then lexical path order and function row order. Body exclusions leave the eligible denominator intact.

Replace a project if its repository, parent, commit or archive identity overlaps, or if it supplies zero independent bodies. Pin the replacement in the same language and rerun the lock before drawing or labeling. If five projects supply too few eligible findings, preregister additional independent projects up to ten. Reserve fresh confirmation projects if tuning changes thresholds.

| Project | Eligible | Parsed | Prior occurrences | Later repeats | Novel bodies |
| --- | ---: | ---: | ---: | ---: | ---: |
| kysely | 305 | 298 | 50 | 275 | 1,570 |
| ofetch | 7 | 7 | 3 | 0 | 24 |
| typer | 34 | 34 | 173 | 9 | 388 |
| lipgloss | 37 | 37 | 6 | 17 | 497 |
| hyperfine | 40 | 40 | 22 | 15 | 345 |
| Total | 423 | 416 | 254 | 316 | 2,824 |

The 0.2.1 CLI reproduced the same file sets and function ranges on macOS ARM64. TypeScript had 305 successful parses out of 312 eligible files, or 97.76%, below the 99% target. All seven rejections came from Kysely. The CLI returned `unverified` for that project. Go, Python and Rust parsed all 37, 34 and 40 files respectively. This input check does not compare releases or establish whether the findings warrant changes.

## Later E4 sampling and labels

Use seed 437 to draw 100 distinct findings across languages, projects and rules from the independent bodies. Compare the 0.2.1 defaults, v0.3 and each available candidate separately. Hide the version that raised a finding and preserve enough review context for the reviewer to judge it. Label each finding actionable when there is a concrete change warranted by the code, noise when the warning lacks a warranted change, or parser error when the parser produced an invalid basis for the warning. Record the change or the reason for the label and adjudicate disagreements before tallying. Report per-rule counts and parsed over eligible by language. The validation plan requires at least 70 actionable findings out of 100 and at least 99% parse success per language. More than 35% noise requires recalibration before launch.

## Replay and regeneration

Run `python3 -I tests/acceptance/cr021.py -v` from the repository. The replay uses the TSV, report, historical manifests, audit cases and study lock. Each file record in [pilot-inputs.json](pilot-inputs.json) holds its relative path, content SHA-256, parse status, syntax adaptations and function rows. Function rows hold start line, end line, AST body fingerprint and code lines. The report retains the historical index count and hash per language plus the prior fingerprints that actually match pilot rows. The replay recomputes the lock decision from these records. Rebuilding the historical index and checking source bytes require the offline inputs.

To regenerate with the original metadata, archives and trusted executable, run:

```sh
python3 -I calibration/pilot.py \
  --inputs /path/to/pilot-inputs \
  --archives /path/to/target/calibration/archives \
  --measure /path/to/target/release/examples/measure
```

The input directory contains `identities.json`, one `SHA.json` per revision, and each `SHA/source.tar.gz`. Replace `SHA` with the full commit ID from the TSV. To reconstruct the metadata from the report, write `identities` as `json.dumps(value, sort_keys=True, indent=2)` with no trailing newline. Write each project's `provenance` object to its `SHA.json`. Use the original archive bytes matching the pinned checksums. The historical archive cache names each file by its SHA-256.

The input scan used revision `8bdb9b3d3f85074703407af8627a4f88107e1850` and the default policy in `measure_header`. Build the measurement tool from that checkout with `cargo build --locked --release --example measure`. A rebuild can change the executable digest. Compare the body index digests and project records separately. Regeneration reads archive members into memory without executing them and writes the TSV and JSON evidence. Use a disposable checkout to keep the original records intact.

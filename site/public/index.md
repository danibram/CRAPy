---
title: CRAPy
description: A command that tells coding agents which function they just made harder to maintain, with a file, a line, a number and a limit.
canonical_url: https://crapy.konae.app/
last_updated: 2026-12-23
---

# Your agent's tests pass. CRAPy tells it when the code is crap.

A coding agent stops when the tests go green. CRAPy shows it the function it just made worse, with a file, a line, a number and a limit, and returns exit code 1 until it is fixed. It is a free, open source command that runs on your machine. There is no server, account or API key.

## Use it as an agent

1. Run `crapy --version`. If the command is missing, ask the user before you install it.
2. From the Git root, run this before and after your edit.

   ```sh
   crapy . --diff=HEAD --ratchet
   ```

3. Act on the exit code.

| Exit | Meaning | What to do |
| --- | --- | --- |
| 0 | `continue` | Proceed. No violation appeared or grew. |
| 1 | `review` | Fix the function named in the output, run the tests and compare again. |
| 2 | `unverified` | Report the error. This is not a pass. |

Each finding names the function, the change and the limit.

```text
gallery.ts:23 searchGallery
  code_lines  42 -> 57  (limit 80)
  cognitive   22 -> 29  (limit 20)
```

Add `--json` for structured output. The [CRAPy Skill](https://crapy.konae.app/discovery/agent-skills/crapy/SKILL.md) has the full instructions.

## Install

On macOS or Linux with glibc, this installs the latest release in `$HOME/.local/bin` after checking its SHA-256 checksum.

```sh
curl -fsSL https://raw.githubusercontent.com/danibram/CRAPy/main/install.sh | sh
```

With Rust 1.94 and C and C++ compilers, use `cargo install crapy --locked`. On Windows, follow the [PowerShell instructions](https://github.com/danibram/CRAPy/blob/main/docs/releases.md#windows-x64).

To add the Skill to a project for Claude Code, Codex, Cursor and other agents, run this in the project.

```sh
npx skills add danibram/CRAPy
```

## What fails the check

- Cognitive complexity above 20
- More than 80 lines of code, when cognitive complexity is also above 5
- Control flow nested more than 4 levels deep
- A condition whose branches do the same thing

Everything else is a warning. You can change any limit in a TOML file.

## Languages

JavaScript, TypeScript, Go, Python and Rust each have their own validation study. CRAPy also reads Bash, C, C#, C++, Elixir, Groovy, Java, Kotlin, Lua, Objective-C, Perl, PHP, Ruby and Tcl.

## Evidence

Claude Sonnet 5.6 made the same 12 changes three times with tests only and three times with tests and CRAPy. All 72 runs passed every test.

| | Tests only | Tests and CRAPy |
| --- | ---: | ---: |
| Left a function over the complexity limit | 33 of 36 | 0 of 36 |
| Median complexity of the worst function | 29.5 | 9 |
| Tasks won in blind review by two other models | 0 of 12 | 12 of 12 |
| Average cost per run | $0.08 | $0.10 |

These were small files written for the test, and each started with a function already over the limit. Asking for maintainable code in one sentence also helped, but left 13 of 36 over it. [Read the study](https://github.com/danibram/CRAPy/blob/main/research/feedback.md).

## Limits

- CRAPy measures how hard code is to maintain. It cannot tell you whether the code is correct.
- AI reviewers would have changed 76 and 73 of every 100 functions CRAPy flagged, in two samples of ten public projects. No human maintainers have judged those results yet.

## More

- [Index for agents](https://crapy.konae.app/llms.txt)
- [Site map](https://crapy.konae.app/sitemap.md)
- [Source code](https://github.com/danibram/CRAPy)

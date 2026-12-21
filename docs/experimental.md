# Experimental function metrics

CRAPy reports 15 candidate measurements under `files[].functions[].experimental` in v2 and v3 JSON. Use `--explain` for text. [V3](scoring-v3.md) uses five counts to score the function. These measurements never affect v2 health, human estimates, findings or the exit code. Legacy v1 omits the object.

```sh
cargo build --release --locked
./target/release/crapy examples/Review.cs --explain
./target/release/crapy examples/mixed --json
```

The [C# example](../examples/Review.cs) has five simple statements, two boolean operators and three tracked parameters. Its nesting area is 58 token levels. NPath is 48 under the structural rules below. The default verdict remains `continue`.

The [collector](../src/experimental/mod.rs) uses the existing syntax tree and function boundaries. It covers C, C++, C#, Go, Java, JavaScript, Python, Rust and TypeScript, including TSX. Other grammars omit the object. The metrics count recognized syntax. Language-specific constructs can escape detection. Compare results with the grammar version, especially across languages.

## Structure and expressions

| JSON field | Definition |
| --- | --- |
| `cognitive_density` | Native cognitive complexity divided by measured body lines. Null when there are no such lines. |
| `nesting_area` | Sum of [control depths](reference.md#metrics-and-scope) over nonempty leaf tokens, including headers and delimiters. A token two levels deep adds two. An `else if` shares the depth of its `if`. |
| `boolean_operators` | Total recognized short-circuit operator nodes across expressions. The v2 score uses the separate maximum within one expression. |
| `max_expression_operators` | Largest connected group of arithmetic, comparison, logical, unary, update or conditional operators. Parentheses connect groups without adding operators. Calls and argument lists separate groups. |
| `simple_statements` | Count of recognized statement nodes for expressions, returns, throws, assignments and declarations. A compound control structure adds no statement of its own. |
| `local_duplicate_statements` | Each occurrence after the first of a simple statement with the same syntax fingerprint inside the function. Identifiers and literals matter. Comments and whitespace between tokens do not. Statements containing nested functions are excluded. |
| `control_kind_entropy_bits` | Shannon entropy over occurrences of branching, looping, multiway selection, exception handling and logical operators. Zero for zero or one observed category. This measures the mix of constructs. It says nothing about runtime branch probabilities. |
| `npath` | Structural approximation of path count with the limits below. |

The scanner skips nested functions when walking a body. The engine's own cognitive complexity follows its native scope rules. A token count can change when a formatter adds punctuation. Physical lines still influence density and v2 health.

## How to read NPath

[PMD's NPath description](https://docs.pmd-code.org/pmd-doc-6.55.0/pmd_java_metrics_index.html) motivates the distinction between multiplying sequential decisions and adding alternatives. [CRAPy's implementation](../src/experimental/paths.rs) uses its own rules across grammars.

- A straight-line block contributes one. Sequential child counts multiply.
- A recognized conditional or logical operator contributes two plus each child's extra paths above one. Two independent binary decisions yield four paths. One decision nested in a single arm of the other yields three.
- A recognized loop contributes the product of child counts plus one. The approximation does not unroll loops or check path feasibility.

Returns, breaks and correlated conditions can make some combinations impossible. In the [guard clause example](../benchmark/fixtures.py), the approximation rises from four to eight even though both versions produce the same four outputs over the tested domain. Keep this count out of blocking decisions.

Recognized unsupported constructs, including switches, matches, try statements, comprehensions and optional chains, produce `npath: null` with `npath_unavailable` set to `unsupported`. Values above 9,007,199,254,740,991 produce `overflow` so JSON consumers can safely handle each reported integer. Other measurements survive either case.

## Local variables

[Variable tracking](../src/experimental/variables.rs) follows simple names in source order. A recognized parameter starts at token zero. A local starts at its declaration or its first simple Python assignment. Repeated explicit declarations make a name ambiguous, so the tracker drops it. The analysis skips common property names and counts each function separately.

| JSON field | Definition |
| --- | --- |
| `tracked_variables` | Distinct unambiguous parameters and local names recognized in this function. |
| `local_reads` | Occurrences of those names after definition, excluding plain assignment targets. Compound updates also read the old value. |
| `local_reassignments` | Recognized writes to an existing tracked name, including increments and compound assignments. |
| `local_dependency_edges` | Distinct directed pairs from a tracked input name on the right of a simple assignment or initializer to its tracked destination. Self-edges are excluded. |
| `max_variable_lifetime_tokens` | Largest distance from definition to last occurrence in body tokens. |
| `max_variable_span_tokens` | Largest distance between consecutive occurrences of one name, starting at its definition. |
| `max_live_variables` | Maximum overlap of inclusive definition-to-last-occurrence intervals. Unused names contribute no interval. |

For example, `a = x + y` followed by `b = a * a` gives three dependencies when all four names are tracked. They are `x → a`, `y → a` and `a → b`. Reading `a` twice affects reads but contributes just one pair.

These are lexical estimates. They do not resolve aliases, all forms of destructuring, captures, shadowing, implicit receivers, multi-target assignments or branch-specific liveness. A zero count can indicate a syntax pattern the tracker did not recognize. The [cross-language tests](../tests/experimental.rs) exercise simple assignments and exclusions.

## What to use today

The [refactoring benchmark](../benchmark/results.md) exposes structural differences between behavior-checked implementations. The [human evaluation](../research/candidates.md) separately tests whether a measurement improves agreement with reviewers on unseen projects. Existing Halstead difficulty and file-level cohesion remain available in their original fields. Cohesion does not assign a class rating to individual functions.

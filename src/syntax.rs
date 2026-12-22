//! Purpose: Validate syntax trees and measure function bodies.
//! Invariants: Else-if branches share a depth. Python docstrings retain their tokens and fingerprints.
//! Verify: cargo test --locked --test measurement

use crate::{
    FileReport, Function,
    engine::{Erased, Index},
};
use big_code_analysis::tree_sitter::Node;
use std::collections::BTreeSet;
use std::ops::Range;

pub(crate) fn is_control(n: Node) -> bool {
    n.is_named() && (flow(n.kind()) || matches!(n.kind(), "if" | "while" | "for"))
}

fn adds_nesting(n: Node) -> bool {
    match n.kind() {
        "elsif" => false,
        "if_statement" | "if_expression" => !continues_if(n),
        _ => is_control(n),
    }
}

pub(crate) fn is_else_if(n: Node) -> bool {
    match n.kind() {
        "elif_clause" | "elsif" => true,
        "if_statement" | "if_expression" => continues_if(n),
        _ => false,
    }
}

fn continues_if(n: Node) -> bool {
    let Some(parent) = n.parent() else {
        return false;
    };
    match parent.kind() {
        "if_statement" => parent.child_by_field_name("alternative") == Some(n),
        // Bash also uses else_clause for a list of statements with its own nested ifs.
        "else_clause" => is_if_alternative(parent),
        "if_expression" => previous_kind(n) == Some("else"),
        "control_structure_body" => previous_kind(parent) == Some("else"),
        _ => false,
    }
}

fn is_if_alternative(clause: Node) -> bool {
    let Some(owner) = clause.parent() else {
        return false;
    };
    // PHP can have several elseif alternatives before the final else.
    owner
        .children_by_field_name("alternative", &mut owner.walk())
        .last()
        == Some(clause)
}

fn previous_kind(mut n: Node) -> Option<&'static str> {
    while let Some(previous) = n.prev_sibling() {
        if !comment(previous) {
            return Some(previous.kind());
        }
        n = previous;
    }
    None
}

fn flow(kind: &str) -> bool {
    matches!(
        kind,
        "if_expression"
            | "if_statement"
            | "for_statement"
            | "for_in_statement"
            | "for_expression"
            | "for_range_loop"
            | "enhanced_for_statement"
            | "while_statement"
            | "while_expression"
            | "loop_expression"
            | "do_statement"
            | "conditional_expression"
            | "ternary_expression"
            | "switch_statement"
            | "switch_expression"
            | "match_expression"
            | "match_statement"
            | "catch_clause"
            | "except_clause"
            | "expression_switch_statement"
            | "type_switch_statement"
            | "select_statement"
            | "when_expression"
            | "unless"
            | "elsif"
            | "case"
            | "until"
            | "if_modifier"
            | "unless_modifier"
    )
}
pub(crate) fn comment(n: Node) -> bool {
    n.kind().contains("comment")
}
fn text<'a>(n: Node, code: &'a str) -> &'a str {
    &code[n.byte_range()]
}

pub(crate) fn fingerprint_tree(
    root: Node,
    code: &str,
    omitted_body: Option<Node>,
    erased: &Erased,
) -> String {
    let mut hash = blake3::Hasher::new();
    let mut tokens = erased.within(root);
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if comment(n) {
            continue;
        }
        // The retry has no error nodes, so their reserved kind marks an erased token.
        while let Some(token) = tokens.next_before(n.start_byte()) {
            hash.update(&u16::MAX.to_le_bytes());
            hash.update(&(token.bytes.len() as u64).to_le_bytes());
            hash.update(&code.as_bytes()[token.bytes.clone()]);
        }
        if Some(n) == omitted_body {
            tokens.skip_to(n.end_byte());
            hash.update(b"body");
            continue;
        }
        hash.update(&n.kind_id().to_le_bytes());
        let arity = n
            .children(&mut n.walk())
            .filter(|child| !comment(*child))
            .count();
        hash.update(&(arity as u64).to_le_bytes());
        if n.child_count() == 0 {
            let bytes = text(n, code).as_bytes();
            hash.update(&(bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        } else {
            for i in (0..n.child_count()).rev() {
                stack.push(n.child(i as u32).unwrap());
            }
        }
    }
    hash.finalize().to_hex().to_string()
}

fn record_call<'a>(
    n: Node,
    nodes: &Index,
    code: &'a str,
    calls: &mut usize,
    targets: &mut BTreeSet<&'a str>,
) {
    if nodes.calls.contains(&n.id()) || matches!(n.kind(), "new_expression" | "macro_invocation") {
        *calls += 1;
        if let Some(target) = ["function", "name", "constructor", "macro"]
            .iter()
            .find_map(|k| n.child_by_field_name(k))
        {
            targets.insert(text(target, code));
        }
    }
}

pub(crate) fn logical(n: Node) -> bool {
    if !matches!(
        n.kind(),
        "binary_expression"
            | "boolean_operator"
            | "binary"
            | "binary_operator"
            | "logical_expression"
            | "and_expression"
            | "or_expression"
            | "conjunction"
            | "disjunction"
    ) {
        return false;
    }
    n.children(&mut n.walk())
        .any(|child| matches!(child.kind(), "&&" | "||" | "and" | "or"))
}

fn boolean_group(n: Node) -> bool {
    matches!(
        n.kind(),
        "parenthesized_expression"
            | "parenthesized_expressions"
            | "unary_expression"
            | "not_operator"
    ) || logical(n)
}

fn operator_count(root: Node) -> usize {
    let mut stack = vec![root];
    let mut total = 0;
    while let Some(n) = stack.pop() {
        for child in n.children(&mut n.walk()) {
            if matches!(child.kind(), "&&" | "||" | "and" | "or") {
                total += 1;
            } else if boolean_group(child) {
                stack.push(child);
            }
        }
    }
    total
}

fn alternative(n: Node) -> Option<Node> {
    let other = n.child_by_field_name("alternative")?;
    if other.kind() == "else_clause" {
        return other
            .named_children(&mut other.walk())
            .find(|node| !comment(*node));
    }
    Some(other)
}

fn identical_branches(n: Node, code: &str, erased: &Erased) -> bool {
    if !matches!(
        n.kind(),
        "if_statement" | "if_expression" | "ternary_expression" | "conditional_expression"
    ) {
        return false;
    }
    let (Some(a), Some(b)) = (n.child_by_field_name("consequence"), alternative(n)) else {
        return false;
    };
    a.kind() == b.kind()
        && fingerprint_tree(a, code, None, erased) == fingerprint_tree(b, code, None, erased)
}

fn observe_condition(
    f: &mut Function,
    n: Node,
    code: &str,
    in_group: bool,
    erased: &Erased,
) -> bool {
    let group = boolean_group(n);
    if !in_group && group {
        let count = operator_count(n);
        if count > f.max_boolean_operators {
            f.max_boolean_operators = count;
            f.max_boolean_line = Some(n.start_position().row + 1);
        }
    }
    if identical_branches(n, code, erased) {
        f.identical_branches += 1;
        f.identical_branch_lines.push(n.start_position().row + 1);
    }
    group
}

fn unparenthesized(mut expression: Node) -> Option<Node> {
    fn is_expression(child: &Node) -> bool {
        !child.is_extra()
    }

    while expression.kind() == "parenthesized_expression" {
        let mut cursor = expression.walk();
        expression = expression.named_children(&mut cursor).find(is_expression)?;
    }
    Some(expression)
}

fn is_docstring(n: Node, language: &str, code: &str) -> bool {
    if language != "python" || n.kind() != "expression_statement" || n.child_count() != 1 {
        return false;
    }
    let Some(string) = n.child(0).and_then(unparenthesized) else {
        return false;
    };
    if string.kind() != "string" || !first_in_definition(n) {
        return false;
    }
    let literal = text(string, code).trim_start_matches(['r', 'R', 'u', 'U']);
    literal.starts_with(['\'', '"'])
}

fn first_in_definition(statement: Node) -> bool {
    let Some(block) = statement.parent() else {
        return false;
    };
    block.kind() == "block"
        && matches!(
            block.parent().as_ref().map(Node::kind),
            Some("function_definition" | "class_definition")
        )
        && previous_kind(statement).is_none()
}

fn record_token(n: Node, lines: &mut BTreeSet<usize>, in_docstring: bool) -> bool {
    if n.child_count() != 0 || n.end_byte() == n.start_byte() {
        return false;
    }
    if !in_docstring {
        lines.extend(n.start_position().row..=n.end_position().row);
    }
    true
}

struct Details<'a, 'f> {
    function: &'f mut Function,
    targets: BTreeSet<&'a str>,
    probe: Option<crate::experimental::Probe<'a>>,
}

fn record_recovered(details: Option<&mut Details>, depth: usize) {
    if let Some(full) = details {
        full.function.tokens += 1;
        if let Some(probe) = &mut full.probe {
            probe.record_token_depth(depth);
        }
    }
}

fn walk_body<'a>(
    root: Node,
    code: &'a str,
    nodes: &Index,
    language: &str,
    mut details: Option<&mut Details<'a, '_>>,
) -> (usize, usize) {
    let body = root.child_by_field_name("body").unwrap_or(root);
    let mut tokens = nodes.erased.within(body);
    let mut deepest = 0;
    let mut lines = BTreeSet::new();
    let mut stack = vec![(body, 0, false, false)];
    while let Some((n, depth, in_group, in_docstring)) = stack.pop() {
        while let Some(token) = tokens.next_before(n.start_byte()) {
            lines.extend(token.rows.clone());
            record_recovered(details.as_deref_mut(), depth);
        }
        if comment(n) || (n != root && nodes.boundaries.contains(&n.id())) {
            tokens.skip_to(n.end_byte());
            continue;
        }
        let nesting = depth + usize::from(adds_nesting(n));
        deepest = deepest.max(nesting);
        let in_docstring = in_docstring || is_docstring(n, language, code);
        let token = record_token(n, &mut lines, in_docstring);
        let mut group = false;
        if let Some(full) = &mut details {
            let f = &mut full.function;
            group = observe_condition(f, n, code, in_group, &nodes.erased);
            record_call(n, nodes, code, &mut f.calls, &mut full.targets);
            f.tokens += usize::from(token);
            if let Some(extra) = &mut full.probe {
                extra.observe(n, nesting, f.tokens, nodes);
            }
        }
        for i in (0..n.child_count()).rev() {
            stack.push((n.child(i as u32).unwrap(), nesting, group, in_docstring));
        }
    }
    (deepest, lines.len())
}

pub(crate) fn shape(root: Node, code: &str, nodes: &Index, language: &str) -> (usize, usize) {
    walk_body(root, code, nodes, language, None)
}

pub fn enrich(f: &mut Function, root: Node, code: &str, nodes: &Index, language: &str) {
    let body = root.child_by_field_name("body").unwrap_or(root);
    let mut details = Details {
        function: f,
        targets: BTreeSet::new(),
        probe: crate::experimental::Probe::new(language, root, body, code, nodes),
    };
    let (nesting, code_lines) = walk_body(root, code, nodes, language, Some(&mut details));
    let Details { targets, probe, .. } = details;
    f.nesting = nesting;
    f.code_lines = code_lines;
    f.fan_out = targets.len();
    f.fingerprint = Some(fingerprint_tree(body, code, None, &nodes.erased));
    f.signature_fingerprint = Some(fingerprint_tree(root, code, Some(body), &nodes.erased));
    f.experimental = probe.map(|extra| extra.finish(f.cognitive, f.code_lines));
}

fn member_name<'a>(node: Node, code: &'a str) -> Option<(&'a str, &'a str)> {
    let object = node.child_by_field_name("object")?;
    let property = node.child_by_field_name("property")?;
    (object.kind() == "identifier").then_some((text(object, code), text(property, code)))
}

fn commonjs_export(left: Node, code: &str) -> bool {
    if left.kind() != "member_expression" {
        return false;
    }
    match member_name(left, code) {
        Some(("module", "exports") | ("exports", _)) => true,
        Some(_) => false,
        None => {
            let Some(object) = left.child_by_field_name("object") else {
                return false;
            };
            member_name(object, code) == Some(("module", "exports"))
        }
    }
}

fn module_export(node: Node, code: &str) -> bool {
    match node.kind() {
        "export_statement" => {
            if !matches!(node.parent(), Some(parent) if parent.kind() == "program") {
                return false;
            }
            for child in node.named_children(&mut node.walk()) {
                if child.kind() == "export_clause" {
                    return child
                        .named_children(&mut child.walk())
                        .any(is_export_specifier);
                }
            }
            true
        }
        "assignment_expression" => {
            matches!(node.child_by_field_name("left"), Some(left) if commonjs_export(left, code))
        }
        _ => false,
    }
}

fn is_export_specifier(node: Node) -> bool {
    node.kind() == "export_specifier"
}

pub(crate) fn import_type_source(call: Node) -> Option<Node> {
    // The TS and TSX grammars alias type queries to call_expression.
    // Runtime import() calls keep their original symbol.
    if call.grammar_id() == call.kind_id() {
        return None;
    }
    import_source(call)
}

pub(crate) fn import_source(call: Node) -> Option<Node> {
    if call.child_by_field_name("function")?.kind() != "import" {
        return None;
    }
    let args = call.child_by_field_name("arguments")?;
    for arg in args.named_children(&mut args.walk()) {
        if !arg.is_extra() {
            return (arg.kind() == "string").then_some(arg);
        }
    }
    None
}

fn typescript_import<'a>(n: Node, code: &'a str) -> Option<&'a str> {
    let source = match n.kind() {
        "import_statement" | "import_require_clause" | "export_statement" => {
            n.child_by_field_name("source")?
        }
        "call_expression" => import_type_source(n)?,
        _ => return None,
    };
    module_name(text(source, code))
}

fn module_name(literal: &str) -> Option<&str> {
    let quote = literal.chars().next()?;
    literal.strip_prefix(quote)?.strip_suffix(quote)
}

fn record_erased_imports(erased: &Erased, code: &str, file: &mut FileReport) {
    for range in &erased.imports {
        if let Some(name) = module_name(&code[range.clone()]) {
            file.imports.insert(name.to_owned());
        }
    }
}

fn metadata(n: Node, code: &str, file: &mut FileReport, erased_comments: &[Range<usize>]) {
    file.exports = file.exports || module_export(n, code);
    let current = comment(n).then_some(n.byte_range());
    for range in current.iter().chain(erased_comments) {
        let content = &code[range.clone()];
        if ["TODO", "FIXME", "HACK", "XXX"]
            .iter()
            .any(|tag| content.contains(tag))
        {
            file.todo_comments += 1;
        }
    }
    if matches!(file.language.as_str(), "typescript" | "tsx") {
        file.imports
            .extend(typescript_import(n, code).map(str::to_owned));
        return;
    }
    if matches!(
        n.kind(),
        "import_statement"
            | "import_from_statement"
            | "import_declaration"
            | "import_spec"
            | "use_declaration"
            | "preproc_include"
            | "export_statement"
    ) {
        let source = n
            .child_by_field_name("source")
            .or_else(|| n.child_by_field_name("path"));
        if let Some(s) = source {
            file.imports
                .insert(text(s, code).trim_matches(['\'', '"', '`']).to_string());
        } else if !matches!(n.kind(), "export_statement" | "import_declaration")
            || file.language == "java"
        {
            file.imports.insert(text(n, code).to_string());
        }
    }
}

pub fn inspect(
    root: Node,
    code: &str,
    file: &mut FileReport,
    erased: &Erased,
) -> Result<(), String> {
    record_erased_imports(erased, code, file);
    let mut erased_comments = erased.comments.as_slice();
    let mut stack = vec![(root, 0)];
    while let Some((n, depth)) = stack.pop() {
        let line = n.start_position().row + 1;
        if depth > 256 {
            return Err(format!("line {line}: syntax tree exceeds depth 256"));
        }
        if n.is_missing() || n.is_error() {
            return Err(format!(
                "line {line}, column {}: parser rejected {}",
                n.start_position().column + 1,
                n.kind()
            ));
        }
        metadata(n, code, file, std::mem::take(&mut erased_comments));
        if comment(n) {
            continue;
        }
        if let Some(group) = crate::cohesion::measure(n, code) {
            file.cohesion.push(group);
        }
        for i in (0..n.child_count()).rev() {
            let child = n.child(i as u32).unwrap();
            let same_union = n.kind() == "union_type" && child.kind() == "union_type";
            stack.push((child, depth + usize::from(!same_union)));
        }
    }
    file.exports &= !code.trim_start_matches('\u{feff}').starts_with("#!");
    if root.has_error() {
        return Err("Syntax tree contains errors".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{Function, measure_source};

    fn measure(path: &str, source: &str) -> Function {
        measure_source(path, source).unwrap().functions.remove(0)
    }

    #[test]
    fn typescript_imports_distinguish_the_type_from_the_value_being_cast() {
        let code = r#"import type Mod = require(/* note */ "./mod'");
            import Local = Space.Inner;
            type Q = typeof import('./query').Nested;
            function f() {
                const x = import('./runtime') as Promise<import(/* note */ './types').Nested.T>;
                return typeof import('./dynamic').Nested;
            }"#;
        for path in ["a.ts", "a.tsx", "a.mts", "a.cts"] {
            let file = measure_source(path, code).unwrap();
            let imports: Vec<_> = file.imports.iter().map(String::as_str).collect();
            assert_eq!(imports, ["./mod'", "./query", "./types"], "{path}");
        }
    }

    #[test]
    fn both_branches_count_as_control_at_the_same_depth() {
        let f = measure(
            "f.js",
            "function f() { if (a && b) {} else if (c || d) {} }",
        );
        let metrics = f.experimental.unwrap();
        assert_eq!(metrics.nesting_area, f.tokens - 2);
        assert_eq!(metrics.control_kind_entropy_bits, 1.0);
    }

    #[test]
    fn bash_else_can_contain_an_independent_if() {
        let f = measure("f.sh", "f() { if a; then b; else if c; then d; fi; fi; }");
        assert_eq!(f.nesting, 2);
    }

    #[test]
    fn docstrings_keep_tokens_and_code_on_the_same_line() {
        let plain = measure("f.py", "def f(): return 1\n");
        let documented = measure("f.py", "def f(): 'doc'; return 1\n");
        assert_eq!(documented.code_lines, plain.code_lines);
        assert_eq!(documented.tokens, plain.tokens + 4);
    }
}

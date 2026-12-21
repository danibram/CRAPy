use crate::{FileReport, Function, engine::Index};
use big_code_analysis::tree_sitter::Node;
use std::collections::BTreeSet;

pub(crate) fn is_control(n: Node) -> bool {
    n.is_named() && (flow(n.kind()) || matches!(n.kind(), "if" | "while" | "for"))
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

pub(crate) fn fingerprint(body: Node, code: &str) -> String {
    fingerprint_tree(body, code, None)
}

fn fingerprint_tree(root: Node, code: &str, omitted_body: Option<Node>) -> String {
    let mut hash = blake3::Hasher::new();
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if comment(n) {
            continue;
        }
        if Some(n) == omitted_body {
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

fn identical_branches(n: Node, code: &str) -> bool {
    if !matches!(
        n.kind(),
        "if_statement" | "if_expression" | "ternary_expression" | "conditional_expression"
    ) {
        return false;
    }
    let (Some(a), Some(b)) = (n.child_by_field_name("consequence"), alternative(n)) else {
        return false;
    };
    a.kind() == b.kind() && fingerprint(a, code) == fingerprint(b, code)
}

fn observe_condition(f: &mut Function, n: Node, code: &str, in_group: bool) -> bool {
    let group = boolean_group(n);
    if !in_group && group {
        let count = operator_count(n);
        if count > f.max_boolean_operators {
            f.max_boolean_operators = count;
            f.max_boolean_line = Some(n.start_position().row + 1);
        }
    }
    if identical_branches(n, code) {
        f.identical_branches += 1;
        f.identical_branch_lines.push(n.start_position().row + 1);
    }
    group
}

pub fn enrich(f: &mut Function, root: Node, code: &str, nodes: &Index, language: &str) {
    let body = root.child_by_field_name("body").unwrap_or(root);
    let mut probe = crate::experimental::Probe::new(language, root, body, code, nodes);
    let mut targets = BTreeSet::new();
    let mut lines = BTreeSet::new();
    let mut stack = vec![(body, 0, false)];
    while let Some((n, depth, in_group)) = stack.pop() {
        if comment(n) || (n != root && nodes.boundaries.contains(&n.id())) {
            continue;
        }
        let group = observe_condition(f, n, code, in_group);
        let nesting = depth + usize::from(is_control(n));
        f.nesting = f.nesting.max(nesting);
        record_call(n, nodes, code, &mut f.calls, &mut targets);
        if n.child_count() == 0 && n.end_byte() > n.start_byte() {
            f.tokens += 1;
            lines.extend(n.start_position().row..=n.end_position().row);
        }
        if let Some(extra) = &mut probe {
            extra.observe(n, nesting, f.tokens, nodes);
        }
        for i in (0..n.child_count()).rev() {
            stack.push((n.child(i as u32).unwrap(), nesting, group));
        }
    }
    f.fan_out = targets.len();
    f.code_lines = lines.len();
    f.fingerprint = Some(fingerprint(body, code));
    f.signature_fingerprint = Some(fingerprint_tree(root, code, Some(body)));
    f.experimental = probe.map(|extra| extra.finish(f.cognitive, f.code_lines));
}

fn metadata(n: Node, code: &str, file: &mut FileReport) {
    if comment(n) {
        let content = text(n, code);
        if ["TODO", "FIXME", "HACK", "XXX"]
            .iter()
            .any(|tag| content.contains(tag))
        {
            file.todo_comments += 1;
        }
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

pub fn inspect(root: Node, code: &str, file: &mut FileReport) -> Result<(), String> {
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
        metadata(n, code, file);
        if let Some(group) = crate::cohesion::measure(n, code) {
            file.cohesion.push(group);
        }
        for i in (0..n.child_count()).rev() {
            stack.push((n.child(i as u32).unwrap(), depth + 1));
        }
    }
    if root.has_error() {
        return Err("Syntax tree contains errors".into());
    }
    Ok(())
}

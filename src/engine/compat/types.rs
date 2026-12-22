//! Purpose: Recover imported types, generic template tags and abstract override fields.
//! Invariants: Only complete type syntax can disappear. The retry must confirm its owner.
//! Verify: cargo test --locked --test parse_typescript --test parse_templates

use super::{Change, Fill, Node};
use std::ops::Range;

pub(super) const IMPORT: &str = "import";

// The grammar can read the outer call as comparisons without reporting an error.
pub(super) fn imports(
    root: Node,
    code: &str,
    changes: &mut Vec<(usize, Change)>,
) -> Result<(), String> {
    for (pos, _) in code.match_indices(IMPORT) {
        if let Some(end) = import_end(root, code, pos)? {
            changes.push((pos, Change::Fill(Fill::ImportType, end - pos)));
        }
    }
    Ok(())
}

fn import_end(root: Node, code: &str, pos: usize) -> Result<Option<usize>, String> {
    let Some(call) = import_call(root, pos) else {
        return Ok(detached_arguments(root, code, pos));
    };
    if let Some(args) = call.child_by_field_name("type_arguments") {
        return Err(rejected(args, "type arguments on import"));
    }
    if single_module_specifier(call) || probe_invalid_specifier(call)? {
        return Ok(Some(call.end_byte()));
    }
    Ok(None)
}

// Error recovery can attach the arguments to an earlier expression and leave
// the import keyword inside an error node. Both tokens must still be intact.
fn detached_arguments(root: Node, code: &str, pos: usize) -> Option<usize> {
    if !root.has_error() {
        return None;
    }
    let end = pos + IMPORT.len();
    let keyword = root.descendant_for_byte_range(pos, end)?;
    if keyword.kind() != IMPORT || keyword.byte_range() != (pos..end) {
        return None;
    }
    let open = super::next_token(root, code, end)?;
    let args = open.parent()?;
    (open.kind() == "(" && args.kind() == "arguments" && literal_arguments(args))
        .then_some(args.end_byte())
}

// A computed import is legal at runtime. Check for a hidden type only when
// the grammar read operators inside the current argument.
fn probe_invalid_specifier(call: Node) -> Result<bool, String> {
    if call.grammar_id() != call.kind_id() {
        return Err(rejected(call, "module specifier in import type"));
    }
    let mut node = call;
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "binary_expression" => return Ok(true),
            "arguments" => break,
            _ => node = parent,
        }
    }
    Ok(false)
}

fn rejected(node: Node, reason: &str) -> String {
    let point = node.start_position();
    format!(
        "line {}, column {}: parser rejected {reason}",
        point.row + 1,
        point.column + 1
    )
}

pub(super) fn collect(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    for (pos, _) in code.match_indices("override") {
        if field_modifier(root, code, pos) {
            changes.push((pos, Change::Fill(Fill::AbstractOverride, 8)));
        }
    }
    for (pos, _) in code.match_indices('`') {
        if let Some(template) = template_at(root, pos)
            && let Some(args) = tag_arguments(template)
        {
            changes.push((
                args.start_byte(),
                Change::Fill(Fill::TaggedTemplate, args.byte_range().len()),
            ));
        }
    }
}

pub(super) fn argument_kind(child: Node) -> Option<&'static str> {
    (!crate::syntax::comment(child)).then_some(child.kind())
}

fn import_call(root: Node, pos: usize) -> Option<Node> {
    let keyword = root.descendant_for_byte_range(pos, pos + IMPORT.len())?;
    let callee = keyword.parent()?;
    let call = callee.parent()?;
    (callee.kind() == IMPORT && call.kind() == "call_expression" && !call.has_error())
        .then_some(call)
}

fn single_module_specifier(call: Node) -> bool {
    call.child_by_field_name("arguments")
        .is_some_and(literal_arguments)
}

fn literal_arguments(args: Node) -> bool {
    !args.has_error()
        && args
            .children(&mut args.walk())
            .filter_map(argument_kind)
            .eq(["(", "string", ")"])
}

pub(super) fn valid_import(owner: Node, range: Range<usize>) -> bool {
    let keyword = range.start..range.start + IMPORT.len();
    let Some(mut node) = owner.descendant_for_byte_range(keyword.start, keyword.end) else {
        return false;
    };
    if node.byte_range() != keyword {
        return false;
    }
    if node.kind() == "type_identifier" {
        return true;
    }
    if node.kind() != "identifier" {
        return false;
    }
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "type_query" | "nested_type_identifier" => return true,
            "member_expression" | "nested_identifier" => node = parent,
            _ => break,
        }
    }
    false
}

// A spaced comparison like x < import('m').T > (y) can also parse as a call.
// Keep the original operators when the first tree recognized both comparisons.
fn comparison(root: Node, tree: Node, pos: usize) -> bool {
    let Some(mut node) = tree.descendant_for_byte_range(pos, pos + IMPORT.len()) else {
        return false;
    };
    while let Some(parent) = node.parent() {
        if parent.kind() == "type_arguments" {
            return spaced_comparison(root, parent.start_byte());
        }
        node = parent;
    }
    false
}

fn spaced_comparison(root: Node, start: usize) -> bool {
    let Some(open) = root.descendant_for_byte_range(start, start + 1) else {
        return false;
    };
    let Some(expr) = open.parent() else {
        return false;
    };
    let (Some(left), Some(right), Some(outer)) = (
        expr.child_by_field_name("left"),
        expr.child_by_field_name("right"),
        expr.parent(),
    ) else {
        return false;
    };
    if expr.kind() != "binary_expression" {
        return false;
    }
    left.end_byte() < start
        && open.end_byte() < right.start_byte()
        && !outer.has_error()
        && outer
            .child_by_field_name("operator")
            .as_ref()
            .map(Node::kind)
            == Some(">")
}

pub(super) fn prune_imports(
    original: Node,
    tree: Node,
    changes: &mut Vec<(usize, Change)>,
) -> bool {
    let mut kept = 0;
    let mut hidden_until = 0;
    for index in 0..changes.len() {
        let (pos, change) = changes[index];
        if let Change::Fill(Fill::ImportType, len) = change
            && pos >= hidden_until
            && (!change.valid(tree, pos) || comparison(original, tree, pos))
        {
            // A computed runtime import can contain another import. Retry the inner call.
            hidden_until = pos + len;
            continue;
        }
        changes[kept] = (pos, change);
        kept += 1;
    }
    let removed = kept != changes.len();
    changes.truncate(kept);
    removed
}

pub(super) fn validate_imports(
    root: Node,
    changes: &[(usize, Change)],
    labels: &mut Vec<&'static str>,
) -> Result<(), String> {
    let mut recovered = root.has_error();
    for &(pos, change) in changes {
        if let Change::Fill(Fill::ImportType, _) = change
            && let Some(call) = import_call(root, pos)
        {
            if !single_module_specifier(call) {
                return Err(rejected(call, "module specifier in import type"));
            }
            recovered |= call.grammar_id() == call.kind_id();
        }
    }
    // Normalizing a type the grammar already recognized needs no recovery label.
    if !recovered && labels.first() == Some(&Fill::ImportType.label()) {
        labels.remove(0);
    }
    Ok(())
}

fn template_at(root: Node, pos: usize) -> Option<Node> {
    let template = root.descendant_for_byte_range(pos, pos + 1)?.parent()?;
    (template.kind() == "template_string" && template.start_byte() == pos).then_some(template)
}

// A following member access can put the template inside a separate expression.
fn before_template(mut node: Node) -> Option<Node> {
    loop {
        if let Some(prev) = node.prev_sibling() {
            return Some(prev);
        }
        node = node.parent()?;
    }
}

// The grammar inserts a missing ! between a complete instantiation and the template.
// For array types it can instead put the entire instantiation inside ERROR.
fn tag_arguments(template: Node) -> Option<Node> {
    let tag = before_template(template)?;
    let expr = tag.child(0)?;
    match tag.kind() {
        "non_null_expression" if tag.child(1)?.is_missing() => {
            if expr.kind() == "ternary_expression" {
                array_arguments(expr)
            } else {
                complete_arguments(expr)
            }
        }
        "ERROR" if tag.child_count() == 1 => array_arguments(expr),
        _ => None,
    }
}

// The parser can attach the missing ! to the whole conditional.
fn array_arguments(mut expr: Node) -> Option<Node> {
    while expr.kind() == "ternary_expression" {
        expr = expr.child_by_field_name("alternative")?;
    }
    let args = complete_arguments(expr)?;
    for arg in args.named_children(&mut args.walk()) {
        if arg.kind() == "array_type" {
            return Some(args);
        }
    }
    None
}

fn complete_arguments(expr: Node) -> Option<Node> {
    if expr.kind() != "instantiation_expression" {
        return None;
    }
    let args = expr.child_by_field_name("type_arguments")?;
    (!args.has_error()).then_some(args)
}

// A nested instantiation can make the parser silently read the outer brackets as comparisons.
pub(super) fn nested_tags(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    for (close, _) in code.match_indices(">`") {
        if code[..close].trim_end().ends_with('>')
            && let Some(template) = template_at(root, close + 1)
            && let Some(start) = nested_start(template)
        {
            let len = template.start_byte() - start;
            changes.push((start, Change::Fill(Fill::TaggedTemplate, len)));
        }
    }
}

fn nested_start(template: Node) -> Option<usize> {
    let close = template.prev_sibling()?;
    let left = close.prev_sibling()?;
    if close.kind() != ">" || left.kind() != "binary_expression" {
        return None;
    }
    let open = left.child_by_field_name("operator")?;
    let inner = left.child_by_field_name("right")?;
    if open.kind() != "<" || inner.kind() != "instantiation_expression" {
        return None;
    }
    simple_type(left, open, inner).then_some(open.start_byte())
}

fn simple_type(left: Node, open: Node, inner: Node) -> bool {
    open.prev_sibling().as_ref().map(Node::end_byte) == Some(open.start_byte())
        && !left.has_error()
        && inner.child(0).as_ref().map(Node::kind) == Some("identifier")
}

pub(super) fn valid_tag(call: Node, range: Range<usize>) -> bool {
    let (Some(tag), Some(args)) = (
        call.child_by_field_name("function"),
        call.child_by_field_name("arguments"),
    ) else {
        return false;
    };
    call.kind() == "call_expression"
        && tag.end_byte() <= range.start
        && args.kind() == "template_string"
        && args.start_byte() >= range.end
}

fn field_modifier(root: Node, code: &str, pos: usize) -> bool {
    let Some(token) = root.descendant_for_byte_range(pos, pos + 8) else {
        return false;
    };
    if token.byte_range() != (pos..pos + 8) {
        return false;
    }
    let modifier = match token.kind() {
        "override" => token.parent(),
        "property_identifier" => Some(token),
        _ => None,
    };
    let Some(modifier) = modifier else {
        return false;
    };
    let Some(prev) = modifier.prev_sibling() else {
        return false;
    };
    &code[prev.byte_range()] == "abstract"
        && modifier.parent().as_ref().is_some_and(Node::has_error)
}

pub(super) fn valid_field(field: Node, pos: usize) -> bool {
    let Some(name) = field.child_by_field_name("name") else {
        return false;
    };
    field.kind() == "public_field_definition"
        && name.start_byte() > pos
        && field.child_by_field_name("value").is_none()
        && field.children(&mut field.walk()).any(is_abstract)
}

fn is_abstract(node: Node) -> bool {
    node.kind() == "abstract"
}

#[cfg(test)]
mod tests {
    use super::super::{LANG, Parsed, parse};
    use super::template_at;
    use crate::measure_source;

    #[test]
    fn keeps_comparisons_beside_an_array_tag_with_member_access() {
        let code = "const check = a < b[0] > `x`; const rows = sql<Row[]>`y`.rows;";
        let Parsed { ast, labels, .. } = parse("a.ts", code, LANG::Typescript).unwrap();
        assert_eq!(labels, ["typescript_tagged_template"]);
        assert_eq!(ast.source(), code.as_bytes());
        let root = ast.as_tree_sitter().root_node();
        let check = template_at(root, code.find("`x`").unwrap()).unwrap();
        let query = template_at(root, code.find("`y`").unwrap()).unwrap();
        assert_eq!(check.parent().unwrap().kind(), "binary_expression");
        assert_eq!(query.parent().unwrap().kind(), "call_expression");
    }

    #[test]
    fn keeps_import_attributes_dynamic_imports_and_abstract_methods() {
        let code = "import data from './data' with { type: 'json' };\n\
            abstract class A { abstract override f(): void; abstract override x: string; }\n\
            function get() { return use(data, import('x'), original<typeof import('y')>()); }";
        let report = measure_source("a.ts", code).unwrap();
        assert_eq!(
            report.syntax_adaptations,
            ["typescript_import_type", "typescript_abstract_override"]
        );
        assert_eq!(report.functions[0].calls, 3);
        assert_eq!(report.imports, ["./data".into(), "y".into()].into());
    }

    #[test]
    fn keeps_nested_imports_inside_the_tag_edit_and_recovers_each_field() {
        let code = "abstract class A { abstract override a: string; abstract override b: string; }\n\
            function get() { return sql<{[import('runtime').key]: Array<import('x').Options>}>`a`; }";
        let report = measure_source("a.ts", code).unwrap();
        assert_eq!(
            report.syntax_adaptations,
            ["typescript_abstract_override", "typescript_tagged_template"]
        );
        assert_eq!(report.functions[0].calls, 1);
        assert_eq!(report.imports, ["x".into()].into());
    }

    #[test]
    fn rejects_generic_imports_even_when_the_outer_call_parses_as_comparisons() {
        for code in [
            "function f(x) { return load<import<Row>('db').Schema>(x); }",
            "async function f(x) { return await load<typeof import /* src */ <T>('db')>(x)\n}",
        ] {
            for name in ["a.ts", "a.tsx"] {
                let error = measure_source(name, code).unwrap_err();
                assert!(error.contains("parser rejected"), "{name}: {error}");
            }
        }
    }

    #[test]
    fn only_the_import_keyword_rejects_type_arguments() {
        let code = "function f() { return [api.import<T>('x'), import.meta<T>('y'),\n\
            load<typeof import /* <T> */ ('db')>()]; }";
        let report = measure_source("a.ts", code).unwrap();
        assert_eq!(report.functions[0].calls, 3);
        assert_eq!(report.imports, ["db".into()].into());
    }

    #[test]
    fn never_blanks_invalid_syntax_or_runtime_expressions() {
        for code in [
            "export * from 'a' with { type: getValue() };",
            "export * from 'a' with { type: 'a' extra: 'b' };",
            "const m = original<typeof import('a', 'b')>();",
            "const m = original<typeof import<T>('a')>();",
            "const r = sql<{ id: }>`x`;",
            "const v = <p>R&D</p>; const x = &a;",
        ] {
            assert!(measure_source("a.tsx", code).is_err(), "{code}");
        }
    }
}

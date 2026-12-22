//! Purpose: Recover imported type arguments, generic template tags and abstract override fields.
//! Invariants: Only complete type syntax can disappear. The retry must confirm its owner.
//! Verify: cargo test --locked --test parse_typescript --test parse_templates

use super::{Change, Fill, Node};
use std::ops::Range;

pub(super) const IMPORT: &str = "import";

// The grammar can read the outer call as comparisons without reporting an error.
pub(super) fn validate_imports(root: Node, code: &str) -> Result<(), String> {
    for (pos, _) in code.match_indices(IMPORT) {
        if let Some(call) = import_call(root, pos)
            && let Some(args) = call.child_by_field_name("type_arguments")
        {
            let point = args.start_position();
            return Err(format!(
                "line {}, column {}: parser rejected type arguments on import",
                point.row + 1,
                point.column + 1
            ));
        }
    }
    Ok(())
}

pub(super) fn imports(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    for (pos, _) in code.match_indices(IMPORT) {
        if let Some(call) = import_call(root, pos)
            && single_module_specifier(call)
            && import_type(root, call, code)
        {
            changes.push((pos, Change::Fill(Fill::ImportType, call.byte_range().len())));
        }
    }
}

pub(super) fn collect(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    imports(root, code, changes);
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
    let Some(args) = call.child_by_field_name("arguments") else {
        return false;
    };
    args.children(&mut args.walk())
        .filter_map(argument_kind)
        .eq(["(", "string", ")"])
}

fn import_type(root: Node, call: Node, code: &str) -> bool {
    in_arguments(root, call, code) || (root.has_error() && suffixed_type(root, call, code))
}

fn in_arguments(root: Node, call: Node, code: &str) -> bool {
    let before = code[..call.start_byte()].trim_end();
    let prefix = before.strip_suffix("typeof").unwrap_or(before).trim_end();
    prefix.ends_with('<') && misread_argument(root, call, code)
}

fn suffixed_type(root: Node, mut node: Node, code: &str) -> bool {
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "member_expression" => node = parent,
            "readonly_type" => return true,
            "ERROR" | "type_annotation" | "type_alias_declaration" | "as_expression" => {
                let next = super::next_token(root, code, node.end_byte());
                return next.as_ref().map(Node::kind) == Some("[");
            }
            _ => break,
        }
    }
    false
}

// Skip imports the first tree already puts in a type, including types inside generic tags.
fn misread_argument(root: Node, mut node: Node, code: &str) -> bool {
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "unary_expression" | "member_expression" | "subscript_expression" => node = parent,
            "binary_expression" => {
                let Some(next) = super::next_token(root, code, node.end_byte()) else {
                    return false;
                };
                return matches!(next.kind(), ">" | ",")
                    && (awaited_call(parent, code, next) || rejected_arguments(parent));
            }
            _ => break,
        }
    }
    false
}

// With a single argument, the grammar can read await f<T>(x) as two
// comparisons without reporting an error.
fn awaited_call(expr: Node, code: &str, next: Node) -> bool {
    let (Some(left), Some(outer)) = (expr.child_by_field_name("left"), expr.parent()) else {
        return false;
    };
    if left.kind() != "await_expression" || outer.kind() != "binary_expression" {
        return false;
    }
    let rest = code[outer.end_byte()..].trim_start_matches([' ', '\t']);
    code[left.end_byte()..].starts_with('<')
        && code[next.start_byte()..].starts_with(">(")
        && (rest.is_empty() || rest.starts_with(['\r', '\n']))
}

fn followed_by_error(mut node: Node) -> bool {
    while let Some(next) = node.next_sibling() {
        if !crate::syntax::comment(next) {
            return next.is_error();
        }
        node = next;
    }
    false
}

// A runtime comparison can have the same prefix. Require a local error before
// treating its right operand as a type argument in other expressions.
fn rejected_arguments(mut expr: Node) -> bool {
    while !expr.has_error() {
        if followed_by_error(expr) {
            return true;
        }
        let Some(parent) = expr.parent() else {
            return false;
        };
        match parent.kind() {
            "variable_declarator"
            | "lexical_declaration"
            | "sequence_expression"
            | "arguments"
            | "assignment_expression" => {
                expr = parent;
            }
            "binary_expression" | "ERROR" => return parent.has_error(),
            _ => return false,
        }
    }
    true
}

pub(super) fn valid_import(owner: Node, range: Range<usize>) -> bool {
    let keyword = range.start..range.start + IMPORT.len();
    let Some(mut node) = owner.descendant_for_byte_range(keyword.start, keyword.end) else {
        return false;
    };
    if node.byte_range() != keyword || !matches!(node.kind(), "identifier" | "type_identifier") {
        return false;
    }
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "type_arguments" | "array_type" | "lookup_type" | "readonly_type" => {
                return parent.end_byte() >= range.end;
            }
            "type_query" | "member_expression" | "nested_identifier" | "nested_type_identifier" => {
                node = parent
            }
            _ => break,
        }
    }
    false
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

//! Purpose: Trace local names across a proposed extraction.
//! Invariants: Resolve uses in source order. Names in disjoint scopes never share reads or writes.
//! Verify: cargo test --locked --test hints

use super::blocks::{is_loop, nested, sequence};
use crate::engine::Index;
use big_code_analysis::tree_sitter::Node;
use std::collections::{BTreeMap, BTreeSet};

type Names = BTreeSet<String>;

pub(super) struct Binding<'a> {
    name: &'a str,
    declaration: Option<usize>,
    end: usize,
    reads: Vec<usize>,
    writes: Vec<usize>,
}

fn intersects(positions: &[usize], range: std::ops::Range<usize>) -> bool {
    let i = match positions.binary_search(&range.start) {
        Ok(i) | Err(i) => i,
    };
    matches!(positions.get(i), Some(&pos) if pos < range.end)
}

impl Binding<'_> {
    fn record(&mut self, target: Node, parent: Node, pos: usize) {
        if assignment(target, parent) {
            self.writes.push(pos);
            if has_operator(parent, &["="]) {
                return;
            }
        }
        self.reads.push(pos);
    }

    fn crosses_iteration(&self, block: Node) -> bool {
        let mut child = block;
        while let Some(owner) = child.parent() {
            if owner.end_byte() > self.end {
                break;
            }
            if matches!(self.declaration, Some(pos) if pos >= owner.start_byte()) {
                break;
            }
            if is_loop(owner) && intersects(&self.reads, owner.byte_range()) {
                return true;
            }
            child = owner;
        }
        false
    }

    fn input(&self, block: Node, written: bool) -> bool {
        let visible = matches!(self.name, "this" | "self")
            || matches!(self.declaration, Some(pos) if pos < block.start_byte());
        visible && (written || intersects(&self.reads, block.byte_range()))
    }

    fn output(&self, block: Node, written: bool) -> bool {
        let local = matches!(self.declaration, Some(pos) if block.byte_range().contains(&pos));
        let later = matches!(self.reads.last(), Some(&pos) if pos >= block.end_byte());
        (local || written) && (later || self.crosses_iteration(block))
    }
}

pub(super) fn interface(bindings: &[Binding], block: Node) -> (Names, Names) {
    let mut inputs = Names::new();
    let mut outputs = Names::new();
    for var in bindings {
        let written = intersects(&var.writes, block.byte_range());
        if var.input(block, written) {
            inputs.insert(var.name.to_owned());
        }
        if var.output(block, written) {
            outputs.insert(var.name.to_owned());
        }
    }
    (inputs, outputs)
}

fn field(n: Node, name: &str) -> bool {
    let Some(parent) = n.parent() else {
        return false;
    };
    for child in parent.children_by_field_name(name, &mut parent.walk()) {
        if child == n {
            return true;
        }
    }
    false
}

fn variable(node: Node) -> bool {
    if !matches!(
        node.kind(),
        "identifier"
            | "shorthand_property_identifier"
            | "shorthand_property_identifier_pattern"
            | "this"
            | "self"
            | "this_expression"
    ) {
        return false;
    }
    let Some(parent) = node.parent() else {
        return false;
    };
    match parent.kind() {
        "field_access"
        | "member_access_expression"
        | "attribute"
        | "selector_expression"
        | "member_expression"
        | "method_invocation"
        | "keyword_argument"
        | "field_expression" => {
            !field(node, "name")
                && !field(node, "property")
                && !field(node, "field")
                && !field(node, "attribute")
        }
        "labeled_statement" | "goto_statement" | "break_statement" | "continue_statement" => false,
        _ => !field(node, "type"),
    }
}

fn pattern(mut n: Node) -> Node {
    while let Some(p) = n.parent() {
        let wraps = match p.kind() {
            "pointer_declarator"
            | "reference_declarator"
            | "array_declarator"
            | "parenthesized_declarator"
            | "object_pattern"
            | "array_pattern"
            | "match_pattern"
            | "tuple_pattern"
            | "slice_pattern"
            | "list_pattern"
            | "rest_pattern"
            | "pattern_list"
            | "list_splat_pattern"
            | "dictionary_splat_pattern"
            | "reference_pattern"
            | "mut_pattern"
            | "expression_list" => true,
            "assignment_pattern" => field(n, "left"),
            "pair_pattern" => field(n, "value"),
            "tuple_struct_pattern" => !field(n, "type"),
            _ => false,
        };
        if !wraps {
            break;
        }
        n = p;
    }
    n
}

fn declaration(n: Node, parent: Node) -> bool {
    match parent.kind() {
        "formal_parameters" | "parameters" | "closure_parameters" | "typed_parameter"
        | "self_parameter" | "implicit_parameter" => true,
        "parameter"
        | "formal_parameter"
        | "parameter_declaration"
        | "required_parameter"
        | "optional_parameter"
        | "default_parameter"
        | "typed_default_parameter"
        | "catch_formal_parameter"
        | "catch_declaration"
        | "variadic_parameter_declaration" => {
            field(n, "name") || field(n, "pattern") || field(n, "declarator")
        }
        "arrow_function" | "catch_clause" => field(n, "parameter"),
        _ => local_declaration(n, parent),
    }
}

fn local_declaration(n: Node, parent: Node) -> bool {
    match parent.kind() {
        "variable_declarator" | "var_spec" | "const_spec" | "enhanced_for_statement" => {
            field(n, "name")
        }
        "let_declaration" | "for_expression" | "let_condition" | "match_arm" => field(n, "pattern"),
        "declaration" | "init_declarator" | "for_range_loop" => field(n, "declarator"),
        "short_var_declaration" | "for_statement" | "foreach_statement" => field(n, "left"),
        "range_clause" => field(n, "left") && has_operator(parent, &[":="]),
        "for_in_statement" => field(n, "left") && parent.child_by_field_name("kind").is_some(),
        _ => false,
    }
}

fn has_operator(node: Node, ops: &[&str]) -> bool {
    for child in node.children(&mut node.walk()) {
        if ops.contains(&child.kind()) {
            return true;
        }
    }
    false
}

fn assignment(n: Node, parent: Node) -> bool {
    match parent.kind() {
        "assignment"
        | "assignment_expression"
        | "assignment_statement"
        | "augmented_assignment"
        | "augmented_assignment_expression"
        | "compound_assignment_expr"
        | "range_clause"
        | "for_in_statement" => field(n, "left"),
        "update_expression"
        | "postfix_unary_expression"
        | "prefix_unary_expression"
        | "inc_statement"
        | "dec_statement" => has_operator(parent, &["++", "--"]),
        _ => false,
    }
}

fn python_alias_end(mut target: Node, root: Node) -> Option<usize> {
    while matches!(
        target.kind(),
        "tuple" | "list" | "list_splat" | "parenthesized_expression"
    ) {
        target = target.parent()?;
    }
    if target.kind() != "as_pattern_target" {
        return None;
    }
    let owner = target.parent()?.parent()?;
    match owner.kind() {
        "with_item" => Some(root.end_byte()),
        "except_clause" => Some(owner.end_byte()),
        _ => None,
    }
}

fn python_binding_end(n: Node, parent: Node, root: Node) -> Option<usize> {
    match parent.kind() {
        "assignment" if field(n, "left") => Some(root.end_byte()),
        "named_expression" if field(n, "name") => Some(root.end_byte()),
        "except_clause" if field(n, "alias") => Some(parent.end_byte()),
        _ => python_alias_end(parent, root),
    }
}

fn scope_end(n: Node, root: Node) -> usize {
    let mut child = n;
    while let Some(node) = child.parent() {
        if node == root || sequence(node) || is_loop(node) {
            return node.end_byte();
        }
        match node.kind() {
            "catch_clause" | "match_arm" | "if_statement" | "if_expression"
            | "switch_statement" => return node.end_byte(),
            "variable_declaration" if matches!(node.child(0), Some(first) if first.kind() == "var") =>
            {
                return root.end_byte();
            }
            _ => child = node,
        }
    }
    root.end_byte()
}

#[derive(Default)]
struct Locals<'a> {
    bindings: Vec<Binding<'a>>,
    by_name: BTreeMap<&'a str, Vec<usize>>,
}

impl<'a> Locals<'a> {
    fn resolve(&mut self, name: &'a str, pos: usize) -> Option<usize> {
        let indices = self.by_name.get_mut(name)?;
        while let Some(&i) = indices.last() {
            if self.bindings[i].end > pos {
                return Some(i);
            }
            indices.pop();
        }
        None
    }

    fn define(&mut self, name: &'a str, declaration: Option<usize>, end: usize) -> usize {
        let i = self.bindings.len();
        self.by_name.entry(name).or_default().push(i);
        self.bindings.push(Binding {
            name,
            declaration,
            end,
            reads: Vec::new(),
            writes: Vec::new(),
        });
        i
    }

    fn observe(&mut self, root: Node, node: Node, name: &'a str, python: bool) {
        let target = pattern(node);
        let Some(parent) = target.parent() else {
            return;
        };
        let pos = node.start_byte();
        if declaration(target, parent) {
            self.define(name, Some(pos), scope_end(node, root));
            return;
        }
        let current = self.resolve(name, pos);
        if python && let Some(end) = python_binding_end(target, parent, root) {
            if let Some(i) = current
                && self.bindings[i].end <= end
            {
                let binding = &mut self.bindings[i];
                binding.declaration.get_or_insert(pos);
                binding.writes.push(pos);
            } else {
                self.define(name, Some(pos), end);
            }
            return;
        }
        let i = match current {
            Some(i) => i,
            None => self.define(name, None, root.end_byte()),
        };
        self.bindings[i].record(target, parent, pos);
    }
}

pub(super) fn bindings<'a>(
    root: Node,
    code: &'a str,
    index: &Index,
    python: bool,
) -> Vec<Binding<'a>> {
    let mut locals = Locals::default();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node != root && nested(node, index) {
            continue;
        }
        if variable(node) {
            let name = &code[node.byte_range()];
            if name != "_" {
                locals.observe(root, node, name, python);
            }
        }
        for i in (0..node.child_count()).rev() {
            stack.push(node.child(i as u32).unwrap());
        }
    }
    locals.bindings
}

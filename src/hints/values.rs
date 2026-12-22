//! Purpose: Trace local names across a proposed extraction.
//! Invariants: Resolve uses in source order. Names in disjoint scopes never share reads or writes.
//! Verify: cargo test --locked --test hints

mod captures;
mod events;
mod later;
mod repeated;

pub(super) use later::needs_later_declaration;

use super::blocks::{is_loop, sequence};
use crate::engine::Index;
use big_code_analysis::tree_sitter::Node;
use events::{Action, Event};
use std::collections::{BTreeMap, BTreeSet};

type Names = BTreeSet<String>;

#[derive(Default)]
pub(super) struct Binding<'a> {
    name: &'a str,
    declaration: Option<usize>,
    hoisted: bool,
    end: usize,
    captured_reads: Vec<usize>,
    first_captured_write: Option<usize>,
    nonlocal_declarations: Vec<usize>,
    reads: Vec<usize>,
    writes: Vec<usize>,
    bare_redeclarations: Vec<usize>,
    initializers: Vec<std::ops::Range<usize>>,
}

fn intersects(positions: &[usize], range: std::ops::Range<usize>) -> bool {
    let i = match positions.binary_search(&range.start) {
        Ok(i) | Err(i) => i,
    };
    matches!(positions.get(i), Some(&pos) if pos < range.end)
}

impl Binding<'_> {
    fn write(&mut self, pos: usize, captured: bool) {
        self.writes.push(pos);
        if captured {
            self.first_captured_write.get_or_insert(pos);
        }
    }

    fn record(&mut self, target: Node, parent: Node, pos: usize, captured: bool) {
        if assignment(target, parent) {
            self.write(pos, captured);
            if has_operator(parent, &["=", ":="]) {
                return;
            }
        }
        if captured {
            self.captured_reads.push(pos);
        }
        self.reads.push(pos);
    }

    fn crosses_iteration(&self, block: Node, read_later: bool) -> bool {
        let mut child = block;
        while let Some(owner) = child.parent() {
            if owner.end_byte() > self.end {
                break;
            }
            if !self.hoisted && matches!(self.declaration, Some(pos) if pos >= owner.start_byte()) {
                break;
            }
            // A pass that skips the write must preserve the result for a later reader.
            if is_loop(owner) && (read_later || self.reads_on_next_iteration(owner, block)) {
                return true;
            }
            child = owner;
        }
        false
    }

    fn bound_before(&self, block: Node) -> bool {
        if self.hoisted && matches!(self.writes.first(), Some(&at) if at < block.start_byte()) {
            return true;
        }
        match self.declaration {
            Some(pos) => pos < block.start_byte(),
            None => matches!(self.name, "this" | "self"),
        }
    }

    fn input(&self, block: Node, defined: bool, carried: bool, output: bool) -> bool {
        let read = intersects(&self.reads, block.byte_range());
        if !self.bound_before(block) {
            let incoming = read && !self.restarts(block.byte_range());
            return self.hoisted && (carried || incoming);
        }
        let used = defined || read || intersects(&self.nonlocal_declarations, block.byte_range());
        used && (output || !self.restarts(block.byte_range()))
    }

    fn declared_in(&self, block: Node) -> bool {
        matches!(self.declaration, Some(pos) if block.byte_range().contains(&pos))
            || intersects(&self.bare_redeclarations, block.byte_range())
    }

    fn read_later(&self, block: Node) -> bool {
        let later = matches!(self.reads.last(), Some(&pos) if pos >= block.end_byte());
        // A closure written before the block can run after it.
        let earlier_capture =
            matches!(self.captured_reads.first(), Some(&pos) if pos < block.start_byte());
        later || earlier_capture
    }
}

pub(super) fn interface(
    bindings: &[Binding],
    block: Node,
    language: &str,
) -> Option<(Names, Names)> {
    let mut inputs = Names::new();
    let mut outputs = Names::new();
    for var in bindings {
        if var.capture_can_change(block, language) {
            return None;
        }
        let written = intersects(&var.writes, block.byte_range());
        let defined = written || var.declared_in(block);
        let later = defined && var.read_later(block);
        let carried = defined && var.crosses_iteration(block, later);
        let output = carried || later;
        if var.input(block, defined, carried, output) {
            inputs.insert(var.name.to_owned());
        }
        if output {
            outputs.insert(var.name.to_owned());
        }
    }
    Some((inputs, outputs))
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
            | "implicit_parameter"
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
            "assignment_pattern" | "object_assignment_pattern" => field(n, "left"),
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
        "lambda_parameters"
        | "inferred_parameters"
        | "formal_parameters"
        | "parameters"
        | "closure_parameters"
        | "typed_parameter"
        | "self_parameter"
        | "implicit_parameter" => true,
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
        "lambda_expression" => field(n, "parameters"),
        "lambda_capture_initializer" => field(n, "left"),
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
        "short_var_declaration" | "for_statement" | "foreach_statement" | "for_in_clause" => {
            field(n, "left")
        }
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
        "named_expression" => field(n, "name"),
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
        "for_statement" | "assignment" if field(n, "left") => Some(root.end_byte()),
        "named_expression" | "class_definition" if field(n, "name") => Some(root.end_byte()),
        "except_clause" if field(n, "alias") => Some(parent.end_byte()),
        _ => python_alias_end(parent, root),
    }
}

fn scope<'tree>(n: Node<'tree>, root: Node<'tree>) -> Node<'tree> {
    let mut child = n;
    while let Some(node) = child.parent() {
        if matches!(node.kind(), "switch_case" | "switch_default") {
            return node.parent().unwrap_or(node);
        }
        if node == root || sequence(node) || is_loop(node) {
            return node;
        }
        match node.kind() {
            "catch_clause" | "match_arm" | "if_statement" | "if_expression"
            | "switch_statement" => return node,
            _ => child = node,
        }
    }
    root
}

type BindingKey<'a> = (&'a str, Option<usize>);

#[derive(Default)]
struct Locals<'a> {
    bindings: Vec<Binding<'a>>,
    by_name: BTreeMap<BindingKey<'a>, Vec<usize>>,
}

impl<'a> Locals<'a> {
    fn resolve(&mut self, key: BindingKey<'a>, pos: usize) -> Option<usize> {
        let indices = self.by_name.get_mut(&key)?;
        while let Some(&i) = indices.last() {
            if self.bindings[i].end > pos {
                return Some(i);
            }
            indices.pop();
        }
        None
    }

    fn define(&mut self, key: BindingKey<'a>, declaration: Option<usize>, end: usize) -> usize {
        let i = self.bindings.len();
        self.by_name.entry(key).or_default().push(i);
        self.bindings.push(Binding {
            name: key.0,
            declaration,
            end,
            ..Binding::default()
        });
        i
    }

    fn binding(
        &mut self,
        (name, class): BindingKey<'a>,
        at: usize,
        end: usize,
    ) -> &mut Binding<'a> {
        if class.is_some()
            && let Some(i) = self.resolve((name, class), at)
        {
            return &mut self.bindings[i];
        }
        let local = (name, None);
        let i = match self.resolve(local, at) {
            Some(i) if self.bindings[i].end <= end => i,
            _ => self.define(local, None, end),
        };
        &mut self.bindings[i]
    }

    fn observe(&mut self, event: Event<'a, '_>, root: Node) {
        let at = event.at;
        let name = (event.name, event.class);
        match event.action {
            Action::Declare { pos, end } => {
                self.define(name, Some(pos), end);
            }
            Action::BindLocal { end, var } => self.binding(name, at, end).bind(at, var),
            Action::RequireNonlocal => {
                self.binding(name, at, root.end_byte())
                    .nonlocal_declarations
                    .push(at);
            }
            Action::WriteNonlocal { captured } => {
                self.binding(name, at, root.end_byte()).write(at, captured);
            }
            Action::Use {
                target,
                parent,
                captured,
            } => self
                .binding(name, at, root.end_byte())
                .record(target, parent, at, captured),
        }
    }
}

pub(super) fn bindings<'a>(
    root: Node,
    code: &'a str,
    index: &Index,
    python: bool,
) -> Vec<Binding<'a>> {
    let mut locals = Locals::default();
    for event in events::collect(root, code, index, python) {
        locals.observe(event, root);
    }
    locals.bindings
}

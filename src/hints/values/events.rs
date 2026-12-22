//! Purpose: Put declarations and uses in the order needed to resolve captured names.
//! Invariants: Each function owns its parameters and locals. Defaults see the enclosing scope.
//! Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr078_closures.py

use super::{declaration, field, pattern, python_binding_end, scope, variable};
use crate::{engine::Index, hints::blocks::nested};
use big_code_analysis::tree_sitter::Node;
use std::collections::BTreeSet;

pub(super) struct Event<'code, 'tree> {
    pub at: usize,
    pub name: &'code str,
    pub action: Action<'tree>,
}

pub(super) enum Action<'tree> {
    Declare {
        pos: usize,
        end: usize,
    },
    BindPython {
        end: usize,
    },
    RequireNonlocal,
    WriteNonlocal,
    Use {
        target: Node<'tree>,
        parent: Node<'tree>,
        captured: bool,
    },
}

#[derive(Clone, Copy)]
struct Function<'tree> {
    node: Node<'tree>,
    body: usize,
    depth: usize,
}

impl<'tree> Function<'tree> {
    fn new(node: Node<'tree>, depth: usize) -> Self {
        let body = node.child_by_field_name("body").unwrap_or(node);
        Self {
            node,
            body: body.start_byte(),
            depth,
        }
    }

    fn captured(self, pos: usize) -> bool {
        self.depth > 1 || self.depth == 1 && pos >= self.body
    }
}

struct Walk<'code, 'tree> {
    code: &'code str,
    python: bool,
    nonlocal: BTreeSet<(usize, &'code str)>,
    events: Vec<Event<'code, 'tree>>,
}

impl<'code, 'tree> Walk<'code, 'tree> {
    fn declare(&mut self, name: &'code str, pos: usize, at: usize, end: usize) {
        self.events.push(Event {
            at,
            name,
            action: Action::Declare { pos, end },
        });
    }

    fn enter(&mut self, node: Node<'tree>, outer: Function<'tree>) -> Function<'tree> {
        let function = Function::new(node, outer.depth + 1);
        if matches!(
            node.kind(),
            "function_expression"
                | "function_declaration"
                | "generator_function"
                | "generator_function_declaration"
                | "method_definition"
        ) {
            self.declare(
                "this",
                node.start_byte(),
                node.start_byte(),
                node.end_byte(),
            );
        }
        if let Some(id) = node.child_by_field_name("name") {
            let name = &self.code[id.byte_range()];
            match node.kind() {
                "function_expression" | "generator_function" => {
                    self.declare(name, id.start_byte(), node.start_byte(), node.end_byte())
                }
                "function_declaration"
                | "generator_function_declaration"
                | "local_function_statement" => {
                    let owner = scope(node, outer.node);
                    self.declare(name, id.start_byte(), owner.start_byte(), owner.end_byte());
                }
                "function_definition" if self.python => self.declare(
                    name,
                    id.start_byte(),
                    id.start_byte(),
                    outer.node.end_byte(),
                ),
                _ => {}
            }
        }
        function
    }

    fn local(&mut self, function: Function, node: Node, name: &'code str, parent: Node) {
        let pos = node.start_byte();
        if parent.kind() == "for_in_clause" {
            return self.comprehension(name, pos, parent);
        }
        let owner = scope(node, function.node);
        let at = match parent.kind() {
            _ if pos < function.body => function.body,
            "let_declaration" | "short_var_declaration" | "var_spec" | "const_spec" => {
                parent.end_byte()
            }
            "variable_declarator"
                if matches!(
                    parent.parent().as_ref().map(Node::kind),
                    Some("variable_declaration" | "lexical_declaration")
                ) =>
            {
                owner.start_byte().max(function.body)
            }
            _ => pos,
        };
        self.declare(name, pos, at, owner.end_byte());
    }

    fn comprehension(&mut self, name: &'code str, pos: usize, clause: Node) {
        let Some(owner) = clause.parent() else { return };
        // The result expression precedes the loop in the source. The iterable sees outer names.
        if let Some(body) = owner.child_by_field_name("body") {
            self.declare(name, pos, owner.start_byte(), body.end_byte());
        }
        self.declare(name, pos, clause.end_byte(), owner.end_byte());
    }

    fn python_local(
        &mut self,
        function: Function,
        name: &'code str,
        target: Node,
        parent: Node,
    ) -> bool {
        let key = (function.node.id(), name);
        let pos = target.start_byte();
        match parent.kind() {
            "nonlocal_statement" => {
                self.nonlocal.insert(key);
                self.events.push(Event {
                    at: pos,
                    name,
                    action: Action::RequireNonlocal,
                });
                return true;
            }
            "global_statement" => {
                self.declare(name, pos, function.body, function.node.end_byte());
                return true;
            }
            _ => {}
        }
        let nested = function.depth > 0;
        let Some(end) = python_binding_end(target, parent, function.node, nested) else {
            return false;
        };
        let action = if self.nonlocal.contains(&key) {
            Action::WriteNonlocal
        } else if nested {
            self.declare(name, pos, function.body, end);
            return true;
        } else {
            Action::BindPython { end }
        };
        self.events.push(Event {
            at: pos,
            name,
            action,
        });
        true
    }

    fn observe(&mut self, function: Function<'tree>, node: Node<'tree>) {
        let name = &self.code[node.byte_range()];
        let target = pattern(node);
        let Some(parent) = target.parent() else {
            return;
        };
        if name == "_" || parent == function.node && field(node, "name") {
            return;
        }
        if self.python && self.python_local(function, name, target, parent) {
            return;
        }
        if declaration(target, parent) {
            self.local(function, node, name, parent);
            return;
        }
        let at = node.start_byte();
        self.events.push(Event {
            at,
            name,
            action: Action::Use {
                target,
                parent,
                captured: function.captured(at),
            },
        });
    }
}

pub(super) fn collect<'code, 'tree>(
    root: Node<'tree>,
    code: &'code str,
    index: &Index,
    python: bool,
) -> Vec<Event<'code, 'tree>> {
    let mut walk = Walk {
        code,
        python,
        nonlocal: BTreeSet::new(),
        events: Vec::new(),
    };
    let mut stack = vec![(root, Function::new(root, 0))];
    while let Some((node, mut function)) = stack.pop() {
        if node != root && nested(node, index) {
            function = walk.enter(node, function);
        }
        if variable(node) {
            walk.observe(function, node);
        }
        for i in (0..node.child_count()).rev() {
            stack.push((node.child(i as u32).unwrap(), function));
        }
    }
    // A parameter starts shadowing at the body, even when its default reads the same name.
    walk.events.sort_by_key(position);
    walk.events
}

fn position(event: &Event) -> usize {
    event.at
}

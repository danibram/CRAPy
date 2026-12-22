//! Purpose: Put declarations and uses in the order needed to resolve captured names.
//! Invariants: Each function owns its parameters and locals. Python defaults see the enclosing scope.
//! Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr078_closures.py

use super::{declaration, field, has_operator, pattern, python_binding_end, scope, variable};
use crate::{engine::Index, hints::blocks::nested};
use big_code_analysis::tree_sitter::Node;
use std::collections::BTreeSet;

pub(super) struct Event<'code, 'tree> {
    pub at: usize,
    pub name: &'code str,
    pub class: Option<usize>,
    pub action: Action<'tree>,
}

pub(super) enum Action<'tree> {
    Declare {
        pos: usize,
        end: usize,
    },
    BindLocal {
        end: usize,
        var: Option<Node<'tree>>,
    },
    RequireNonlocal,
    WriteNonlocal {
        captured: bool,
    },
    Use {
        target: Node<'tree>,
        parent: Node<'tree>,
        captured: bool,
    },
}

#[derive(Clone, Copy)]
struct Function<'tree> {
    node: Node<'tree>,
    parameter_start: usize,
    body: usize,
    // Reads from this offset onward can run after the proposed block.
    capture_start: Option<usize>,
    class: Option<usize>,
}

fn owns_this(node: Node) -> bool {
    matches!(
        node.kind(),
        "function_expression"
            | "function_declaration"
            | "generator_function"
            | "generator_function_declaration"
            | "method_definition"
            | "class_static_block"
    )
}

impl<'tree> Function<'tree> {
    fn new(node: Node<'tree>, outer: Option<Self>) -> Self {
        let body = node.child_by_field_name("body").unwrap_or(node);
        let parameter_start = parameter_scope_start(node, body);
        let (class, capture_start) = match outer {
            None => (None, None),
            Some(outer) if node.kind() == "class_definition" => {
                (Some(node.id()), outer.capture_start)
            }
            Some(outer)
                if node.kind() == "class_static_block" || outer.captured(node.start_byte()) =>
            {
                (outer.class, outer.capture_start)
            }
            Some(outer) => (outer.class, Some(parameter_start)),
        };
        Self {
            node,
            parameter_start,
            body: body.start_byte(),
            capture_start,
            class,
        }
    }

    fn captured(self, pos: usize) -> bool {
        matches!(self.capture_start, Some(start) if pos >= start)
    }
}

fn parameter_scope_start(node: Node, body: Node) -> usize {
    if owns_this(node) || node.kind() == "arrow_function" {
        return node
            .child_by_field_name("parameters")
            .unwrap_or(body)
            .start_byte();
    }
    body.start_byte()
}

struct Walk<'code, 'tree> {
    root: Node<'tree>,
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
            class: None,
            action: Action::Declare { pos, end },
        });
    }

    fn declare_this(&mut self, node: Node) {
        self.declare(
            "this",
            node.start_byte(),
            node.start_byte(),
            node.end_byte(),
        );
    }

    fn enter(&mut self, node: Node<'tree>, outer: Function<'tree>) -> Function<'tree> {
        let function = Function::new(node, Some(outer));
        if owns_this(node) {
            self.declare_this(node);
        }
        if let Some(id) = node.child_by_field_name("name") {
            let name = &self.code[id.byte_range()];
            match node.kind() {
                "function_expression" | "generator_function" => {
                    self.declare(name, id.start_byte(), node.start_byte(), node.end_byte())
                }
                "function_declaration" | "generator_function_declaration" => {
                    let owner = scope(node, outer.node);
                    self.declare(
                        name,
                        owner.start_byte(),
                        owner.start_byte(),
                        owner.end_byte(),
                    );
                }
                "local_function_statement" => {
                    let owner = scope(node, outer.node);
                    self.declare(name, id.start_byte(), owner.start_byte(), owner.end_byte());
                }
                "function_definition" if self.python => {
                    self.bind(outer, name, id.start_byte(), outer.node.end_byte(), None);
                }
                _ => {}
            }
        }
        function
    }

    fn local(
        &mut self,
        function: Function,
        name: &'code str,
        pos: usize,
        target: Node,
        pattern_parent: Node<'tree>,
    ) {
        if pattern_parent.kind() == "for_in_clause" {
            return self.comprehension(name, pos, pattern_parent);
        }
        if is_var(pattern_parent) {
            return self.bind(
                function,
                name,
                pos,
                function.node.end_byte(),
                Some(pattern_parent),
            );
        }
        let owner = scope(target, function.node);
        let at = match pattern_parent.kind() {
            _ if pos < function.body => function.parameter_start,
            "let_declaration" | "short_var_declaration" | "var_spec" | "const_spec" => {
                pattern_parent.end_byte()
            }
            "variable_declarator"
                if matches!(
                    pattern_parent.parent().as_ref().map(Node::kind),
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
                    class: None,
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
        let Some(end) = python_binding_end(target, parent, function.node) else {
            return false;
        };
        self.bind(function, name, pos, end, None);
        true
    }

    fn bind(
        &mut self,
        function: Function,
        name: &'code str,
        pos: usize,
        end: usize,
        var: Option<Node<'tree>>,
    ) {
        let (class, action) = if self.nonlocal.contains(&(function.node.id(), name)) {
            let captured = function.captured(pos);
            (None, Action::WriteNonlocal { captured })
        } else if function.node.kind() == "class_definition" {
            (function.class, Action::Declare { pos, end })
        } else if function.node != self.root {
            return self.declare(name, pos, function.body, end);
        } else {
            (None, Action::BindLocal { end, var })
        };
        self.events.push(Event {
            at: pos,
            name,
            class,
            action,
        });
    }

    fn imports(&mut self, function: Function, statement: Node) {
        for item in statement.children_by_field_name("name", &mut statement.walk()) {
            let id = match item.kind() {
                "aliased_import" => item.child_by_field_name("alias"),
                "dotted_name" => item.named_child(0),
                _ => None,
            };
            if let Some(id) = id {
                let name = &self.code[id.byte_range()];
                self.bind(
                    function,
                    name,
                    id.start_byte(),
                    function.node.end_byte(),
                    None,
                );
            }
        }
    }

    fn observe(&mut self, function: Function<'tree>, node: Node<'tree>) {
        let name = &self.code[node.byte_range()];
        if name == "_" && matches!(node.language().name(), Some("go" | "rust")) {
            return;
        }
        let target = pattern(node);
        let Some(parent) = target.parent() else {
            return;
        };
        if parent == function.node && field(node, "name") {
            return;
        }
        if self.python && self.python_local(function, name, target, parent) {
            return;
        }
        let at = node.start_byte();
        if declaration(target, parent) {
            self.local(function, name, at, target, parent);
            return;
        }
        self.events.push(Event {
            at,
            name,
            class: function.class,
            action: Action::Use {
                target,
                parent,
                captured: function.captured(at),
            },
        });
    }
}

fn class_owner<'a>(id: Node<'a>, root: Node<'a>) -> Option<Node<'a>> {
    if !matches!(id.kind(), "identifier" | "type_identifier") {
        return None;
    }
    let class = id.parent()?;
    match (class.kind(), class.parent()?.kind()) {
        ("class", _) if field(id, "name") => Some(class),
        (
            "class_declaration" | "abstract_class_declaration",
            "statement_block" | "switch_case" | "switch_default",
        ) if field(id, "name") => Some(scope(class, root)),
        _ => None,
    }
}

fn is_var(pattern_parent: Node) -> bool {
    let kind = match pattern_parent.kind() {
        "for_in_statement" => pattern_parent.child_by_field_name("kind"),
        "variable_declarator" => {
            let Some(decl) = pattern_parent.parent() else {
                return false;
            };
            decl.child(0)
        }
        _ => None,
    };
    matches!(kind, Some(token) if token.kind() == "var")
}

fn child_scope<'tree>(
    walk: &mut Walk,
    function: Function<'tree>,
    node: Node<'tree>,
    child: Node<'tree>,
) -> Function<'tree> {
    if matches!(node.kind(), "field_definition" | "public_field_definition")
        && node.child_by_field_name("value") == Some(child)
    {
        walk.declare_this(child);
        if has_operator(node, &["static"]) {
            return function;
        }
        return Function {
            capture_start: Some(child.start_byte()),
            ..function
        };
    }
    if node.kind() == "class_definition" && child.kind() == "block" {
        // The class body runs immediately. Only its methods introduce closures.
        Function::new(node, Some(function))
    } else if node == function.node && child.start_byte() == function.body {
        // Method defaults can read class attributes. The body skips the class namespace.
        Function {
            class: None,
            ..function
        }
    } else {
        function
    }
}

pub(super) fn collect<'code, 'tree>(
    root: Node<'tree>,
    code: &'code str,
    index: &Index,
    python: bool,
) -> Vec<Event<'code, 'tree>> {
    let mut walk = Walk {
        root,
        code,
        python,
        nonlocal: BTreeSet::new(),
        events: Vec::new(),
    };
    let mut stack = vec![(root, Function::new(root, None))];
    while let Some((node, mut function)) = stack.pop() {
        if python && matches!(node.kind(), "import_statement" | "import_from_statement") {
            walk.imports(function, node);
            continue;
        }
        if node != root && nested(node, index) {
            function = walk.enter(node, function);
        }
        if let Some(owner) = class_owner(node, function.node) {
            walk.declare(
                &code[node.byte_range()],
                node.start_byte(),
                owner.start_byte(),
                owner.end_byte(),
            );
        } else if variable(node) {
            walk.observe(function, node);
        }
        for i in (0..node.child_count()).rev() {
            let child = node.child(i as u32).unwrap();
            stack.push((child, child_scope(&mut walk, function, node, child)));
        }
    }
    // A Python parameter starts shadowing at the body, even when its default reads the same name.
    // JavaScript and TypeScript parameters shadow outer names throughout the parameter list.
    walk.events.sort_by_key(position);
    walk.events
}

fn position(event: &Event) -> usize {
    event.at
}

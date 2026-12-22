//! Purpose: Find private JavaScript, TypeScript and Python functions that only forward arguments.
//! Invariants: Count names across the whole file. A single direct call must account for every use.
//! Verify: cargo test --locked --test rules_wrapper --test rules_languages

use super::{python, unparenthesized};
use crate::engine::Index;
use big_code_analysis::tree_sitter::Node;
use std::collections::{BTreeSet, HashMap};

#[derive(Default)]
struct Uses {
    occurrences: usize,
    call: Option<usize>,
}

#[derive(Default)]
pub(super) struct References<'a> {
    module: bool,
    names: HashMap<&'a str, Uses>,
    exclusions: BTreeSet<usize>,
}

impl<'a> References<'a> {
    pub(super) fn observe(&mut self, node: Node, code: &'a str) -> bool {
        match node.kind() {
            "import_statement" | "export_statement" => self.module = true,
            "member_expression" => self.module |= module_exports(node, code),
            "comment" | "async" | "type_parameters" | "type_predicate" | "asserts" => {
                self.exclusions.insert(node.start_byte());
            }
            "call_expression" | "call" => {
                if let Some((name, _)) = direct_call(node, code) {
                    self.names.entry(name).or_default().call = Some(node.start_byte());
                    self.module |= name == "require";
                }
            }
            "identifier" if python::property_name(node) => {}
            "identifier"
            | "shorthand_property_identifier"
            | "shorthand_property_identifier_pattern" => {
                let name = &code[node.byte_range()];
                self.names.entry(name).or_default().occurrences += 1;
            }
            "function_declaration"
            | "function_expression"
            | "arrow_function"
            | "function_definition" => {
                return forwards(node, code).is_some();
            }
            _ => {}
        }
        false
    }

    pub(super) fn confirmed(&self, site: Node, name: Option<&str>, index: &Index) -> bool {
        let Some(name) = name else {
            return false;
        };
        // The declaration and the call must be the only two occurrences, in either order.
        let Some(Uses {
            occurrences: 2,
            call: Some(call),
        }) = self.names.get(name)
        else {
            return false;
        };
        let Some((binding, scope)) = self.private_binding(site, name, index) else {
            return false;
        };
        // A variable's type can declare a predicate or generic signature before the arrow.
        scope.byte_range().contains(call)
            && !binding.byte_range().contains(call)
            && self.exclusions.range(binding.byte_range()).next().is_none()
    }

    fn private_binding<'tree>(
        &self,
        site: Node<'tree>,
        name: &str,
        index: &Index,
    ) -> Option<(Node<'tree>, Node<'tree>)> {
        if site.kind() == "function_definition" {
            return Some((site, python::wrapper_scope(site, name)?));
        }
        let (binding, scope) = declaration_scope(site)?;
        (self.module || index.enclosing_function(scope).is_some()).then_some((binding, scope))
    }
}

fn direct_call<'tree, 'a>(call: Node<'tree>, code: &'a str) -> Option<(&'a str, Node<'tree>)> {
    let args = call.child_by_field_name("arguments")?;
    if !matches!(args.kind(), "arguments" | "argument_list") {
        return None;
    }
    Some((
        identifier(call.child_by_field_name("function")?, code)?,
        args,
    ))
}

fn module_exports(node: Node, code: &str) -> bool {
    crate::syntax::member_name(node, code) == Some(("module", "exports"))
}

fn declaration_scope(function: Node) -> Option<(Node, Node)> {
    let (binding, declaration) = if function.kind() == "function_declaration" {
        (function, function)
    } else {
        let binding = function.parent()?;
        if binding.kind() != "variable_declarator"
            || binding.child_by_field_name("name")?.kind() != "identifier"
            || function.child_by_field_name("name").is_some()
        {
            return None;
        }
        (binding, binding.parent()?)
    };
    let scope = declaration.parent()?;
    (scope.kind() != "export_statement").then_some((binding, scope))
}

fn forwards(function: Node, code: &str) -> Option<()> {
    let call = only_call(function.child_by_field_name("body")?)?;
    let (callee, args) = direct_call(call, code)?;
    forwarded_arguments(function, args, callee, code)
}

fn forwarded_arguments(function: Node, args: Node, callee: &str, code: &str) -> Option<()> {
    let mut cursor = args.walk();
    let mut arguments = args.named_children(&mut cursor);
    if let Some(single) = function.child_by_field_name("parameter") {
        forwarded(single, arguments.next()?, callee, code)?;
    } else {
        let params = function.child_by_field_name("parameters")?;
        for param in params.named_children(&mut params.walk()) {
            forwarded(param, arguments.next()?, callee, code)?;
        }
    }
    arguments.next().is_none().then_some(())
}

fn only_call(body: Node) -> Option<Node> {
    let expression = if matches!(body.kind(), "statement_block" | "block") {
        let statement = only_child(body)?;
        if !matches!(
            statement.kind(),
            "return_statement" | "expression_statement"
        ) {
            return None;
        }
        only_child(statement)?
    } else {
        body
    };
    let call = unparenthesized(expression)?;
    // Optional calls and calls with explicit type arguments have extra children.
    (matches!(call.kind(), "call_expression" | "call") && call.child_count() == 2).then_some(call)
}

fn only_child(node: Node) -> Option<Node> {
    if node.named_child_count() == 1 {
        node.named_child(0)
    } else {
        None
    }
}

fn identifier<'a>(node: Node, code: &'a str) -> Option<&'a str> {
    (node.kind() == "identifier").then_some(&code[node.byte_range()])
}

fn parameter_pattern(param: Node) -> Option<Node> {
    if param.kind() == "typed_parameter" {
        return param.named_child(0);
    }
    if !matches!(param.kind(), "required_parameter" | "optional_parameter") {
        return Some(param);
    }
    if param.child_by_field_name("value").is_some() {
        return None;
    }
    param.child_by_field_name("pattern")
}

fn forwarded(param: Node, mut arg: Node, callee: &str, code: &str) -> Option<()> {
    let mut param = parameter_pattern(param)?;
    if matches!(
        (param.kind(), arg.kind()),
        ("rest_pattern", "spread_element")
            | ("list_splat_pattern", "list_splat")
            | ("dictionary_splat_pattern", "dictionary_splat")
    ) {
        param = only_child(param)?;
        arg = only_child(arg)?;
    }
    let name = identifier(param, code)?;
    (name != callee && name == identifier(arg, code)?).then_some(())
}

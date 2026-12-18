use super::Experimental;
use big_code_analysis::tree_sitter::Node;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Uses {
    first: usize,
    last: usize,
    gap: usize,
    reads: usize,
    writes: usize,
    ambiguous: bool,
}

#[derive(Default)]
pub(super) struct Variables<'a> {
    targets: Vec<(usize, &'a str)>,
    edges: BTreeSet<(&'a str, &'a str)>,
    tracked: BTreeMap<&'a str, Uses>,
}

fn field(n: Node, name: &str) -> bool {
    n.parent().and_then(|p| p.child_by_field_name(name)) == Some(n)
}

impl<'a> Variables<'a> {
    pub fn new(root: Node, code: &'a str) -> Self {
        let mut variables = Self::default();
        let declarator = root.child_by_field_name("declarator");
        for list in [
            root.child_by_field_name("parameters"),
            root.child_by_field_name("parameter"),
            declarator.and_then(|n| n.child_by_field_name("parameters")),
        ]
        .into_iter()
        .flatten()
        {
            if list.kind() == "identifier" {
                variables.define(list, code, 0);
            }
            for p in list.named_children(&mut list.walk()) {
                if p.kind() == "identifier" {
                    variables.define(p, code, 0);
                } else if p.kind() == "parameter_declaration"
                    && p.child_by_field_name("name").is_some()
                {
                    for id in p.children_by_field_name("name", &mut p.walk()) {
                        variables.define(id, code, 0);
                    }
                } else if let Some(id) = p
                    .child_by_field_name("name")
                    .or_else(|| p.child_by_field_name("pattern"))
                    .or_else(|| p.child_by_field_name("declarator"))
                    .or_else(|| {
                        p.named_child(0)
                            .filter(|n| p.kind() == "typed_parameter" && n.kind() == "identifier")
                    })
                {
                    variables.define(id, code, 0);
                }
            }
        }
        variables
    }

    fn define(&mut self, n: Node, code: &'a str, index: usize) {
        if n.kind() == "identifier" {
            self.tracked
                .entry(&code[n.byte_range()])
                .and_modify(|u| u.ambiguous = true)
                .or_insert(Uses {
                    first: index,
                    last: index,
                    ..Uses::default()
                });
        }
    }

    pub fn observe(&mut self, n: Node, code: &'a str, index: usize, python: bool) {
        if n.kind() != "identifier" {
            return;
        }
        let Some(p) = n.parent() else { return };
        let name = &code[n.byte_range()];
        let kind = p.kind();
        if matches!(
            kind,
            "field_access"
                | "member_access_expression"
                | "attribute"
                | "selector_expression"
                | "member_expression"
                | "method_invocation"
                | "keyword_argument"
        ) && (field(n, "field")
            || field(n, "attribute")
            || field(n, "property")
            || field(n, "name"))
        {
            return;
        }
        let declaration = match kind {
            "variable_declarator" | "var_spec" | "const_spec" => field(n, "name"),
            "let_declaration" => field(n, "pattern"),
            "init_declarator" | "declaration" => field(n, "declarator"),
            "expression_list" => {
                p.parent()
                    .is_some_and(|s| s.kind() == "short_var_declaration")
                    && field(p, "left")
            }
            _ => false,
        };
        let go_assignment = kind == "expression_list"
            && field(p, "left")
            && p.parent()
                .is_some_and(|s| s.kind() == "assignment_statement");
        let assignment = go_assignment
            || matches!(
                kind,
                "assignment"
                    | "assignment_expression"
                    | "augmented_assignment"
                    | "augmented_assignment_expression"
                    | "compound_assignment_expr"
            ) && field(n, "left");
        while self
            .targets
            .last()
            .is_some_and(|(end, _)| *end <= n.start_byte())
        {
            self.targets.pop();
        }
        let statement = if kind == "expression_list" {
            p.parent().unwrap_or(p)
        } else {
            p
        };
        if (declaration || assignment) && (kind != "expression_list" || p.named_child_count() == 1)
        {
            self.targets.push((statement.end_byte(), name));
        }
        if declaration
            || (assignment && python && kind == "assignment" && !self.tracked.contains_key(name))
        {
            self.define(n, code, index);
            return;
        }
        let Some(u) = self.tracked.get_mut(name) else {
            return;
        };
        let update = matches!(
            kind,
            "update_expression"
                | "postfix_unary_expression"
                | "prefix_unary_expression"
                | "inc_statement"
                | "dec_statement"
        ) && p
            .children(&mut p.walk())
            .any(|child| matches!(child.kind(), "++" | "--"));
        if assignment || update {
            u.writes += 1;
        }
        if !assignment
            || !statement
                .children(&mut statement.walk())
                .any(|child| child.kind() == "=")
        {
            u.reads += 1;
            if let Some(&(_, target)) = self.targets.last()
                && target != name
            {
                self.edges.insert((name, target));
            }
        }
        u.gap = u.gap.max(index - u.last);
        u.last = index;
    }

    pub fn finish(self, m: &mut Experimental) {
        let tracked = |name: &str| self.tracked.get(name).is_some_and(|u| !u.ambiguous);
        m.local_dependency_edges = self
            .edges
            .iter()
            .filter(|(source, target)| tracked(source) && tracked(target))
            .count();
        let mut events = vec![];
        for u in self.tracked.into_values().filter(|u| !u.ambiguous) {
            m.tracked_variables += 1;
            m.local_reads += u.reads;
            m.local_reassignments += u.writes;
            m.max_variable_span_tokens = m.max_variable_span_tokens.max(u.gap);
            m.max_variable_lifetime_tokens = m.max_variable_lifetime_tokens.max(u.last - u.first);
            if u.last > u.first {
                events.push((u.first, 1i64));
                events.push((u.last + 1, -1));
            }
        }
        events.sort_unstable();
        let mut live = 0;
        for (_, delta) in events {
            live += delta;
            m.max_live_variables = m.max_live_variables.max(live as usize);
        }
    }
}

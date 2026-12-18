use std::collections::{BTreeMap, BTreeSet};

use big_code_analysis::tree_sitter::Node;
use petgraph::unionfind::UnionFind;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Cohesion {
    pub name: String,
    pub line: usize,
    pub methods: usize,
    pub receiver_members: usize,
    pub connected_groups: usize,
    pub groups_using_receiver: usize,
    pub large_disconnected: bool,
    pub shared_member_pairs: usize,
    pub total_pairs: usize,
}

fn direct_methods(container: Node) -> Vec<Node> {
    let Some(body) = container.child_by_field_name("body") else {
        return vec![];
    };
    body.named_children(&mut body.walk())
        .filter_map(|node| {
            let method = if node.kind() == "decorated_definition" {
                node.child_by_field_name("definition")?
            } else {
                node
            };
            matches!(
                method.kind(),
                "method_definition"
                    | "method_declaration"
                    | "function_definition"
                    | "function_item"
            )
            .then_some(method)
        })
        .collect()
}

fn accesses<'a>(method: Node, code: &'a str) -> BTreeSet<&'a str> {
    let mut keys = BTreeSet::new();
    let mut stack = vec![method];
    while let Some(node) = stack.pop() {
        if node != method && is_container(node) {
            continue;
        }
        if matches!(
            node.kind(),
            "field_expression"
                | "attribute"
                | "field_access"
                | "member_expression"
                | "method_invocation"
        ) {
            let name = &code[node.byte_range()];
            if let Some(tail) = name
                .strip_prefix("self.")
                .or_else(|| name.strip_prefix("this."))
            {
                let key = tail
                    .split(['.', '(', '['])
                    .next()
                    .unwrap_or_default()
                    .trim();
                if !key.is_empty() {
                    keys.insert(key);
                }
            }
        }
        for child in node.named_children(&mut node.walk()) {
            stack.push(child);
        }
    }
    keys
}

fn is_container(n: Node) -> bool {
    matches!(
        n.kind(),
        "class_declaration" | "class_definition" | "impl_item" | "class"
    )
}

pub fn measure(container: Node, code: &str) -> Option<Cohesion> {
    if !is_container(container) {
        return None;
    }
    let methods = direct_methods(container);
    let count = methods.len();
    if count < 2 {
        return None;
    }
    let owners: BTreeMap<_, _> = methods
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            m.child_by_field_name("name")
                .map(|name| (&code[name.byte_range()], i))
        })
        .collect();
    let mut groups = UnionFind::<usize>::new(count);
    let mut seen = BTreeSet::new();
    let mut pairs = 0;
    let mut previous: Vec<BTreeSet<&str>> = Vec::new();
    for (i, method) in methods.iter().enumerate() {
        let keys = accesses(*method, code);
        for key in &keys {
            seen.insert(*key);
            if let Some(&j) = owners.get(key) {
                groups.union(i, j);
            }
        }
        for (j, other) in previous.iter().enumerate() {
            if !keys.is_disjoint(other) {
                pairs += 1;
                groups.union(i, j);
            }
        }
        previous.push(keys);
    }
    let labels = groups.into_labeling();
    let connected_groups = labels.iter().collect::<BTreeSet<_>>().len();
    let groups_using_receiver = labels
        .iter()
        .zip(&previous)
        .filter_map(|(label, keys)| (!keys.is_empty()).then_some(label))
        .collect::<BTreeSet<_>>()
        .len();
    let name = container
        .child_by_field_name("name")
        .or_else(|| container.child_by_field_name("type"))
        .map_or("<anonymous>", |n| &code[n.byte_range()]);
    Some(Cohesion {
        name: name.into(),
        line: container.start_position().row + 1,
        methods: count,
        receiver_members: seen.len(),
        connected_groups,
        groups_using_receiver,
        large_disconnected: count >= 10 && groups_using_receiver >= 2,
        shared_member_pairs: pairs,
        total_pairs: count * (count - 1) / 2,
    })
}

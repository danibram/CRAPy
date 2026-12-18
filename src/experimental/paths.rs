use crate::{
    engine::Index,
    syntax::{comment, logical},
};
use big_code_analysis::tree_sitter::Node;

type Count = Result<u64, &'static str>;
const MAX_EXACT: u64 = (1 << 53) - 1;

fn bounded(value: Option<u64>) -> Count {
    value.filter(|x| *x <= MAX_EXACT).ok_or("overflow")
}

fn product(values: &[u64]) -> Count {
    values
        .iter()
        .try_fold(1u64, |acc, &x| bounded(acc.checked_mul(x)))
}

fn branches(values: &[u64]) -> Count {
    values
        .iter()
        .try_fold(2u64, |acc, &x| bounded(acc.checked_add(x - 1)))
}

fn combine(n: Node, children: &[u64]) -> Count {
    match n.kind() {
        "switch_statement"
        | "switch_expression"
        | "match_expression"
        | "match_statement"
        | "expression_switch_statement"
        | "type_switch_statement"
        | "select_statement"
        | "try_statement"
        | "try_expression"
        | "try_with_resources_statement"
        | "goto_statement"
        | "list_comprehension"
        | "set_comprehension"
        | "dictionary_comprehension"
        | "generator_expression"
        | "for_in_clause"
        | "yield_expression"
        | "yield_statement"
        | "optional_chain"
        | "conditional_access_expression"
        | "try_operator"
        | "??"
        | "??=" => Err("unsupported"),
        "if_statement"
        | "if_expression"
        | "elif_clause"
        | "conditional_expression"
        | "ternary_expression" => {
            // Sum arm counts and add the extra routes through the condition.
            branches(children)
        }
        "while_statement"
        | "while_expression"
        | "for_statement"
        | "for_in_statement"
        | "for_expression"
        | "for_range_loop"
        | "enhanced_for_statement"
        | "do_statement"
        | "loop_expression"
        | "foreach_statement"
        | "for_each_statement" => bounded(product(children)?.checked_add(1)),
        _ if logical(n) => branches(children),
        _ => product(children),
    }
}

pub(super) fn count(body: Node, root: Node, nodes: &Index) -> Count {
    let mut pending = vec![(body, None)];
    let mut values = Vec::new();
    while let Some((n, base)) = pending.pop() {
        if let Some(start) = base {
            let paths = combine(n, &values[start..])?;
            values.truncate(start);
            values.push(paths);
        } else if comment(n) || (n != root && nodes.boundaries.contains(&n.id())) {
            continue;
        } else if n.child_count() == 0 {
            if matches!(n.kind(), "??" | "??=" | "optional_chain") {
                return Err("unsupported");
            }
        } else {
            pending.push((n, Some(values.len())));
            for i in (0..n.child_count()).rev() {
                pending.push((n.child(i as u32).unwrap(), None));
            }
        }
    }
    Ok(values.pop().unwrap_or(1))
}

//! Purpose: Recover less-than comparisons that the grammar reads as negative type arguments.
//! Invariants: Only the unary sign changes. The retry must compare against a number before a comma.
//! Verify: cargo test --locked --test parse_typescript_2

use super::{Change, Fill, Node};

pub(super) fn collect(root: Node, code: &str, changes: &mut Vec<(usize, Change)>) {
    for (pos, _) in code.match_indices('-') {
        if code[..pos].trim_end().ends_with('<')
            && let Some(sign) = root.descendant_for_byte_range(pos, pos + 1)
            && let Some(args) = negative_argument(sign)
            && (rejected(args) || spaced_comparisons(args))
        {
            changes.push((pos, Change::Fill(Fill::NegativeComparison, 1)));
        }
    }
}

fn negative_argument(sign: Node) -> Option<Node> {
    let literal = sign.parent()?.parent()?;
    if sign.kind() == "-"
        && literal.kind() == "literal_type"
        && literal.next_sibling()?.kind() == ","
    {
        literal.parent()
    } else {
        None
    }
}

fn rejected(args: Node) -> bool {
    if args.has_error() {
        return true;
    }
    let Some(parent) = args.parent() else {
        return false;
    };
    match parent.kind() {
        "instantiation_expression" => parent.next_sibling().as_ref().is_some_and(Node::is_error),
        "generic_type" => parent.parent().as_ref().is_some_and(Node::is_error),
        _ => false,
    }
}

// In an argument list, `c < -1, d > (1)` can parse cleanly as a single generic call.
// Require spaces around both operators to distinguish it from `c<-1, D>(1)`.
fn spaced_comparisons(args: Node) -> bool {
    let Some(call) = args.parent() else {
        return false;
    };
    if call.kind() != "call_expression"
        || call.parent().as_ref().map(Node::kind) != Some("arguments")
        || args.child_count() != 5
    {
        return false;
    }
    let Some(right) = call.child_by_field_name("arguments") else {
        return false;
    };
    right.named_child_count() == 1
        && right.named_child(0).as_ref().map(Node::kind) == Some("number")
        && args.child(3).as_ref().map(Node::kind) == Some("type_identifier")
        && spaced_operators(args)
}

fn spaced_operators(args: Node) -> bool {
    let (Some(left), Some(right)) = (args.prev_sibling(), args.next_sibling()) else {
        return false;
    };
    let (Some(first), Some(second)) = (args.child(1), args.child(3)) else {
        return false;
    };
    left.end_byte() < args.start_byte()
        && first.start_byte() > args.start_byte() + 1
        && second.end_byte() + 1 < args.end_byte()
        && right.start_byte() > args.end_byte()
}

pub(super) fn valid(sign: Node) -> bool {
    let Some(unary) = sign.parent() else {
        return false;
    };
    if sign.kind() != "~" || unary.kind() != "unary_expression" {
        return false;
    }
    unary
        .child_by_field_name("argument")
        .as_ref()
        .map(Node::kind)
        == Some("number")
        && unary.prev_sibling().as_ref().map(Node::kind) == Some("<")
        && unary.parent().as_ref().map(Node::kind) == Some("binary_expression")
        && followed_by_comma(unary)
}

// The comma can belong to the enclosing object, array or argument list.
fn followed_by_comma(mut node: Node) -> bool {
    loop {
        if let Some(next) = node.next_sibling() {
            return next.kind() == ",";
        }
        let Some(parent) = node.parent() else {
            return false;
        };
        node = parent;
    }
}

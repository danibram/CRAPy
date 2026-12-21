use big_code_analysis::tree_sitter::Node;

mod keys;

use keys::static_key;

pub(super) fn target_for_function<'a>(
    owner: Node<'a>,
    child: Option<Node<'a>>,
    function: Node<'a>,
    code: &str,
) -> Option<Node<'a>> {
    let target = binding_target(owner)?;
    if Some(target) == child {
        return None;
    }
    let initializer = owner
        .child_by_field_name("value")
        .or_else(|| owner.child_by_field_name("right"));
    if initializer.is_some() && initializer == child && is_pattern(target) {
        return project(target, initializer?, function, code).unwrap_or(Some(target));
    }
    Some(target)
}

fn binding_target(node: Node) -> Option<Node> {
    let field = match node.kind() {
        "variable_declarator" | "public_field_definition" => "name",
        "pair" | "pair_pattern" => "key",
        "assignment_expression"
        | "augmented_assignment_expression"
        | "assignment_pattern"
        | "object_assignment_pattern" => "left",
        "field_definition" => "property",
        "required_parameter" | "optional_parameter" => {
            return node
                .child_by_field_name("pattern")
                .or_else(|| node.child_by_field_name("name"));
        }
        _ => return None,
    };
    node.child_by_field_name(field)
}

fn is_pattern(node: Node) -> bool {
    matches!(node.kind(), "object_pattern" | "array_pattern")
}

enum PathStep {
    Property(Vec<u16>),
    Slot(usize),
}

fn project<'a>(
    mut pattern: Node<'a>,
    mut value: Node<'a>,
    function: Node<'a>,
    code: &str,
) -> Result<Option<Node<'a>>, ()> {
    let mut path = Vec::new();
    let mut node = function;
    while node != value {
        path.push(node);
        node = node.parent().ok_or(())?;
    }
    loop {
        while matches!(
            pattern.kind(),
            "assignment_pattern" | "object_assignment_pattern"
        ) {
            pattern = pattern.child_by_field_name("left").ok_or(())?;
        }
        if !is_pattern(pattern) {
            return Ok(Some(pattern));
        }
        let child = path.pop().ok_or(())?;
        if let Some(expression) = wrapped_expression(value) {
            if expression != child {
                return Err(());
            }
            value = child;
            continue;
        }
        let step = match value.kind() {
            "object" => PathStep::Property(static_key(child, code).ok_or(())?),
            "array" => {
                let (slot, _) = array_elements(value)
                    .take_while(|(_, element)| element.kind() != "spread_element")
                    .find(|(_, element)| *element == child)
                    .ok_or(())?;
                PathStep::Slot(slot)
            }
            _ => return Err(()),
        };
        let binding = match (pattern.kind(), step) {
            ("object_pattern", PathStep::Property(key)) => property_binding(pattern, &key, code)?,
            ("object_pattern", PathStep::Slot(slot)) => {
                let key: Vec<_> = slot.to_string().encode_utf16().collect();
                property_binding(pattern, &key, code)?
            }
            ("array_pattern", PathStep::Slot(slot)) => slot_binding(pattern, slot)?,
            _ => return Err(()),
        };
        let Some(binding) = binding else {
            return Ok(None);
        };
        pattern = binding;
        value = child;
        if child.kind() == "pair" {
            value = path.pop().ok_or(())?;
            if child.child_by_field_name("value") != Some(value) {
                return Err(());
            }
        }
    }
}

fn wrapped_expression(node: Node<'_>) -> Option<Node<'_>> {
    let index = match node.kind() {
        "parenthesized_expression"
        | "as_expression"
        | "satisfies_expression"
        | "non_null_expression" => 0,
        "type_assertion" => 1,
        _ => return None,
    };
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .nth(index)
}

fn property_binding<'a>(
    pattern: Node<'a>,
    key: &[u16],
    code: &str,
) -> Result<Option<Node<'a>>, ()> {
    let mut cursor = pattern.walk();
    let mut binding = None;
    let mut has_rest = false;
    for member in pattern
        .named_children(&mut cursor)
        .filter(|child| !child.is_extra())
    {
        if member.kind() == "rest_pattern" {
            has_rest = true;
            continue;
        }
        if static_key(member, code).ok_or(())? != key {
            continue;
        }
        if binding.is_some() {
            return Err(());
        }
        binding = Some(match member.kind() {
            "pair_pattern" => member.child_by_field_name("value").ok_or(())?,
            _ => member,
        });
    }
    if binding.is_none() && has_rest {
        return Err(());
    }
    Ok(binding)
}

fn slot_binding(pattern: Node<'_>, slot: usize) -> Result<Option<Node<'_>>, ()> {
    for (index, binding) in array_elements(pattern).take_while(|(index, _)| *index <= slot) {
        if binding.kind() == "rest_pattern" {
            return Err(());
        }
        if index == slot {
            return Ok(Some(binding));
        }
    }
    Ok(None)
}

fn array_elements(array: Node<'_>) -> impl Iterator<Item = (usize, Node<'_>)> {
    let mut slot = 0;
    (0..array.child_count())
        .filter_map(move |index| array.child(index as u32))
        .filter_map(move |child| {
            if child.kind() == "," {
                slot += 1;
            }
            (child.is_named() && !child.is_extra()).then_some((slot, child))
        })
}

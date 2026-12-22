//! Purpose: Resolve JavaScript binding targets for functions in initializers.
//! Invariants: Each pattern indexes its keys once. Uncertain projections keep the whole target.
//! Verify: cargo test --locked --test compare

use big_code_analysis::tree_sitter::Node;
use std::collections::{HashMap, hash_map::Entry};
use std::fmt::Write;

mod keys;

use keys::static_key;

fn bare_method_key(text: &str) -> bool {
    for (i, c) in text.char_indices() {
        if c.is_alphabetic() || matches!(c, '_' | '$') || i > 0 && c.is_ascii_digit() {
            continue;
        }
        return false;
    }
    !text.is_empty()
}

pub(super) fn method_name(method: Node, code: &str) -> Option<String> {
    let key = static_key(method, code)?;
    let mut name = String::new();
    for token in method.children(&mut method.walk()) {
        if matches!(token.kind(), "static" | "get" | "set") {
            name.push_str(token.kind());
            name.push(' ');
        }
    }
    // Quotes keep empty keys, private names and computed expressions distinct.
    if let Ok(text) = String::from_utf16(&key) {
        if bare_method_key(&text) {
            name.push_str(&text);
        } else {
            write!(name, "{text:?}").unwrap();
        }
    } else {
        name.push('"');
        for unit in key {
            write!(name, "\\u{unit:04x}").unwrap();
        }
        name.push('"');
    }
    Some(name)
}

#[derive(Default)]
pub(super) struct Properties<'a> {
    keys: HashMap<usize, Option<blake3::Hash>>,
    patterns: HashMap<usize, Result<ObjectPattern<'a>, ()>>,
}

fn key_digest(units: impl IntoIterator<Item = u16>) -> blake3::Hash {
    let bytes: Vec<_> = units.into_iter().flat_map(u16::to_le_bytes).collect();
    blake3::hash(&bytes)
}

impl<'a> Properties<'a> {
    pub(super) fn key(&mut self, member: Node, code: &str) -> Option<blake3::Hash> {
        match self.keys.entry(member.id()) {
            Entry::Occupied(entry) => *entry.get(),
            Entry::Vacant(entry) => *entry.insert(static_key(member, code).map(key_digest)),
        }
    }
}

pub(super) fn target_for_function<'a>(
    properties: &mut Properties<'a>,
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
        return project(properties, target, initializer?, function, code).unwrap_or(Some(target));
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
    Property(blake3::Hash),
    Slot(usize),
}

fn project<'a>(
    properties: &mut Properties<'a>,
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
            "object" => PathStep::Property(properties.key(child, code).ok_or(())?),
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
            ("object_pattern", PathStep::Property(key)) => {
                property_binding(properties, pattern, key, code)?
            }
            ("object_pattern", PathStep::Slot(slot)) => {
                let key = key_digest(slot.to_string().encode_utf16());
                property_binding(properties, pattern, key, code)?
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

#[derive(Default)]
struct ObjectPattern<'a> {
    bindings: HashMap<blake3::Hash, Option<Node<'a>>>,
    has_rest: bool,
}

fn property_binding<'a>(
    properties: &mut Properties<'a>,
    pattern: Node<'a>,
    key: blake3::Hash,
    code: &str,
) -> Result<Option<Node<'a>>, ()> {
    let entry = match properties.patterns.entry(pattern.id()) {
        Entry::Occupied(entry) => return lookup(entry.get(), key),
        Entry::Vacant(entry) => entry,
    };
    let mut cursor = pattern.walk();
    let mut result = ObjectPattern::default();
    for member in pattern
        .named_children(&mut cursor)
        .filter(|child| !child.is_extra())
    {
        if result.add(member, code).is_err() {
            entry.insert(Err(()));
            return Err(());
        }
    }
    lookup(entry.insert(Ok(result)), key)
}

impl<'a> ObjectPattern<'a> {
    fn add(&mut self, member: Node<'a>, code: &str) -> Result<(), ()> {
        if member.kind() == "rest_pattern" {
            self.has_rest = true;
            return Ok(());
        }
        let key = key_digest(static_key(member, code).ok_or(())?);
        let binding = match member.kind() {
            "pair_pattern" => member.child_by_field_name("value").ok_or(())?,
            _ => member,
        };
        // A duplicate makes only that key ambiguous.
        match self.bindings.entry(key) {
            Entry::Vacant(entry) => {
                entry.insert(Some(binding));
            }
            Entry::Occupied(mut entry) => {
                entry.insert(None);
            }
        }
        Ok(())
    }
}

fn lookup<'a>(
    pattern: &Result<ObjectPattern<'a>, ()>,
    key: blake3::Hash,
) -> Result<Option<Node<'a>>, ()> {
    let Ok(pattern) = pattern else {
        return Err(());
    };
    match pattern.bindings.get(&key) {
        Some(Some(binding)) => Ok(Some(*binding)),
        None if !pattern.has_rest => Ok(None),
        _ => Err(()),
    }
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

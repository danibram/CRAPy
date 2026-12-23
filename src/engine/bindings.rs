//! Purpose: Resolve JavaScript binding targets for functions in initializers.
//! Invariants: Each pattern indexes its keys once. Uncertain projections keep the whole target.
//! Verify: cargo test --locked --test compare

use big_code_analysis::tree_sitter::Node;
use std::collections::{HashMap, HashSet, hash_map::Entry};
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

pub(super) fn method_kind(method: Node) -> String {
    let mut modifiers = Vec::new();
    for token in method.children(&mut method.walk()) {
        if matches!(token.kind(), "static" | "get" | "set") {
            modifiers.push(token.kind());
        }
    }
    modifiers.join(" ")
}

pub(super) fn method_name(method: Node, code: &str) -> Option<String> {
    let key = static_key(method, code)?;
    let mut name = String::new();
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
    keys: HashMap<usize, Option<MemberKey>>,
    patterns: HashMap<usize, Result<ObjectPattern<'a>, ()>>,
    array_slots: HashMap<usize, HashMap<usize, usize>>,
    array_patterns: HashMap<usize, ArrayPattern<'a>>,
    indexed_objects: HashSet<usize>,
    duplicates: HashSet<usize>,
}

#[derive(Clone, Copy)]
pub(super) enum MemberKey {
    Property(blake3::Hash),
    Prototype,
}

fn resolve_member_key(member: Node, code: &str) -> Option<MemberKey> {
    let units = static_key(member, code)?;
    if member.kind() == "pair"
        && units.iter().copied().eq("__proto__".encode_utf16())
        && member.child_by_field_name("key")?.kind() != "computed_property_name"
    {
        return Some(MemberKey::Prototype);
    }
    Some(MemberKey::Property(key_digest(units)))
}

fn key_digest(units: impl IntoIterator<Item = u16>) -> blake3::Hash {
    let bytes: Vec<_> = units.into_iter().flat_map(u16::to_le_bytes).collect();
    blake3::hash(&bytes)
}

impl<'a> Properties<'a> {
    pub(super) fn member_key(&mut self, member: Node, code: &str) -> Option<MemberKey> {
        match self.keys.entry(member.id()) {
            Entry::Occupied(entry) => *entry.get(),
            Entry::Vacant(entry) => *entry.insert(resolve_member_key(member, code)),
        }
    }

    fn key(&mut self, member: Node, code: &str) -> Option<blake3::Hash> {
        match self.member_key(member, code)? {
            MemberKey::Property(key) => Some(key),
            MemberKey::Prototype => None,
        }
    }

    fn array_slot(&mut self, array: Node, child: Node) -> Result<usize, ()> {
        let slots = match self.array_slots.entry(array.id()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let mut slots = HashMap::new();
                for (slot, element) in array_elements(array) {
                    if element.kind() == "spread_element" {
                        break;
                    }
                    slots.insert(element.id(), slot);
                }
                entry.insert(slots)
            }
        };
        slots.get(&child.id()).copied().ok_or(())
    }

    pub(super) fn index_object(&mut self, object: Node, code: &str) {
        if object.named_child_count() < 2 || !self.indexed_objects.insert(object.id()) {
            return;
        }
        let mut seen = HashMap::new();
        for member in object.named_children(&mut object.walk()) {
            let Some(key) = self.key(member, code) else {
                continue;
            };
            let slots = seen.entry(key).or_insert([None, None]);
            for &slot in property_slots(member) {
                if let Some(previous) = slots[slot].replace(member.id()) {
                    self.duplicates.extend([previous, member.id()]);
                }
            }
        }
    }

    pub(super) fn has_duplicate_owner(&self, node: Node) -> bool {
        if self.duplicates.is_empty() {
            return false;
        }
        let mut ancestor = Some(node);
        while let Some(member) = ancestor {
            if self.duplicates.contains(&member.id()) {
                return true;
            }
            ancestor = member.parent();
        }
        false
    }
}

// A getter and setter can coexist. A data property replaces both.
fn property_slots(member: Node) -> &'static [usize] {
    const GET: usize = 0;
    const SET: usize = 1;
    if member.kind() == "method_definition" {
        for token in member.children(&mut member.walk()) {
            match token.kind() {
                "get" => return &[GET],
                "set" => return &[SET],
                _ => {}
            }
        }
    }
    &[GET, SET]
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
            "array" if needs_array_index(value) => {
                PathStep::Slot(properties.array_slot(value, child)?)
            }
            "array" => {
                let (slot, _) = array_elements(value)
                    .take_while(|(_, element)| element.kind() != "spread_element")
                    .find(|(_, element)| *element == child)
                    .ok_or(())?;
                PathStep::Slot(slot)
            }
            _ => return Err(()),
        };
        let binding = pattern_binding(properties, pattern, step, code)?;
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

fn pattern_binding<'a>(
    properties: &mut Properties<'a>,
    pattern: Node<'a>,
    step: PathStep,
    code: &str,
) -> Result<Option<Node<'a>>, ()> {
    match (pattern.kind(), step) {
        ("object_pattern", PathStep::Property(key)) => {
            property_binding(properties, pattern, key, code)
        }
        ("object_pattern", PathStep::Slot(slot)) => {
            let key = key_digest(slot.to_string().encode_utf16());
            property_binding(properties, pattern, key, code)
        }
        ("array_pattern", PathStep::Slot(slot)) if needs_array_index(pattern) => {
            indexed_slot_binding(properties, pattern, slot)
        }
        ("array_pattern", PathStep::Slot(slot)) => slot_binding(pattern, slot),
        _ => Err(()),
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

fn indexed_slot_binding<'a>(
    properties: &mut Properties<'a>,
    pattern: Node<'a>,
    slot: usize,
) -> Result<Option<Node<'a>>, ()> {
    let pattern = match properties.array_patterns.entry(pattern.id()) {
        Entry::Occupied(entry) => entry.into_mut(),
        Entry::Vacant(entry) => entry.insert(ArrayPattern::new(pattern)),
    };
    if let Some(start) = pattern.rest
        && slot >= start
    {
        return Err(());
    }
    Ok(pattern.bindings.get(&slot).copied())
}

#[derive(Default)]
struct ArrayPattern<'a> {
    bindings: HashMap<usize, Node<'a>>,
    rest: Option<usize>,
}

impl<'a> ArrayPattern<'a> {
    fn new(pattern: Node<'a>) -> Self {
        let mut result = Self::default();
        for (slot, binding) in array_elements(pattern) {
            if binding.kind() == "rest_pattern" {
                result.rest = Some(slot);
                break;
            }
            result.bindings.insert(slot, binding);
        }
        result
    }
}

// A single element between brackets needs no lookup table.
fn needs_array_index(array: Node) -> bool {
    array.child_count() > 3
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

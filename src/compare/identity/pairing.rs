//! Purpose: Pair declarations from outer scopes inward so each method owns its callbacks.
//! Invariants: Exact kinds pair first. Both sides use the base method index for its children.
//! Verify: cargo test --locked --test compare

use super::{Entry, HashMap, Scope, ScopePart, candidates::Names, enclosing_method, split_kind};
use std::hash::Hash;

#[derive(Default)]
struct Level {
    old: Vec<usize>,
    new: Vec<usize>,
}

type MethodKey<'a> = (&'a str, &'a [ScopePart], &'a str);

pub(super) struct Side<'a> {
    pub(super) entries: Vec<Entry<'a>>,
    pub(super) pairs: Vec<Option<usize>>,
    pub(super) names: Names<'a>,
    methods: HashMap<MethodKey<'a>, usize>,
}

impl<'a> Side<'a> {
    fn new(entries: Vec<Entry<'a>>) -> Self {
        Self {
            pairs: vec![None; entries.len()],
            names: Names::new(&entries),
            methods: HashMap::new(),
            entries,
        }
    }

    fn resolve(&mut self, indices: &[usize]) {
        for &i in indices {
            let entry = &mut self.entries[i];
            let location = &mut entry.location;
            let parts = location.scope.parts;
            let mut prefix = parts;
            while let Some((end, name)) = enclosing_method(prefix) {
                // Only a paired method can carry its nested functions across a change of kind.
                let key = (location.path, &parts[..end], name);
                if let Some(&method) = self.methods.get(&key) {
                    location.scope = Scope {
                        method: Some(method),
                        parts: &parts[end + 1..],
                    };
                    break;
                }
                entry.known_owner = false;
                prefix = &parts[..end - 1];
            }
        }
    }

    fn record(&mut self, i: usize, j: usize, method: usize) {
        self.pairs[i] = Some(j);
        let location = self.entries[i].location;
        let function = location.function;
        let parts = function.scope_evidence.parts.as_slice();
        if split_kind(parts).1.is_some() {
            self.methods
                .insert((location.path, parts, &function.name), method);
        }
    }

    fn unique<K: Eq + Hash>(
        &self,
        indices: &[usize],
        key: &impl Fn(&Entry<'a>) -> Option<K>,
    ) -> HashMap<K, Option<usize>> {
        let mut groups = HashMap::new();
        for &i in indices {
            if self.pairs[i].is_none()
                && let Some(key) = key(&self.entries[i])
            {
                groups
                    .entry(key)
                    .and_modify(|index| *index = None)
                    .or_insert(Some(i));
            }
        }
        groups
    }

    fn index_remaining(&mut self, indices: &[usize]) {
        for &i in indices {
            if self.pairs[i].is_none() {
                self.names.insert(i, &self.entries[i]);
            }
        }
    }
}

fn pair_unique<'a, K: Eq + Hash>(
    old: &mut Side<'a>,
    new: &mut Side<'a>,
    level: &Level,
    key: impl Fn(&Entry<'a>) -> Option<K>,
    eligible: impl Fn(&Side<'a>, usize, &Side<'a>, usize) -> bool,
) {
    let candidates = new.unique(&level.new, &key);
    for (key, index) in old.unique(&level.old, &key) {
        if let Some(i) = index
            && let Some(&Some(j)) = candidates.get(&key)
            && eligible(old, i, new, j)
        {
            old.record(i, j, i);
            new.record(j, i, i);
        }
    }
}

fn can_pair_names<'a>(old: &Side<'a>, i: usize, new: &Side<'a>, j: usize) -> bool {
    let entry = &old.entries[i];
    let Some(key) = entry.name_key() else {
        return false;
    };
    entry.known_owner
        && new.entries[j].known_owner
        && !old.names.has_unknown(key)
        && !new.names.has_unknown(key)
}

fn can_pair_declarations<'a>(old: &Side<'a>, i: usize, new: &Side<'a>, j: usize) -> bool {
    // Competing local declarations still make an edit ambiguous.
    !new.names.has_competitor(&old.entries[i], j) && !old.names.has_competitor(&new.entries[j], i)
}

fn levels(old: &[Entry<'_>], new: &[Entry<'_>]) -> Vec<Level> {
    let mut levels = Vec::new();
    for (entries, base) in [(old, true), (new, false)] {
        for (i, entry) in entries.iter().enumerate() {
            let depth = split_kind(entry.location.scope.parts).0.len();
            if depth >= levels.len() {
                levels.resize_with(depth + 1, Level::default);
            }
            let level = &mut levels[depth];
            if base {
                level.old.push(i);
            } else {
                level.new.push(i);
            }
        }
    }
    levels
}

pub(super) fn pair<'a>(old: Vec<Entry<'a>>, new: Vec<Entry<'a>>) -> (Side<'a>, Side<'a>) {
    let mut old = Side::new(old);
    let mut new = Side::new(new);
    for level in levels(&old.entries, &new.entries) {
        old.resolve(&level.old);
        new.resolve(&level.new);
        for exact in [true, false] {
            pair_unique(
                &mut old,
                &mut new,
                &level,
                |entry| entry.scoped_name_key(exact),
                can_pair_names,
            );
        }
        old.index_remaining(&level.old);
        new.index_remaining(&level.new);
        // A changed owner kind prevents the usual intact declaration lookup
        // unless both declarations use the scope of the paired method.
        pair_unique(
            &mut old,
            &mut new,
            &level,
            Entry::declaration_key,
            can_pair_declarations,
        );
    }
    (old, new)
}

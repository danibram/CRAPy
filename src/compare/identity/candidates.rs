//! Purpose: Share name groups and select unresolved functions before expanding their candidates.
//! Invariants: A mapped survivor must be unresolved on both sides and share its name and scope.
//! Verify: cargo test --locked --test compare

use super::{ComparisonSide, Entry, FunctionLocation, FunctionMatch, HashMap, Scope, groups};
use crate::compare::report::{Positions, Selection};

type Key<'a> = (&'a str, &'a str, &'a str);
type Groups<'a> = HashMap<Key<'a>, Vec<usize>>;

#[derive(Default)]
pub(super) struct Names<'a> {
    all: Groups<'a>,
    unknown: Groups<'a>,
    scoped: HashMap<(Key<'a>, Scope<'a>), Vec<usize>>,
}

impl<'a> Names<'a> {
    pub(super) fn new(entries: &[Entry<'a>]) -> Self {
        let mut names = Self::default();
        for (i, entry) in entries.iter().enumerate() {
            if let Some(key) = entry.name_key() {
                names.all.entry(key).or_default().push(i);
                if entry.name_scope().is_none() {
                    names.unknown.entry(key).or_default().push(i);
                }
            }
        }
        names
    }

    pub(super) fn has_unknown(&self, name: Key<'a>) -> bool {
        self.unknown.contains_key(&name)
    }

    pub(super) fn insert(&mut self, index: usize, entry: &Entry<'a>) {
        if let (Some(key), Some(scope)) = (entry.name_key(), entry.name_scope()) {
            self.scoped.entry((key, scope)).or_default().push(index);
        }
    }

    pub(super) fn has_competitor(&self, entry: &Entry<'a>, peer: usize) -> bool {
        self.matches(entry.name_key(), entry.name_scope())
            .any(|i| i != peer)
    }

    fn matches(
        &self,
        key: Option<Key<'a>>,
        scope: Option<Scope<'a>>,
    ) -> impl Iterator<Item = usize> + '_ {
        let (group, unknown) = match (key, scope) {
            (Some(key), Some(scope)) => (self.scoped.get(&(key, scope)), self.unknown.get(&key)),
            (Some(key), None) => (self.all.get(&key), None),
            _ => (None, None),
        };
        group.into_iter().chain(unknown).flatten().copied()
    }
}

pub(super) fn select<'s, 'a>(
    entries: &'s [Entry<'a>],
    opposite: &[Entry<'a>],
    paired: &[bool],
    side: ComparisonSide,
    selection: Option<&Selection<'a, '_>>,
) -> super::Unresolved<'s, 'a> {
    let Some(selection) = selection else {
        return super::Unresolved {
            entries,
            untouched: vec![None; entries.len()],
        };
    };
    let mut positions = Positions::new();
    for (entry, &paired) in opposite.iter().zip(paired) {
        let location = entry.location;
        if !paired && let Some((column, _)) = location.function.span_columns {
            let key = (
                location.path,
                entry.language,
                location.function.line,
                column,
            );
            positions.entry(key).or_default().push(location);
        }
    }
    let mut untouched = Vec::with_capacity(entries.len());
    for entry in entries {
        untouched.push(selection.untouched_line(side, entry.location, entry.language, &positions));
    }
    super::Unresolved { entries, untouched }
}

// If the base function needs no result, only candidate functions that need a
// result can use this link. Keep both directions in source order.
pub(super) struct Links<'s, 'a> {
    entries: &'s [Entry<'a>],
    paired: &'s [bool],
    names: Names<'a>,
    fingerprints: Groups<'a>,
    moves: Groups<'a>,
    limit: Option<usize>,
    cache: HashMap<Query<'a>, Candidates<'a>>,
}

#[derive(Hash, PartialEq, Eq)]
struct Query<'a> {
    name: Option<Key<'a>>,
    scope: Option<Scope<'a>>,
    fingerprint: Option<Key<'a>>,
    movement: Option<Key<'a>>,
}

#[derive(Clone)]
struct Candidates<'a> {
    locations: Vec<FunctionLocation<'a>>,
    total: usize,
}

impl<'s, 'a> Links<'s, 'a> {
    pub(super) fn new(
        entries: &'s [Entry<'a>],
        paired: &'s [bool],
        local: &[bool],
        names: Names<'a>,
        limit: Option<usize>,
    ) -> Self {
        Self {
            entries,
            paired,
            names,
            fingerprints: groups(entries, |i, entry| {
                entry.fingerprint_key().filter(|_| !paired[i])
            }),
            moves: groups(entries, |i, entry| {
                entry.move_name_key().filter(|_| !paired[i] && !local[i])
            }),
            limit,
            cache: HashMap::new(),
        }
    }

    fn candidates(&self, query: &Query<'a>, limit: usize) -> Candidates<'a> {
        let mut indices: Vec<_> = self
            .names
            .matches(query.name, query.scope)
            .filter(|&i| !self.paired[i])
            .collect();
        if let Some(group) = query
            .fingerprint
            .and_then(|key| self.fingerprints.get(&key))
        {
            indices.extend_from_slice(group);
        }
        if let Some(group) = query.movement.and_then(|key| self.moves.get(&key)) {
            indices.extend_from_slice(group);
        }
        indices.sort_unstable();
        indices.dedup();
        let total = indices.len();
        let locations = indices
            .into_iter()
            .take(limit)
            .map(|i| self.entries[i].location)
            .collect();
        Candidates { locations, total }
    }

    // Only comparisons reuse bounded samples. Full matches go straight to the caller.
    fn sample(&mut self, query: Query<'a>) -> Candidates<'a> {
        let Some(limit) = self.limit else {
            return self.candidates(&query, usize::MAX);
        };
        if let Some(found) = self.cache.get(&query) {
            return found.clone();
        }
        let found = self.candidates(&query, limit);
        self.cache.insert(query, found.clone());
        found
    }

    pub(super) fn unresolved(
        &mut self,
        side: ComparisonSide,
        entry: &Entry<'a>,
        local: bool,
    ) -> (FunctionMatch<'a>, usize) {
        let query = Query {
            name: entry.name_key(),
            scope: entry.name_scope(),
            fingerprint: entry
                .fingerprint_key()
                .filter(|key| self.fingerprints.contains_key(key)),
            movement: entry.move_name_key().filter(|_| !local),
        };
        let candidates = self.sample(query);
        let function = entry.location;
        let result = match (candidates.total, side) {
            (0, ComparisonSide::Base) => FunctionMatch::Removed(function),
            (0, ComparisonSide::Candidate) => FunctionMatch::Added(function),
            _ => FunctionMatch::Unverified {
                side,
                function,
                candidates: candidates.locations,
            },
        };
        (result, candidates.total)
    }
}

//! Purpose: Share name groups and select unresolved functions before expanding their candidates.
//! Invariants: A mapped survivor must be unresolved on both sides and share its name and scope.
//! Verify: cargo test --locked --test compare

use super::{ComparisonSide, Entry, FunctionLocation, FunctionMatch, HashMap, ScopePart, groups};
use crate::compare::report::{Positions, Selection};

type Key<'a> = (&'a str, &'a str, &'a str);
type Groups<'a> = HashMap<Key<'a>, Vec<usize>>;

pub(super) fn by_name<'a>(entries: &[Entry<'a>]) -> Groups<'a> {
    let mut groups = Groups::new();
    for (i, entry) in entries.iter().enumerate() {
        if let Some(key) = entry.name_key() {
            groups.entry(key).or_default().push(i);
        }
    }
    groups
}

pub(super) fn name_matches<'s, 'a>(
    entries: &[Entry<'a>],
    names: &'s Groups<'a>,
    other: &'s [Entry<'a>],
) -> Vec<Names<'s, 'a>> {
    let mut matches = Vec::with_capacity(entries.len());
    for entry in entries {
        matches.push(Names::new(entry, lookup(entry, names), other));
    }
    matches
}

fn lookup<'s, 'a>(entry: &Entry<'a>, names: &'s Groups<'a>) -> &'s [usize] {
    let Some(key) = entry.name_key() else {
        return &[];
    };
    names.get(&key).map(Vec::as_slice).unwrap_or_default()
}

#[derive(Clone, Copy)]
pub(super) struct Names<'s, 'a> {
    indices: &'s [usize],
    scope: Option<&'a [ScopePart]>,
    entries: &'s [Entry<'a>],
}

impl<'s, 'a> Names<'s, 'a> {
    fn new(entry: &Entry<'a>, indices: &'s [usize], entries: &'s [Entry<'a>]) -> Self {
        Self {
            indices,
            scope: entry.name_scope(),
            entries,
        }
    }

    pub(super) fn unique(
        &self,
        source: &Entry<'a>,
        pairs: &super::NamePairs<'a>,
        side: ComparisonSide,
        exact: bool,
    ) -> Option<usize> {
        let mut found = None;
        for &index in self.indices {
            let other = &self.entries[index];
            let compatible = match side {
                ComparisonSide::Base => {
                    !pairs.used[index] && pairs.compatible(source, other, exact)
                }
                ComparisonSide::Candidate => {
                    pairs.pairs[index].is_none() && pairs.compatible(other, source, exact)
                }
            };
            if compatible && found.replace(index).is_some() {
                return None;
            }
        }
        found
    }

    pub(super) fn iter(&self) -> Compatible<'_, 'a> {
        Compatible {
            indices: self.indices.iter(),
            scope: self.scope,
            entries: self.entries,
        }
    }
}

pub(super) struct Compatible<'s, 'a> {
    indices: std::slice::Iter<'s, usize>,
    scope: Option<&'a [ScopePart]>,
    entries: &'s [Entry<'a>],
}

impl<'s> Iterator for Compatible<'s, '_> {
    type Item = &'s usize;

    fn next(&mut self) -> Option<Self::Item> {
        for index in &mut self.indices {
            let other = self.entries[*index].name_scope();
            if self.scope.is_none() || other.is_none() || self.scope == other {
                return Some(index);
            }
        }
        None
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
    fingerprints: Groups<'a>,
    moves: Groups<'a>,
    limit: Option<usize>,
    cache: HashMap<Query<'a>, Candidates<'a>>,
}

#[derive(Hash, PartialEq, Eq)]
struct Query<'a> {
    name: Option<Key<'a>>,
    scope: Option<&'a [ScopePart]>,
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
        limit: Option<usize>,
    ) -> Self {
        Self {
            entries,
            paired,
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

    fn candidates(&self, query: &Query<'a>, names: Names<'_, 'a>, limit: usize) -> Candidates<'a> {
        let mut indices: Vec<_> = names.iter().copied().filter(|&i| !self.paired[i]).collect();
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
    fn sample(&mut self, query: Query<'a>, names: Names<'_, 'a>) -> Candidates<'a> {
        let Some(limit) = self.limit else {
            return self.candidates(&query, names, usize::MAX);
        };
        if let Some(found) = self.cache.get(&query) {
            return found.clone();
        }
        let found = self.candidates(&query, names, limit);
        self.cache.insert(query, found.clone());
        found
    }

    pub(super) fn unresolved(
        &mut self,
        side: ComparisonSide,
        entry: &Entry<'a>,
        names: Names<'_, 'a>,
        local: bool,
    ) -> (FunctionMatch<'a>, usize) {
        let query = Query {
            name: entry.name_key(),
            scope: names.scope,
            fingerprint: entry
                .fingerprint_key()
                .filter(|key| self.fingerprints.contains_key(key)),
            movement: entry.move_name_key().filter(|_| !local),
        };
        let candidates = self.sample(query, names);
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

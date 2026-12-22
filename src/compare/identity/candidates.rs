//! Purpose: Share name groups and select unresolved functions before expanding their candidates.
//! Invariants: A mapped survivor must be unresolved on both sides and share its name and scope.
//! Verify: cargo test --locked --test compare

use super::{ComparisonSide, Entry, HashMap, ScopePart};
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
    pub(super) fn new(entry: &Entry<'a>, indices: &'s [usize], entries: &'s [Entry<'a>]) -> Self {
        Self {
            indices,
            scope: entry.location.function.lexical_scope(),
            entries,
        }
    }

    pub(super) fn unique(&self) -> Option<&usize> {
        let mut matches = self.iter();
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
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
            let other = self.entries[*index].location.function.lexical_scope();
            if self.scope.is_none() || other.is_none() || self.scope == other {
                return Some(index);
            }
        }
        None
    }
}

fn select<'a>(
    entries: &[Entry<'a>],
    opposite: &[Entry<'a>],
    paired: &[bool],
    side: ComparisonSide,
    selection: Option<&Selection<'a, '_>>,
) -> Vec<bool> {
    let Some(selection) = selection else {
        return vec![true; entries.len()];
    };
    let mut positions = Positions::new();
    for (entry, &paired) in opposite.iter().zip(paired) {
        if !paired {
            let location = entry.location;
            let key = (location.path, entry.language, location.function.line);
            positions.entry(key).or_default().push(location);
        }
    }
    let mut selected = Vec::with_capacity(entries.len());
    for entry in entries {
        selected.push(selection.includes(side, entry.location, entry.language, &positions));
    }
    selected
}

// If the base function needs no result, only candidate functions that need a
// result can use this link. Keep both directions in source order.
pub(super) struct Links {
    pub(super) include_old: Vec<bool>,
    pub(super) include_new: Vec<bool>,
    pub(super) old: Vec<Vec<usize>>,
    pub(super) new: Vec<Vec<usize>>,
}

impl Links {
    pub(super) fn new<'a>(
        old: &[Entry<'a>],
        new: &[Entry<'a>],
        pairs: &[Option<usize>],
        used: &[bool],
        selection: Option<&Selection<'a, '_>>,
    ) -> Self {
        let paired: Vec<_> = pairs.iter().map(Option::is_some).collect();
        let mut include_old = select(old, new, used, ComparisonSide::Base, selection);
        let include_new = select(new, old, &paired, ComparisonSide::Candidate, selection);
        for (include, matched) in include_old.iter_mut().zip(paired) {
            *include |= matched;
        }
        Self {
            include_old,
            include_new,
            old: vec![Vec::new(); old.len()],
            new: vec![Vec::new(); new.len()],
        }
    }

    pub(super) fn subset<'a>(&self, groups: &Groups<'a>) -> Groups<'a> {
        let mut subset = Groups::new();
        if self.include_old.contains(&false) {
            for (&key, indices) in groups {
                for &i in indices {
                    if self.include_new[i] {
                        subset.entry(key).or_default().push(i);
                    }
                }
            }
        }
        subset
    }

    pub(super) fn targets<'s, 'a>(
        &self,
        i: usize,
        all: &'s Groups<'a>,
        subset: &'s Groups<'a>,
    ) -> &'s Groups<'a> {
        if self.include_old[i] { all } else { subset }
    }

    pub(super) fn names<'s, 'a>(
        &self,
        i: usize,
        all: &Names<'s, 'a>,
        entry: &Entry<'a>,
        subset: &'s Groups<'a>,
    ) -> Names<'s, 'a> {
        if self.include_old[i] {
            *all
        } else {
            Names::new(entry, lookup(entry, subset), all.entries)
        }
    }

    pub(super) fn connect(&mut self, i: usize, j: usize) {
        if self.include_old[i] {
            self.old[i].push(j);
        }
        if self.include_new[j] {
            self.new[j].push(i);
        }
    }

    pub(super) fn deduplicate(&mut self) {
        for edges in self.old.iter_mut().chain(&mut self.new) {
            edges.sort_unstable();
            edges.dedup();
        }
    }
}

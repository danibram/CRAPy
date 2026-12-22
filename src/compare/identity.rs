//! Purpose: Match functions across scans using paths, names and fingerprints.
//! Invariants: Ambiguous matches retain their candidates in source order.
//! Verify: cargo test --locked --test compare

mod candidates;

use super::{ComparisonSide, TouchedFunctions, report::Selection};
use crate::{FileReport, Function, ScopePart};
use candidates::Names;
use std::collections::{HashMap, HashSet};

/// A function and its path in the scan that supplied it.
/// Include `..` when destructuring a location so new fields can be added.
///
/// ```compile_fail,E0638
/// # fn read(location: crapy::FunctionLocation<'_>) {
/// let crapy::FunctionLocation { path, function } = location;
/// # }
/// ```
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct FunctionLocation<'a> {
    pub path: &'a str,
    pub function: &'a Function,
}

#[derive(Debug)]
#[non_exhaustive]
pub enum FunctionMatch<'a> {
    Matched {
        old: FunctionLocation<'a>,
        new: FunctionLocation<'a>,
    },
    Added(FunctionLocation<'a>),
    Removed(FunctionLocation<'a>),
    Unverified {
        side: ComparisonSide,
        function: FunctionLocation<'a>,
        candidates: Vec<FunctionLocation<'a>>,
    },
}

impl FunctionMatch<'_> {
    /// Tests selection against references from the same scans used for matching.
    pub fn is_touched(&self, touched: &TouchedFunctions<'_>) -> bool {
        let contains = |functions: &[&Function], location: &FunctionLocation<'_>| {
            functions
                .iter()
                .any(|f| std::ptr::eq(*f, location.function))
        };
        match self {
            Self::Matched { old, new } => {
                contains(&touched.old, old) || contains(&touched.new, new)
            }
            Self::Added(new) => contains(&touched.new, new),
            Self::Removed(old) => contains(&touched.old, old),
            Self::Unverified { side, function, .. } => contains(
                match side {
                    ComparisonSide::Base => &touched.old,
                    ComparisonSide::Candidate => &touched.new,
                },
                function,
            ),
        }
    }
}

struct Entry<'a> {
    location: FunctionLocation<'a>,
    mapped_path: Option<&'a str>,
    language: &'a str,
    grammar: &'a str,
    known_owner: bool,
}

fn named(name: &str) -> bool {
    !name.is_empty() && name != "<anonymous>"
}

fn entries<'a>(
    files: impl Iterator<Item = (&'a FileReport, bool)>,
    mappings: &HashMap<&str, &'a str>,
) -> Vec<Entry<'a>> {
    let mut entries = Vec::new();
    for (file, has_path_claim) in files {
        let mut function_counts = HashMap::new();
        for function in &file.functions {
            if let Some(scope) = function.lexical_scope() {
                *function_counts
                    .entry((scope, function.name.as_str()))
                    .or_insert(0) += 1;
            }
        }
        let mapped_path = has_path_claim.then(|| {
            mappings
                .get(file.path.as_str())
                .copied()
                .unwrap_or(&file.path)
        });
        entries.extend(file.functions.iter().map(|function| Entry {
            location: FunctionLocation {
                path: &file.path,
                function,
            },
            mapped_path,
            language: &file.language,
            grammar: file.grammar_version,
            known_owner: !function.ambiguous_owner
                && function.lexical_scope().is_some_and(|scope| {
                    scope.iter().enumerate().all(|(i, part)| match part {
                        ScopePart::Function(name) => {
                            named(name)
                                && function_counts.get(&(&scope[..i], name.as_str())) == Some(&1)
                        }
                        ScopePart::Container(..) => true,
                    })
                }),
        }));
    }
    entries.sort_by_key(|e| {
        (
            e.location.path,
            e.location.function.line,
            e.location.function.end,
        )
    });
    entries
}

impl<'a> Entry<'a> {
    fn name_key(&self) -> Option<(&'a str, &'a str, &'a str)> {
        Some((
            self.mapped_path?,
            self.language,
            self.location.function.name.as_str(),
        ))
    }

    fn move_name_key(&self) -> Option<(&'a str, &'a str, &'a str)> {
        Some((
            self.language,
            self.grammar,
            self.location.function.name.as_str(),
        ))
    }

    fn fingerprint_key(&self) -> Option<(&'a str, &'a str, &'a str)> {
        Some((
            self.language,
            self.grammar,
            self.location.function.body_fingerprint()?,
        ))
    }

    fn declaration_key(&self) -> Option<impl Eq + std::hash::Hash + use<'a>> {
        if !self.known_owner {
            return None;
        }
        let function = self.location.function;
        Some((
            self.fingerprint_key()?,
            function.lexical_scope()?,
            function.name.as_str(),
            function.signature_fingerprint.as_deref()?,
        ))
    }
}

fn groups<'a, K: Eq + std::hash::Hash>(
    entries: &[Entry<'a>],
    key: impl Fn(usize, &Entry<'a>) -> Option<K>,
) -> HashMap<K, Vec<usize>> {
    let mut groups = HashMap::<_, Vec<_>>::new();
    for (index, entry) in entries.iter().enumerate() {
        if let Some(key) = key(index, entry) {
            groups.entry(key).or_default().push(index);
        }
    }
    groups
}

fn local_anonymous_groups<'a>(
    old: &[Entry<'a>],
    new: &[Entry<'a>],
    pairs: &[Option<usize>],
    used: &[bool],
) -> (Vec<bool>, Vec<bool>) {
    let mut counts = HashMap::<_, [usize; 2]>::new();
    let mut unknown = HashSet::new();
    let unresolved_old = old.iter().zip(pairs).filter(|(_, pair)| pair.is_none());
    let unresolved_new = new.iter().zip(used).filter(|&(_, used)| !used);
    for (side, entry) in unresolved_old
        .map(|(entry, _)| (0, entry))
        .chain(unresolved_new.map(|(entry, _)| (1, entry)))
        .filter(|(_, entry)| !named(&entry.location.function.name))
    {
        let Some(name) = entry.name_key() else {
            continue;
        };
        if entry.known_owner {
            let scope = entry.location.function.lexical_scope();
            counts.entry((name, scope)).or_default()[side] += 1;
        } else {
            unknown.insert(name);
        }
    }

    let is_local = |entry: &Entry<'a>| {
        entry.known_owner
            && entry.name_key().is_some_and(|name| {
                let scope = entry.location.function.lexical_scope();
                !unknown.contains(&name)
                    && counts
                        .get(&(name, scope))
                        .is_some_and(|[old, new]| old == new)
            })
    };
    (
        old.iter().map(is_local).collect(),
        new.iter().map(is_local).collect(),
    )
}

/// Matches full scans using their path strings and explicit old-to-new mappings.
/// Use one mapping per old path. Results follow old source order, then new source order.
/// Each unresolved endpoint lists its plausible counterparts in source order.
/// Select results with `is_touched` after matching both scans.
pub fn match_functions<'a>(
    old: &'a [FileReport],
    new: &'a [FileReport],
    path_mappings: &[(&str, &'a str)],
) -> Vec<FunctionMatch<'a>> {
    match_function_files(
        old.iter().map(|file| (file, true)),
        new.iter().map(|file| (file, true)),
        path_mappings,
        None,
    )
}

fn pair_names(
    old: &[Entry<'_>],
    new: &[Entry<'_>],
    old_names: &[Names<'_, '_>],
    reverse_names: &[Names<'_, '_>],
) -> (Vec<Option<usize>>, Vec<bool>) {
    let mut pairs = vec![None; old.len()];
    let mut used = vec![false; new.len()];
    for (i, candidates) in old_names.iter().enumerate() {
        if named(&old[i].location.function.name)
            && let Some(j) = candidates.unique()
            && reverse_names[*j].unique().is_some()
            && old[i].known_owner
            && new[*j].known_owner
        {
            pairs[i] = Some(*j);
            used[*j] = true;
        }
    }

    (pairs, used)
}

pub(super) fn match_function_files<'a>(
    old: impl Iterator<Item = (&'a FileReport, bool)>,
    new: impl Iterator<Item = (&'a FileReport, bool)>,
    path_mappings: &[(&str, &'a str)],
    selection: Option<&Selection<'a, '_>>,
) -> Vec<FunctionMatch<'a>> {
    let old = entries(old, &path_mappings.iter().copied().collect());
    let new = entries(new, &HashMap::new());
    let new_names = groups(&new, |_, entry| entry.name_key());
    let base_names = candidates::by_name(&old);
    let mut old_names = Vec::with_capacity(old.len());
    for entry in &old {
        let group = entry
            .name_key()
            .and_then(|key| new_names.get(&key))
            .map(Vec::as_slice)
            .unwrap_or_default();
        old_names.push(Names::new(entry, group, &new));
    }
    let reverse_names = candidates::name_matches(&new, &base_names, &old);
    let (mut pairs, mut used) = pair_names(&old, &new, &old_names, &reverse_names);
    let old_declarations = groups(&old, |i, entry| {
        entry.declaration_key().filter(|_| pairs[i].is_none())
    });
    let new_declarations = groups(&new, |j, entry| {
        entry.declaration_key().filter(|_| !used[j])
    });
    // Competing local declarations still make an edit ambiguous.
    let mut intact_pairs = Vec::new();
    for (key, candidates) in old_declarations {
        if let [i] = candidates.as_slice()
            && let Some([j]) = new_declarations.get(&key).map(Vec::as_slice)
            && !old_names[*i].iter().any(|k| k != j && !used[*k])
            && !reverse_names[*j]
                .iter()
                .any(|k| k != i && pairs[*k].is_none())
        {
            intact_pairs.push((*i, *j));
        }
    }

    for (i, j) in intact_pairs {
        pairs[i] = Some(j);
        used[j] = true;
    }

    let mut links = candidates::Links::new(&old, &new, &pairs, &used, selection);
    let selected_names = links.subset(&new_names);
    let fingerprints = groups(&new, |_, entry| entry.fingerprint_key());
    let selected_fingerprints = links.subset(&fingerprints);
    for (i, entry) in old.iter().enumerate().filter(|(i, _)| pairs[*i].is_none()) {
        let fingerprints = links.targets(i, &fingerprints, &selected_fingerprints);
        let exact = entry
            .fingerprint_key()
            .and_then(|key| fingerprints.get(&key));
        let names = links.names(i, &old_names[i], entry, &selected_names);
        for j in names
            .iter()
            .chain(exact.into_iter().flatten())
            .copied()
            .filter(|j| !used[*j])
        {
            links.connect(i, j);
        }
    }

    let (old_local, new_local) = local_anonymous_groups(&old, &new, &pairs, &used);
    let move_names = groups(&new, |_, entry| entry.move_name_key());
    let selected_moves = links.subset(&move_names);
    for (i, entry) in old.iter().enumerate().filter(|(i, _)| pairs[*i].is_none()) {
        let move_names = links.targets(i, &move_names, &selected_moves);
        for &j in entry
            .move_name_key()
            .and_then(|key| move_names.get(&key))
            .into_iter()
            .flatten()
        {
            let can_move = named(&entry.location.function.name) || (!old_local[i] && !new_local[j]);
            if used[j] || !can_move {
                continue;
            }
            links.connect(i, j);
        }
    }
    links.deduplicate();
    let old_edges = &links.old;
    let new_edges = &links.new;

    let mut results = Vec::new();
    for (i, entry) in old.iter().enumerate() {
        let function = entry.location;
        if !links.include_old[i] {
            continue;
        }
        results.push(match pairs[i] {
            Some(j) => FunctionMatch::Matched {
                old: function,
                new: new[j].location,
            },
            None if old_edges[i].is_empty() => FunctionMatch::Removed(function),
            None => FunctionMatch::Unverified {
                side: ComparisonSide::Base,
                function,
                candidates: old_edges[i].iter().map(|&j| new[j].location).collect(),
            },
        });
    }
    for (j, entry) in new.iter().enumerate().filter(|(j, _)| !used[*j]) {
        let function = entry.location;
        if !links.include_new[j] {
            continue;
        }
        results.push(if new_edges[j].is_empty() {
            FunctionMatch::Added(function)
        } else {
            FunctionMatch::Unverified {
                side: ComparisonSide::Candidate,
                function,
                candidates: new_edges[j].iter().map(|&i| old[i].location).collect(),
            }
        });
    }
    results
}

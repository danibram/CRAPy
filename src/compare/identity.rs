//! Purpose: Match functions across scans using paths, names and fingerprints.
//! Invariants: Ambiguous matches retain their candidates in source order.
//! Verify: cargo test --locked --test compare

mod candidates;

use super::{ComparisonSide, TouchedFunctions, report::Selection};
use crate::{FileReport, Function, METHOD_KIND, ScopePart};
use candidates::Names;
use std::collections::{BTreeMap, HashMap, HashSet};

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

pub(super) fn named(name: &str) -> bool {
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
    entries.sort_by_key(|e| (e.location.path, e.location.function.line));
    entries
}

impl<'a> Entry<'a> {
    fn matched(&self, other: &Self) -> FunctionMatch<'a> {
        FunctionMatch::Matched {
            old: self.location,
            new: other.location,
        }
    }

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

    fn intact_key(&self) -> Option<impl Eq + std::hash::Hash + use<'a>> {
        let function = self.location.function;
        Some((
            self.fingerprint_key()?,
            function.name.as_str(),
            function.signature_fingerprint.as_deref()?,
        ))
    }

    fn declaration_key(&self) -> Option<impl Eq + std::hash::Hash + use<'a>> {
        if !self.known_owner {
            return None;
        }
        Some((self.intact_key()?, self.location.function.lexical_scope()?))
    }

    fn name_scope(&self) -> Option<&'a [ScopePart]> {
        Some(split_kind(self.location.function.lexical_scope()?).0)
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
    let mut results = Vec::new();
    match_function_files(
        old.iter().map(|file| (file, true)),
        new.iter().map(|file| (file, true)),
        path_mappings,
        None,
        |pair, _| results.push(pair),
    );
    results
}

type MethodKey<'a> = (&'a str, &'a [ScopePart], &'a str);

struct NamePairs<'a> {
    pairs: Vec<Option<usize>>,
    used: Vec<bool>,
    methods: HashMap<MethodKey<'a>, &'a [ScopePart]>,
}

fn split_kind(scope: &[ScopePart]) -> (&[ScopePart], Option<&str>) {
    match scope.split_last() {
        Some((ScopePart::Container(METHOD_KIND, kind), rest)) => (rest, Some(kind)),
        _ => (scope, None),
    }
}

fn enclosing_method(scope: &[ScopePart]) -> Option<(usize, &str)> {
    for i in (1..scope.len()).rev() {
        if let ScopePart::Function(name) = &scope[i]
            && matches!(scope[i - 1], ScopePart::Container(METHOD_KIND, _))
        {
            return Some((i, name));
        }
    }
    None
}

impl<'a> NamePairs<'a> {
    fn compatible(&self, old: &Entry<'a>, new: &Entry<'a>, exact: bool) -> bool {
        let (Some(left), Some(right)) = (
            old.location.function.lexical_scope(),
            new.location.function.lexical_scope(),
        ) else {
            return true;
        };
        let (left, old_kind) = split_kind(left);
        let (right, new_kind) = split_kind(right);
        if left.len() != right.len() || exact && old_kind != new_kind {
            return false;
        }
        // Only a paired method can carry its nested functions across a change of kind.
        if let Some((i, name)) = enclosing_method(left) {
            let key = (old.location.path, &left[..i], name);
            return self.methods.get(&key).copied() == Some(&right[..i]) && left[i..] == right[i..];
        }
        left == right
    }

    fn record(&mut self, i: usize, j: usize, old: &Entry<'a>, new: &Entry<'a>) {
        self.pairs[i] = Some(j);
        self.used[j] = true;
        let FunctionLocation { path, function } = old.location;
        if let (Some(left), Some(right)) = (
            function.lexical_scope(),
            new.location.function.lexical_scope(),
        ) && split_kind(left).1.is_some()
        {
            self.methods.insert((path, left, &function.name), right);
        }
    }
}

fn can_pair(old: &Entry<'_>, new: &Entry<'_>) -> bool {
    if !new.known_owner {
        return false;
    }
    if named(&old.location.function.name) {
        return true;
    }
    // A changed owner kind prevents the usual intact declaration lookup.
    old.name_scope() != new.name_scope()
        && old.intact_key().is_some()
        && old.intact_key() == new.intact_key()
}

fn name_levels(old: &[Entry<'_>]) -> BTreeMap<usize, Vec<usize>> {
    let mut levels = BTreeMap::<_, Vec<_>>::new();
    for (i, entry) in old.iter().enumerate() {
        let function = entry.location.function;
        if entry.known_owner
            && let Some(scope) = entry.name_scope()
            && (named(&function.name) || enclosing_method(scope).is_some())
        {
            levels.entry(scope.len()).or_default().push(i);
        }
    }
    levels
}

fn pair_names<'a>(
    old: &[Entry<'a>],
    new: &[Entry<'a>],
    old_names: &[Names<'_, 'a>],
    reverse_names: &[Names<'_, 'a>],
) -> (Vec<Option<usize>>, Vec<bool>) {
    let mut matches = NamePairs {
        pairs: vec![None; old.len()],
        used: vec![false; new.len()],
        methods: HashMap::new(),
    };
    for indices in name_levels(old).values() {
        for exact in [true, false] {
            for &i in indices {
                if matches.pairs[i].is_none()
                    && let Some(j) =
                        old_names[i].unique(&old[i], &matches, ComparisonSide::Base, exact)
                    && can_pair(&old[i], &new[j])
                    && reverse_names[j].unique(&new[j], &matches, ComparisonSide::Candidate, exact)
                        == Some(i)
                {
                    matches.record(i, j, &old[i], &new[j]);
                }
            }
        }
    }
    (matches.pairs, matches.used)
}

pub(super) enum MatchEvidence {
    Identity { total: usize },
    CoverageOnly,
}

impl MatchEvidence {
    fn matched(by_identity: bool) -> Self {
        if by_identity {
            Self::Identity { total: 0 }
        } else {
            Self::CoverageOnly
        }
    }
}

struct Unresolved<'s, 'a> {
    entries: &'s [Entry<'a>],
    // Each untouched function keeps its start line in the opposite scan.
    untouched: Vec<Option<usize>>,
}

impl<'a> Unresolved<'_, 'a> {
    fn positions(&self, used: &[bool]) -> HashMap<(&'a str, &'a str, usize), Vec<usize>> {
        let mut positions = HashMap::<_, Vec<usize>>::new();
        // Push in reverse so each pop takes the next function in source order.
        for (j, entry) in self.entries.iter().enumerate().rev() {
            if !used[j]
                && self.untouched[j].is_some()
                && let Some(path) = entry.mapped_path
            {
                let key = (path, entry.language, entry.location.function.line);
                positions.entry(key).or_default().push(j);
            }
        }
        positions
    }

    // Coverage pairs remain possible matches for edited functions on either side.
    fn pair_untouched(
        &self,
        candidate: &Self,
        pairs: &mut [Option<usize>],
        used: &[bool],
        selection: Option<&Selection<'a, '_>>,
    ) {
        let Some(selection) = selection else { return };
        if !selection.compare_coverage {
            return;
        }
        let mut positions = candidate.positions(used);
        for (i, entry) in self.entries.iter().enumerate() {
            if pairs[i].is_none()
                && let (Some(path), Some(line)) = (entry.mapped_path, self.untouched[i])
                && let Some(indices) = positions.get_mut(&(path, entry.language, line))
            {
                pairs[i] = indices.pop();
            }
        }
    }
}

pub(super) fn match_function_files<'a>(
    old: impl Iterator<Item = (&'a FileReport, bool)>,
    new: impl Iterator<Item = (&'a FileReport, bool)>,
    path_mappings: &[(&str, &'a str)],
    selection: Option<&Selection<'a, '_>>,
    mut emit: impl FnMut(FunctionMatch<'a>, MatchEvidence),
) {
    let old = entries(old, &path_mappings.iter().copied().collect());
    let new = entries(new, &HashMap::new());
    let new_names = candidates::by_name(&new);
    let base_names = candidates::by_name(&old);
    let old_names = candidates::name_matches(&old, &new_names, &new);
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

    let (old_local, new_local) = local_anonymous_groups(&old, &new, &pairs, &used);
    let paired: Vec<_> = pairs.iter().map(Option::is_some).collect();
    let base = candidates::select(&old, &new, &used, ComparisonSide::Base, selection);
    let candidate = candidates::select(&new, &old, &paired, ComparisonSide::Candidate, selection);
    base.pair_untouched(&candidate, &mut pairs, &used, selection);
    let limit = selection.map(|_| super::report::CANDIDATE_LIMIT);
    let mut forward = candidates::Links::new(&new, &used, &new_local, limit);
    for (i, entry) in old.iter().enumerate() {
        if let Some(j) = pairs[i] {
            emit(entry.matched(&new[j]), MatchEvidence::matched(paired[i]));
        } else if base.untouched[i].is_none() {
            let (pair, total) =
                forward.unresolved(ComparisonSide::Base, entry, old_names[i], old_local[i]);
            emit(pair, MatchEvidence::Identity { total });
        }
    }

    let mut reverse = candidates::Links::new(&old, &paired, &old_local, limit);
    for (j, entry) in new.iter().enumerate() {
        if !used[j] && candidate.untouched[j].is_none() {
            let (pair, total) = reverse.unresolved(
                ComparisonSide::Candidate,
                entry,
                reverse_names[j],
                new_local[j],
            );
            emit(pair, MatchEvidence::Identity { total });
        }
    }
}

//! Purpose: Compare edits and coverage changes in two directory snapshots.
//! Invariants: Both snapshots must cover the same scope and use the same policy.
//! Verify: cargo test --locked --test compare

use super::{
    ChangedHunk, ComparisonSide, FunctionLocation, FunctionMatch, RuleWorsening, compare_function,
    identity::match_function_files, ranges::touched_file_pair,
};
use crate::{Bound, FileReport, Measurement, Report, health};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub(super) const CANDIDATE_LIMIT: usize = 20;

/// A scan of a directory snapshot. Use the same logical scope for both revisions.
/// Scope identifies the repository and scan selection independently of checkout location.
#[derive(Debug, Clone, Copy)]
pub struct Scan<'a> {
    pub revision: &'a str,
    pub scope: &'a str,
    pub report: &'a Report,
}

/// Paths use slash-separated names relative to the scanned directory.
/// A missing path marks a file addition or removal. Use a gap at line one
/// for every hunk on the absent side. Different paths declare a rename.
/// If the original path also exists in the candidate scan, these edits must
/// map it from another base path. A newly added replacement at the original
/// path cannot be represented alongside the rename.
#[derive(Debug, Clone, Copy)]
pub struct PathEdit<'a> {
    pub old_path: Option<&'a str>,
    pub new_path: Option<&'a str>,
    pub hunks: &'a [ChangedHunk],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChangeStatus {
    Matched,
    Added,
    Removed,
    /// The same limit worsened against every possible base and as a new function.
    Unmatched,
}

#[derive(Debug)]
#[non_exhaustive]
pub struct MetricChange<'a> {
    /// The candidate location when present, or the base location for a removal.
    pub location: FunctionLocation<'a>,
    pub base_location: Option<FunctionLocation<'a>>,
    pub status: ChangeStatus,
    pub metric: &'static str,
    pub before: Option<Measurement>,
    pub after: Option<Measurement>,
    pub bound: Bound,
    pub limit: Measurement,
    pub line: usize,
    pub worsened: bool,
}

#[derive(Debug)]
#[non_exhaustive]
pub enum ComparisonError<'a> {
    Incompatible {
        field: &'static str,
    },
    Scan {
        side: ComparisonSide,
        message: String,
    },
    Path {
        side: ComparisonSide,
        path: String,
        reason: &'static str,
    },
    Edit {
        old_path: Option<String>,
        new_path: Option<String>,
        reason: &'static str,
    },
    Hunk {
        side: ComparisonSide,
        path: Option<String>,
        index: usize,
        reason: &'static str,
    },
    Ambiguous {
        side: ComparisonSide,
        function: FunctionLocation<'a>,
        /// The first 20 possible matches in source order, or all matches if fewer.
        candidates: Vec<FunctionLocation<'a>>,
        /// Number of distinct possible matches before truncation.
        total: usize,
    },
    MissingMeasurement {
        side: ComparisonSide,
        function: FunctionLocation<'a>,
        metric: &'static str,
    },
}

#[derive(Debug)]
#[non_exhaustive]
pub struct ChangeReport<'a> {
    pub base_revision: &'a str,
    pub candidate_revision: &'a str,
    pub base_verdict: &'static str,
    pub candidate_verdict: &'static str,
    pub verdict: &'static str,
    pub errors: Vec<ComparisonError<'a>>,
    /// Ambiguous matches that cannot change the verdict, in source order on each side.
    pub unmatched: Vec<ComparisonError<'a>>,
    pub changes: Vec<MetricChange<'a>>,
}

fn comparison_path(path: &str, separator: char) -> Cow<'_, str> {
    if separator != '/' && path.contains(separator) {
        Cow::Owned(path.replace(separator, "/"))
    } else {
        Cow::Borrowed(path)
    }
}

fn valid_relative_path(path: &str, separator: char) -> bool {
    !path.contains('\0')
        && (separator != '\\' || !path.contains([':', '\\']))
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

fn index_files<'a>(
    scan: Scan<'a>,
    side: ComparisonSide,
    separator: char,
    errors: &mut Vec<ComparisonError<'a>>,
) -> BTreeMap<Cow<'a, str>, &'a FileReport> {
    let mut files = BTreeMap::new();
    let mut ordered: Vec<_> = scan
        .report
        .files
        .iter()
        .map(|file| (comparison_path(&file.path, separator), file))
        .collect();
    ordered.sort_by(|(left, old), (right, new)| (left, &old.path).cmp(&(right, &new.path)));
    for (path, file) in ordered {
        let reason = if !valid_relative_path(&path, separator) {
            "expected a relative scan path"
        } else if files.insert(path, file).is_some() {
            "duplicate scan path"
        } else {
            continue;
        };
        errors.push(ComparisonError::Path {
            side,
            path: file.path.clone(),
            reason,
        });
    }
    files
}

fn scan_errors<'a>(scan: Scan<'a>, side: ComparisonSide, errors: &mut Vec<ComparisonError<'a>>) {
    let mut messages = scan.report.errors.clone();
    if scan.revision.trim().is_empty() {
        messages.push("Scan revision is empty".into());
    }
    if messages.is_empty()
        && (!matches!(scan.report.verdict, "continue" | "review")
            || scan
                .report
                .files
                .iter()
                .all(|file| file.functions.is_empty()))
    {
        messages.push("Scan is incomplete".into());
    }
    messages.sort();
    errors.extend(
        messages
            .into_iter()
            .map(|message| ComparisonError::Scan { side, message }),
    );
}

fn edit_error<'a>(edit: &PathEdit<'_>, reason: &'static str) -> ComparisonError<'a> {
    ComparisonError::Edit {
        old_path: edit.old_path.map(str::to_owned),
        new_path: edit.new_path.map(str::to_owned),
        reason,
    }
}

fn omitted_paths<'a>(
    scan: Scan<'_>,
    known_paths: &BTreeSet<&'a str>,
    separator: char,
) -> BTreeSet<&'a str> {
    scan.report
        .errors
        .iter()
        .filter_map(|message| {
            let message = comparison_path(message, separator);
            known_paths
                .iter()
                .copied()
                .filter(|path| {
                    message
                        .strip_prefix(path)
                        .is_some_and(|detail| detail.starts_with(": "))
                })
                .max_by_key(|path| path.len())
        })
        .collect()
}

fn edit_file<'a>(
    path: Option<&str>,
    files: &BTreeMap<Cow<'_, str>, &'a FileReport>,
    omitted: &BTreeSet<&str>,
    separator: char,
    seen: &mut BTreeSet<String>,
    side: ComparisonSide,
    errors: &mut Vec<ComparisonError<'a>>,
) -> Option<&'a FileReport> {
    let path = path?;
    let reason = if !valid_relative_path(path, separator) {
        "expected a relative edit path"
    } else if !seen.insert(path.into()) {
        "duplicate edit path"
    } else if let Some(file) = files.get(path) {
        return Some(file);
    } else if omitted.contains(path) {
        return None;
    } else {
        "path is missing from the scan"
    };
    errors.push(ComparisonError::Path {
        side,
        path: path.into(),
        reason,
    });
    None
}

fn validate_hunk_sequence(
    edit: &PathEdit<'_>,
    old_lines: Option<usize>,
    new_lines: Option<usize>,
) -> Result<(), &'static str> {
    let mut old_end = 0;
    let mut new_end = 0;
    for hunk in edit.hunks {
        if hunk.old.count == 0 && hunk.new.count == 0 {
            return Err("a hunk must change lines on at least one side");
        }
        let span = |change: super::LineChange, previous, lines: Option<usize>| {
            let start = change.start.checked_sub(1)?;
            let gap = start.checked_sub(previous)?;
            let end = start.checked_add(change.count)?;
            if lines.is_some_and(|lines| end > lines) {
                return None;
            }
            Some((gap, end))
        };
        let (Some((old_gap, next_old)), Some((new_gap, next_new))) = (
            span(hunk.old, old_end, old_lines),
            span(hunk.new, new_end, new_lines),
        ) else {
            return Err("hunks must be ordered and fit known file lengths");
        };
        if old_gap != new_gap {
            return Err("hunks must leave equal unchanged spans");
        }
        old_end = next_old;
        new_end = next_new;
    }
    let old_tail = old_lines.map(|lines| lines - old_end);
    let new_tail = new_lines.map(|lines| lines - new_end);
    match (old_tail, new_tail) {
        (Some(old), Some(new)) if old != new => {
            Err("hunks leave different numbers of unchanged lines")
        }
        (Some(tail), None) if new_end.checked_add(tail).is_none() => {
            Err("hunks imply a file line count overflow")
        }
        (None, Some(tail)) if old_end.checked_add(tail).is_none() => {
            Err("hunks imply a file line count overflow")
        }
        _ => Ok(()),
    }
}

type MembershipEdits<'a, 'b> = BTreeMap<&'a str, (&'b PathEdit<'b>, Option<&'a str>)>;

pub(super) struct Selection<'a, 'b> {
    touched_old: HashSet<*const crate::Function>,
    touched_new: HashSet<*const crate::Function>,
    old: &'b MembershipEdits<'a, 'b>,
    new: &'b MembershipEdits<'a, 'b>,
}

pub(super) type Positions<'a> =
    HashMap<(&'a str, &'a str, usize, usize), Vec<FunctionLocation<'a>>>;

enum Peers<'s, 'a> {
    Known(&'s [FunctionLocation<'a>]),
    Unresolved(&'s Positions<'a>, &'a str, &'s mut usize),
}

impl<'a> Selection<'a, '_> {
    pub(super) fn untouched_line(
        &self,
        side: ComparisonSide,
        location: FunctionLocation<'a>,
        language: &'a str,
        positions: &Positions<'a>,
    ) -> Option<usize> {
        let (touched, edits) = match side {
            ComparisonSide::Base => (&self.touched_old, self.old),
            ComparisonSide::Candidate => (&self.touched_new, self.new),
        };
        if touched.contains(&std::ptr::from_ref(location.function)) {
            return None;
        }
        let mut line = location.function.line;
        let changed = membership_changed_on_side(
            side,
            &location,
            Peers::Unresolved(positions, language, &mut line),
            edits,
        );
        (!changed).then_some(line)
    }
}

fn requires_comparison(pair: &FunctionMatch<'_>, selection: &Selection<'_, '_>) -> bool {
    let FunctionMatch::Matched { old, new } = pair else {
        return true;
    };
    selection
        .touched_old
        .contains(&std::ptr::from_ref(old.function))
        || selection
            .touched_new
            .contains(&std::ptr::from_ref(new.function))
        || membership_changed_on_side(
            ComparisonSide::Base,
            old,
            Peers::Known(std::slice::from_ref(new)),
            selection.old,
        )
        || membership_changed_on_side(
            ComparisonSide::Candidate,
            new,
            Peers::Known(std::slice::from_ref(old)),
            selection.new,
        )
}

fn membership_changed_on_side(
    side: ComparisonSide,
    location: &FunctionLocation<'_>,
    peers: Peers<'_, '_>,
    edits: &MembershipEdits<'_, '_>,
) -> bool {
    let Some(&(edit, opposite_path)) = edits
        .get(location.path)
        .filter(|(edit, _)| !edit.hunks.is_empty())
    else {
        return false;
    };
    let reverse = side == ComparisonSide::Candidate;
    let map_line = |line| {
        let mut from_end = 0;
        let mut to_end = 0;
        for hunk in edit.hunks {
            let (from, to) = if reverse {
                (hunk.new, hunk.old)
            } else {
                (hunk.old, hunk.new)
            };
            if line < from.start {
                break;
            }
            from_end = from.start - 1 + from.count;
            to_end = to.start - 1 + to.count;
        }
        line - from_end + to_end
    };

    // Mapped lines can show that an ambiguous function survived the edit.
    // Identity matching still decides whether a pair is unique.
    let function = location.function;
    let start = map_line(function.line);
    let end = map_line(function.end);
    let candidates = match peers {
        Peers::Known(items) => items,
        Peers::Unresolved(positions, language, line) => {
            *line = start;
            let (Some(path), Some((column, _))) = (opposite_path, function.span_columns) else {
                return true;
            };
            positions
                .get(&(path, language, start, column))
                .map(Vec::as_slice)
                .unwrap_or_default()
        }
    };
    !candidates.iter().any(|candidate| {
        let span = (
            Some(candidate.path),
            candidate.function.line,
            candidate.function.end,
        );
        span == (opposite_path, start, end)
            && function.span_columns.is_some()
            && candidate.function.span_columns == function.span_columns
            && candidate.same_declaration(location)
    })
}

fn worsening_row<'a>(
    location: FunctionLocation<'a>,
    base_location: Option<FunctionLocation<'a>>,
    status: ChangeStatus,
    rule: RuleWorsening,
) -> MetricChange<'a> {
    MetricChange {
        location,
        base_location,
        status,
        metric: rule.metric,
        before: rule.before,
        after: Some(rule.after),
        bound: rule.bound,
        limit: rule.limit,
        line: rule.line,
        worsened: true,
    }
}

fn coverage_change<'a>(
    pair: FunctionMatch<'a>,
    policy: &crate::Policy,
) -> Option<MetricChange<'a>> {
    let FunctionMatch::Matched { old, new } = pair else {
        return None;
    };
    if policy.max_crap.is_none() || new.function.crap? <= old.function.crap? {
        return None;
    }
    let comparison = compare_function(Some(old.function), new.function, policy)
        .expect("comparison policy was validated");
    for rule in comparison.worsenings {
        if rule.metric == "crap" {
            return Some(worsening_row(new, Some(old), ChangeStatus::Matched, rule));
        }
    }
    None
}

fn verified_worsenings(
    base: Option<&crate::Function>,
    candidate: &crate::Function,
    policy: &crate::Policy,
) -> Option<Vec<RuleWorsening>> {
    let result =
        compare_function(base, candidate, policy).expect("comparison policy was validated");
    result.errors.is_empty().then_some(result.worsenings)
}

fn shared_worsenings(
    common: Vec<RuleWorsening>,
    against_base: &[RuleWorsening],
) -> Vec<RuleWorsening> {
    let mut shared = Vec::new();
    for rule in common {
        for other in against_base {
            if rule.metric == other.metric {
                shared.push(rule);
                break;
            }
        }
    }
    shared
}

// None means the verdict still depends on the match or on missing measurements.
fn unmatched_worsenings(
    side: ComparisonSide,
    location: FunctionLocation<'_>,
    candidates: &[FunctionLocation<'_>],
    total: usize,
    policy: &crate::Policy,
) -> Option<Vec<RuleWorsening>> {
    if side == ComparisonSide::Base {
        return Some(Vec::new());
    }
    // A candidate that passes as a new function passes with any base.
    let mut common = verified_worsenings(None, location.function, policy)?;
    if common.is_empty() {
        return Some(common);
    }
    if candidates.len() != total {
        return None;
    }
    for base in candidates {
        let worse = verified_worsenings(Some(base.function), location.function, policy)?;
        common = shared_worsenings(common, &worse);
        if common.is_empty() {
            return None;
        }
    }
    Some(common)
}

fn collect_pair<'a>(
    report: &mut ChangeReport<'a>,
    policy: &crate::Policy,
    selection: &Selection<'a, '_>,
    pair: FunctionMatch<'a>,
    total: usize,
) {
    if !requires_comparison(&pair, selection) {
        report.changes.extend(coverage_change(pair, policy));
        return;
    }
    match pair {
        FunctionMatch::Matched { old, new } => {
            collect_changes(report, policy, Some(old), Some(new))
        }
        FunctionMatch::Added(new) => collect_changes(report, policy, None, Some(new)),
        FunctionMatch::Removed(old) => collect_changes(report, policy, Some(old), None),
        FunctionMatch::Unverified {
            side,
            function,
            candidates,
        } => {
            let worsenings = unmatched_worsenings(side, function, &candidates, total, policy);
            let ambiguity = ComparisonError::Ambiguous {
                side,
                function,
                candidates,
                total,
            };
            if let Some(worsenings) = worsenings {
                for rule in worsenings {
                    report.changes.push(worsening_row(
                        function,
                        None,
                        ChangeStatus::Unmatched,
                        rule,
                    ));
                }
                report.unmatched.push(ambiguity);
            } else {
                report.errors.push(ambiguity);
            }
        }
    }
}

fn collect_changes<'a>(
    report: &mut ChangeReport<'a>,
    policy: &crate::Policy,
    old: Option<FunctionLocation<'a>>,
    new: Option<FunctionLocation<'a>>,
) {
    let location = new.or(old).expect("a change has a function");
    let status = match (old, new) {
        (None, _) => ChangeStatus::Added,
        (_, None) => ChangeStatus::Removed,
        _ => ChangeStatus::Matched,
    };
    let comparison = new.map(|new| {
        compare_function(old.map(|old| old.function), new.function, policy)
            .expect("comparison policy was validated")
    });
    if let Some(comparison) = &comparison {
        report.errors.extend(comparison.errors.iter().map(|error| {
            ComparisonError::MissingMeasurement {
                side: error.side,
                function: match error.side {
                    ComparisonSide::Base => old.expect("missing base measurement has a base"),
                    ComparisonSide::Candidate => location,
                },
                metric: error.metric,
            }
        }));
    }

    let mut old_rules = old.map(|old| health::review_limits(old.function, policy));
    for rule in health::review_limits(location.function, policy) {
        let before = old_rules
            .as_mut()
            .and_then(Iterator::next)
            .and_then(|rule| rule.value);
        let Some(limit) = rule.limit else { continue };
        report.changes.push(MetricChange {
            location,
            base_location: old,
            status,
            metric: rule.metric,
            before,
            after: new.and(rule.value),
            bound: rule.bound,
            limit,
            line: location.function.evidence_line(rule.metric),
            worsened: comparison.as_ref().is_some_and(|comparison| {
                comparison
                    .worsenings
                    .iter()
                    .any(|worsening| worsening.metric == rule.metric)
            }),
        });
    }
}

/// Compares touched functions using the policy shared by both scans.
/// For matched, added and removed functions, each enabled review limit contributes raw evidence, including equal values.
/// Untouched matches contribute only new or worsened CRAP violations.
/// Scan errors and candidates whose verdict depends on the match take precedence over worsening limits.
/// Other unresolved identities appear in `unmatched` with rows only for limits that always worsen.
pub fn compare_changes<'a>(
    base: Scan<'a>,
    candidate: Scan<'a>,
    edits: &[PathEdit<'_>],
) -> ChangeReport<'a> {
    compare_changes_with_separator(base, candidate, edits, std::path::MAIN_SEPARATOR)
}

fn initial_report<'a>(base: Scan<'a>, candidate: Scan<'a>) -> ChangeReport<'a> {
    ChangeReport {
        base_revision: base.revision,
        candidate_revision: candidate.revision,
        base_verdict: base.report.verdict,
        candidate_verdict: candidate.report.verdict,
        verdict: "unverified",
        errors: Vec::new(),
        unmatched: Vec::new(),
        changes: Vec::new(),
    }
}

fn map_unchanged_paths<'a>(
    old_files: &BTreeMap<Cow<'_, str>, &'a FileReport>,
    new_files: &BTreeMap<Cow<'_, str>, &'a FileReport>,
    old_seen: &BTreeSet<String>,
    mappings: &mut Vec<(&'a str, &'a str)>,
) {
    for (path, old) in old_files {
        if !old_seen.contains(path.as_ref())
            && let Some(new) = new_files.get(path)
            && old.path != new.path
        {
            mappings.push((old.path.as_str(), new.path.as_str()));
        }
    }
}

fn compare_changes_with_separator<'a>(
    base: Scan<'a>,
    candidate: Scan<'a>,
    edits: &[PathEdit<'_>],
    separator: char,
) -> ChangeReport<'a> {
    let mut report = initial_report(base, candidate);
    scan_errors(base, ComparisonSide::Base, &mut report.errors);
    scan_errors(candidate, ComparisonSide::Candidate, &mut report.errors);
    let scan_error_count = report.errors.len();
    let policy = &base.report.policy;
    for (field, compatible) in [
        (
            "scope",
            !base.scope.trim().is_empty() && base.scope == candidate.scope,
        ),
        (
            "engine",
            (base.report.engine, base.report.version)
                == (candidate.report.engine, candidate.report.version),
        ),
        (
            "model",
            base.report.health_model == candidate.report.health_model,
        ),
        (
            "policy",
            policy == &candidate.report.policy && policy.validate().is_ok(),
        ),
    ] {
        if !compatible {
            report.errors.push(ComparisonError::Incompatible { field });
        }
    }

    let old_files = index_files(base, ComparisonSide::Base, separator, &mut report.errors);
    let new_files = index_files(
        candidate,
        ComparisonSide::Candidate,
        separator,
        &mut report.errors,
    );
    let known_paths = old_files
        .keys()
        .chain(new_files.keys())
        .map(Cow::as_ref)
        .chain(
            edits
                .iter()
                .flat_map(|edit| [edit.old_path, edit.new_path].into_iter().flatten()),
        )
        .filter(|path| valid_relative_path(path, separator))
        .collect();
    let old_omitted = omitted_paths(base, &known_paths, separator);
    let new_omitted = omitted_paths(candidate, &known_paths, separator);
    let (mut touched_old, mut touched_new) = (HashSet::new(), HashSet::new());
    let mut mappings = Vec::new();
    let mut old_edits = BTreeMap::new();
    let mut new_edits = BTreeMap::new();
    let mut old_without_path_claim = BTreeSet::new();
    let mut new_without_path_claim = BTreeSet::new();
    let mut old_seen = BTreeSet::new();
    let mut new_seen = BTreeSet::new();
    let mut ordered: Vec<_> = edits.iter().collect();
    ordered.sort_by_key(|edit| (edit.old_path, edit.new_path, edit.hunks));
    for edit in ordered {
        let error_count = report.errors.len();
        let old = edit_file(
            edit.old_path,
            &old_files,
            &old_omitted,
            separator,
            &mut old_seen,
            ComparisonSide::Base,
            &mut report.errors,
        );
        let new = edit_file(
            edit.new_path,
            &new_files,
            &new_omitted,
            separator,
            &mut new_seen,
            ComparisonSide::Candidate,
            &mut report.errors,
        );
        if edit.old_path.is_none() && edit.new_path.is_none() {
            report
                .errors
                .push(edit_error(edit, "an edit needs at least one path"));
            continue;
        }
        if report.errors.len() != error_count {
            continue;
        }
        if old.is_some() != edit.old_path.is_some() || new.is_some() != edit.new_path.is_some() {
            if let Err(reason) = validate_hunk_sequence(
                edit,
                old.map(|file| file.lines)
                    .or(edit.old_path.is_none().then_some(0)),
                new.map(|file| file.lines)
                    .or(edit.new_path.is_none().then_some(0)),
            ) {
                report.errors.push(edit_error(edit, reason));
            }
            old_without_path_claim.extend(edit.old_path);
            new_without_path_claim.extend(edit.new_path);
            continue;
        }
        match touched_file_pair(old, new, edit.hunks) {
            Ok(selection) => {
                if let Err(reason) = validate_hunk_sequence(
                    edit,
                    Some(old.map_or(0, |file| file.lines)),
                    Some(new.map_or(0, |file| file.lines)),
                ) {
                    report.errors.push(edit_error(edit, reason));
                    continue;
                }
                touched_old.extend(selection.old.into_iter().map(std::ptr::from_ref));
                touched_new.extend(selection.new.into_iter().map(std::ptr::from_ref));
            }
            Err((side, error)) => {
                let path = match side {
                    ComparisonSide::Base => edit.old_path,
                    ComparisonSide::Candidate => edit.new_path,
                };
                report.errors.push(ComparisonError::Hunk {
                    side,
                    path: path.map(str::to_owned),
                    index: error.index,
                    reason: error.reason,
                });
                continue;
            }
        }
        if let Some(old) = old {
            old_edits.insert(
                old.path.as_str(),
                (edit, new.map(|file| file.path.as_str())),
            );
        }
        if let Some(new) = new {
            new_edits.insert(
                new.path.as_str(),
                (edit, old.map(|file| file.path.as_str())),
            );
        }
        match (old, new) {
            (Some(old), Some(new)) if old.path != new.path => {
                mappings.push((old.path.as_str(), new.path.as_str()));
                if edit.old_path != edit.new_path && old.language != new.language {
                    touched_old.extend(old.functions.iter().map(std::ptr::from_ref));
                    touched_new.extend(new.functions.iter().map(std::ptr::from_ref));
                }
            }
            (Some(_), None)
                if edit.old_path.is_some_and(|path| {
                    new_files.contains_key(path) || new_omitted.contains(path)
                }) =>
            {
                report.errors.push(edit_error(
                    edit,
                    "removed path exists in the candidate scan",
                ));
            }
            (None, Some(_))
                if edit.new_path.is_some_and(|path| {
                    old_files.contains_key(path) || old_omitted.contains(path)
                }) =>
            {
                report
                    .errors
                    .push(edit_error(edit, "added path exists in the base scan"));
            }
            _ => {}
        }
    }
    for (files, other, seen, other_seen, side) in [
        (
            &old_files,
            &new_files,
            &old_seen,
            &new_seen,
            ComparisonSide::Base,
        ),
        (
            &new_files,
            &old_files,
            &new_seen,
            &old_seen,
            ComparisonSide::Candidate,
        ),
    ] {
        for path in files
            .keys()
            .map(Cow::as_ref)
            .filter(|&path| !seen.contains(path))
        {
            if !other.contains_key(path) || other_seen.contains(path) {
                report.errors.push(ComparisonError::Path {
                    side,
                    path: path.into(),
                    reason: "path requires an explicit edit",
                });
            }
        }
    }

    if report.errors.len() != scan_error_count
        || base.revision.trim().is_empty()
        || candidate.revision.trim().is_empty()
    {
        return report;
    }
    if edits.is_empty() && policy.max_crap.is_none() {
        report.verdict = health::verdict(!report.errors.is_empty(), false);
        return report;
    }
    map_unchanged_paths(&old_files, &new_files, &old_seen, &mut mappings);
    let old = old_files
        .iter()
        .map(|(path, file)| (*file, !old_without_path_claim.contains(path.as_ref())));
    let new = new_files
        .iter()
        .map(|(path, file)| (*file, !new_without_path_claim.contains(path.as_ref())));
    let selection = Selection {
        touched_old,
        touched_new,
        old: &old_edits,
        new: &new_edits,
    };
    match_function_files(old, new, &mappings, Some(&selection), |pair, total| {
        collect_pair(&mut report, policy, &selection, pair, total);
    });
    report.changes.sort_by_cached_key(|row| {
        (
            comparison_path(row.location.path, separator),
            row.location.function.line,
            row.location.function.end,
            row.metric,
        )
    });
    report.verdict = health::verdict(
        !report.errors.is_empty(),
        report.changes.iter().any(|row| row.worsened),
    );
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cr004_windows_scan_paths() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("cost.ts"), "function cost() {}").unwrap();
        let mut report = crate::analyze(dir.path(), crate::Policy::default(), None).unwrap();
        report.files[0].path = r"src\cost.ts".into();
        let scan = Scan {
            revision: "same",
            scope: "repo",
            report: &report,
        };
        let compared = compare_changes_with_separator(scan, scan, &[], '\\');
        assert_eq!(compared.verdict, "continue", "{:?}", compared.errors);
        let edit = PathEdit {
            old_path: Some("src/cost.ts"),
            new_path: Some("src/cost.ts"),
            hunks: &[],
        };
        assert_eq!(
            compare_changes_with_separator(scan, scan, &[edit], '\\').verdict,
            "continue"
        );
        let native_edit = PathEdit {
            old_path: Some(r"src\cost.ts"),
            ..edit
        };
        assert_eq!(
            compare_changes_with_separator(scan, scan, &[native_edit], '\\').verdict,
            "unverified"
        );
        assert_eq!(
            compare_changes_with_separator(scan, scan, &[], '/').verdict,
            "continue"
        );
        assert_eq!(
            compare_changes_with_separator(scan, scan, &[edit], '/').verdict,
            "unverified"
        );
    }

    #[test]
    fn cr004_windows_nested_rename_with_omission() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.ts", "z.ts"] {
            std::fs::write(dir.path().join(name), "function cost(a, b, c, d, e) {}").unwrap();
        }
        let mut base = crate::analyze(dir.path(), crate::Policy::strict(), None).unwrap();
        let mut candidate = crate::analyze(dir.path(), crate::Policy::strict(), None).unwrap();
        for file in &mut base.files {
            file.path = format!(r"src\{}", file.path);
        }
        for file in &mut candidate.files {
            file.path = format!(r"lib\nested\{}", file.path);
        }
        candidate
            .errors
            .push(r"lib\broken.ts: parse error: missing token".into());
        candidate.verdict = "unverified";
        let base = Scan {
            revision: "base",
            scope: "repo",
            report: &base,
        };
        let candidate = Scan {
            revision: "candidate",
            scope: "repo",
            report: &candidate,
        };
        let hunk = |old, new| super::super::ChangedHunk {
            old: super::super::LineChange {
                start: 1,
                count: old,
            },
            new: super::super::LineChange {
                start: 1,
                count: new,
            },
        };
        let replace = [hunk(1, 1)];
        let add = [hunk(0, 1)];
        let mut edits = [
            PathEdit {
                old_path: Some("src/z.ts"),
                new_path: Some("lib/nested/z.ts"),
                hunks: &replace,
            },
            PathEdit {
                old_path: None,
                new_path: Some("lib/broken.ts"),
                hunks: &add,
            },
            PathEdit {
                old_path: Some("src/a.ts"),
                new_path: Some("lib/nested/a.ts"),
                hunks: &replace,
            },
        ];
        let forward = compare_changes_with_separator(base, candidate, &edits, '\\');
        edits.reverse();
        let reverse = compare_changes_with_separator(base, candidate, &edits, '\\');
        assert_eq!(forward.verdict, "unverified");
        assert!(matches!(
            forward.errors.as_slice(),
            [ComparisonError::Scan { .. }]
        ));
        let parameters = |report: &ChangeReport<'_>| {
            report
                .changes
                .iter()
                .filter(|row| row.metric == "parameters")
                .map(|row| row.location.path.to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            parameters(&forward),
            [r"lib\nested\a.ts", r"lib\nested\z.ts"]
        );
        assert_eq!(parameters(&forward), parameters(&reverse));
    }
}

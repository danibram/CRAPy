//! Purpose: Select functions that overlap changed lines on each side of a diff.
//! Invariants: Each side keeps its report order. Empty ranges select no functions.
//! Verify: cargo test --locked --test compare

use super::ComparisonSide;
use crate::{FileReport, Function};
use std::ops::RangeInclusive;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LineChange {
    /// The one-based first changed line. For a zero count, this is the line
    /// after the gap. A gap at EOF uses the file's line count plus one.
    pub start: usize,
    pub count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ChangedHunk {
    pub old: LineChange,
    pub new: LineChange,
}

#[derive(Debug)]
#[non_exhaustive]
pub struct TouchedFunctions<'a> {
    pub old: Vec<&'a Function>,
    pub new: Vec<&'a Function>,
}

/// Selects functions that overlap changed lines on each side of one file pair.
/// Each result follows its report's function order. Errors name the side and
/// one-based hunk number.
pub fn touched_functions<'a>(
    old: &'a FileReport,
    new: &'a FileReport,
    hunks: &[ChangedHunk],
) -> Result<TouchedFunctions<'a>, String> {
    touched_file_pair(Some(old), Some(new), hunks).map_err(|(side, error)| {
        let path = match side {
            ComparisonSide::Base => &old.path,
            ComparisonSide::Candidate => &new.path,
        };
        let label = match side {
            ComparisonSide::Base => "old",
            ComparisonSide::Candidate => "new",
        };
        format!(
            "{label} hunk {} in {path} has {}",
            error.index, error.reason
        )
    })
}

pub(super) struct InvalidRange {
    pub index: usize,
    pub reason: &'static str,
}

pub(super) fn touched_file_pair<'a>(
    old: Option<&'a FileReport>,
    new: Option<&'a FileReport>,
    hunks: &[ChangedHunk],
) -> Result<TouchedFunctions<'a>, (ComparisonSide, InvalidRange)> {
    let mut old_ranges = Vec::new();
    let mut new_ranges = Vec::new();
    for (index, hunk) in hunks.iter().enumerate() {
        for (side, file, change, ranges) in [
            (ComparisonSide::Base, old, hunk.old, &mut old_ranges),
            (ComparisonSide::Candidate, new, hunk.new, &mut new_ranges),
        ] {
            let range = change
                .inclusive_range(file.map_or(0, |file| file.lines))
                .map_err(|reason| {
                    (
                        side,
                        InvalidRange {
                            index: index + 1,
                            reason,
                        },
                    )
                })?;
            ranges.extend(range);
        }
    }
    Ok(TouchedFunctions {
        old: old.map_or_else(Vec::new, |file| overlapping_functions(file, &old_ranges)),
        new: new.map_or_else(Vec::new, |file| overlapping_functions(file, &new_ranges)),
    })
}

impl LineChange {
    fn inclusive_range(self, lines: usize) -> Result<Option<RangeInclusive<usize>>, &'static str> {
        let start = self.start;
        if start == 0 {
            return Err("a start of zero, but line positions are one-based");
        }
        if self.count == 0 {
            return if start - 1 <= lines {
                Ok(None)
            } else {
                Err("a gap outside the file")
            };
        }
        let end = start
            .checked_add(self.count - 1)
            .ok_or("a line range overflow")?;
        if end > lines {
            return Err("changed lines outside the file");
        }
        Ok(Some(start..=end))
    }
}

fn overlapping_functions<'a>(
    file: &'a FileReport,
    ranges: &[RangeInclusive<usize>],
) -> Vec<&'a Function> {
    file.functions
        .iter()
        .filter(|f| {
            ranges
                .iter()
                .any(|range| f.line <= *range.end() && *range.start() <= f.end)
        })
        .collect()
}

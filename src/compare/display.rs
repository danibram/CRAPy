//! Purpose: Explain why CRAPy could not compare two scans.
//! Invariants: Each ambiguity gives the full count and at most three locations.
//! Verify: cargo test --locked --test compare

use super::{ComparisonError, ComparisonSide, FunctionLocation, identity::named};
use std::fmt::{self, Display, Formatter};

impl ComparisonSide {
    fn label(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Candidate => "candidate",
        }
    }

    fn opposite(self) -> Self {
        match self {
            Self::Base => Self::Candidate,
            Self::Candidate => Self::Base,
        }
    }
}

fn subject(
    out: &mut Formatter<'_>,
    side: ComparisonSide,
    location: FunctionLocation<'_>,
) -> fmt::Result {
    let function = location.function;
    write!(out, "{}:{} The ", location.path, function.line)?;
    if named(&function.name) {
        write!(out, "function {}", function.name)?;
    } else {
        out.write_str("unnamed function")?;
    }
    write!(out, " in the {}", side.label())
}

fn edit(
    out: &mut Formatter<'_>,
    old: Option<&str>,
    new: Option<&str>,
    reason: &str,
) -> fmt::Result {
    match (old, new) {
        (Some(base), Some(candidate)) => write!(
            out,
            "Cannot compare {base} in the base with {candidate} in the candidate"
        )?,
        (Some(base), None) => write!(out, "Cannot verify the removal of {base} from the base")?,
        (None, Some(candidate)) => write!(
            out,
            "Cannot verify the addition of {candidate} to the candidate"
        )?,
        (None, None) => out.write_str("Cannot compare the edit")?,
    }
    write!(out, " because {reason}.")
}

fn ambiguity(
    out: &mut Formatter<'_>,
    side: ComparisonSide,
    function: FunctionLocation<'_>,
    candidates: &[FunctionLocation<'_>],
    total: usize,
) -> fmt::Result {
    subject(out, side, function)?;
    let matches = if total == 1 { "match" } else { "matches" };
    write!(
        out,
        " has {total} possible {matches} in the {}",
        side.opposite().label()
    )?;
    let mut separator = if total > 3 { ", including " } else { " at " };
    for site in candidates.iter().take(3) {
        write!(out, "{separator}{}:{}", site.path, site.function.line)?;
        separator = ", ";
    }
    out.write_str(".")
}

impl Display for ComparisonError<'_> {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incompatible { field } => {
                write!(
                    out,
                    "The base and candidate scans have incompatible {field} settings."
                )
            }
            Self::Scan { side, message } => {
                write!(out, "The {} scan reported \"{message}\".", side.label())
            }
            Self::Path { side, path, reason } => write!(
                out,
                "The {} scan rejected \"{path}\" with the error \"{reason}\".",
                side.label()
            ),
            Self::Edit {
                old_path,
                new_path,
                reason,
            } => edit(out, old_path.as_deref(), new_path.as_deref(), reason),
            Self::Hunk {
                side,
                path,
                index,
                reason,
            } => {
                let path = path.as_deref().unwrap_or("the missing file");
                write!(
                    out,
                    "Hunk {index} in {path} on the {} side has {reason}.",
                    side.label()
                )
            }
            Self::Ambiguous {
                side,
                function,
                candidates,
                total,
            } => ambiguity(out, *side, *function, candidates, *total),
            Self::MissingMeasurement {
                side,
                function,
                metric,
            } => {
                subject(out, *side, *function)?;
                write!(out, " has no {metric} measurement.")
            }
        }
    }
}

//! Purpose: Find the statements that account for a function's complexity and rank extractions.
//! Invariants: Only measured edits contribute. Hints never participate in a review decision.
//! Verify: cargo test --locked --test hints

mod blocks;
mod edits;
#[cfg(test)]
mod tests;
mod values;

use crate::{FileReport, Function, Policy, engine::Index};
use big_code_analysis::tree_sitter::Node;
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::BTreeSet;

#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct Hint {
    #[serde(skip)]
    pub(super) owner: crate::FunctionId,
    #[serde(skip)]
    pub(crate) function_index: usize,
    pub file: String,
    pub function: String,
    pub line: usize,
    pub end: usize,
    pub measures: Measures,
    pub hotspots: Vec<Hotspot>,
    pub extract: Option<Extract>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Measures {
    pub cognitive: usize,
    pub code_lines: usize,
    pub nesting: usize,
}

impl From<&Function> for Measures {
    fn from(f: &Function) -> Self {
        Self {
            cognitive: f.cognitive,
            code_lines: f.code_lines,
            nesting: f.nesting,
        }
    }
}

impl Measures {
    fn passes(self, policy: &Policy) -> bool {
        self.cognitive <= policy.cognitive
            && self.nesting <= policy.nesting
            && (self.code_lines <= policy.code_lines
                || self.cognitive < policy.code_lines_min_cognitive)
    }
}

#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct Hotspot {
    pub line: usize,
    pub end: usize,
    pub cognitive: usize,
}

#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct Extract {
    pub line: usize,
    pub end: usize,
    pub inputs: BTreeSet<String>,
    pub outputs: BTreeSet<String>,
    pub returns: bool,
    pub remaining: Measures,
    pub extracted: Measures,
    pub enough: bool,
}

pub(crate) fn collect(
    file: &FileReport,
    code: &str,
    index: &Index,
    policy: Option<&Policy>,
) -> Vec<Hint> {
    let Some(policy) = policy else {
        return Vec::new();
    };
    if !matches!(
        file.language.as_str(),
        "javascript"
            | "typescript"
            | "tsx"
            | "python"
            | "go"
            | "rust"
            | "java"
            | "csharp"
            | "c"
            | "cpp"
    ) {
        return Vec::new();
    }
    let mut hints = Vec::new();
    let Some(&first) = index.functions.front() else {
        return hints;
    };
    let mut path = edits::Path::new(first, &file.language);
    for (function_index, (f, &root)) in file.functions.iter().zip(&index.functions).enumerate() {
        let measures = Measures::from(f);
        if measures.passes(policy) {
            continue;
        }
        let mut hint = Hint {
            owner: f.id.clone(),
            function_index,
            file: file.path.clone(),
            function: f.name.clone(),
            line: f.line,
            end: f.end,
            measures,
            hotspots: Vec::new(),
            extract: None,
        };
        hint.inspect(&mut path, root, code, index, policy);
        hints.push(hint);
    }
    hints
}

impl Hint {
    fn record_hotspot(&mut self, block: Node, drop: usize) {
        if drop > 0 && drop * 5 >= self.measures.cognitive {
            self.hotspots.push(Hotspot {
                line: block.start_position().row + 1,
                end: block.end_position().row + 1,
                cognitive: drop,
            });
        }
    }

    fn inspect(
        &mut self,
        path: &mut edits::Path,
        root: Node,
        code: &str,
        index: &Index,
        policy: &Policy,
    ) {
        let python = path.language == "python";
        let Some(body) = root.child_by_field_name("body") else {
            return;
        };
        let blocks = blocks::candidates(body, index);
        if blocks.is_empty() {
            return;
        }
        let Some(source) = edits::isolate(path, self, root, code) else {
            return;
        };
        let mut candidates = Vec::new();
        for block in blocks {
            let Some((remaining, extracted)) = edits::measure(self, &source, body, block, python)
            else {
                continue;
            };
            let candidate = Candidate {
                block,
                remaining,
                extracted,
            };
            let drop = self.measures.cognitive.saturating_sub(remaining.cognitive);
            self.record_hotspot(block, drop);
            if candidate.worthwhile(self.measures, policy, drop) {
                candidates.push(candidate);
            }
        }
        self.hotspots = innermost(&self.hotspots);
        if candidates.is_empty() {
            return;
        }
        let bindings = values::bindings(root, code, index, python);
        let mut choices = Vec::new();
        for candidate in candidates {
            if let Some(choice) = candidate.proposal(&bindings, code, index, policy, path.language)
            {
                choices.push(choice);
            }
        }
        self.extract = choices.into_iter().min_by_key(Extract::rank);
    }
}

struct Candidate<'a> {
    block: Node<'a>,
    remaining: Measures,
    extracted: Measures,
}

impl Candidate<'_> {
    fn worthwhile(&self, original: Measures, policy: &Policy, drop: usize) -> bool {
        let substantial = self.extracted.cognitive >= 3
            && self.extracted.cognitive * 100 >= original.cognitive * 15;
        substantial && self.extracted.passes(policy) && (self.remaining.passes(policy) || drop >= 5)
    }

    fn proposal(
        &self,
        bindings: &[values::Binding],
        code: &str,
        index: &Index,
        policy: &Policy,
        language: &str,
    ) -> Option<Extract> {
        if blocks::starts_on_else_if(self.block) {
            return None;
        }
        let returns = blocks::returns(self.block, code, index)?;
        let (inputs, outputs) = values::interface(bindings, self.block, language)?;
        if inputs.len() > 6 || outputs.len() > 1 {
            return None;
        }
        Some(Extract {
            line: self.block.start_position().row + 1,
            end: self.block.end_position().row + 1,
            inputs,
            outputs,
            returns,
            remaining: self.remaining,
            extracted: self.extracted,
            enough: self.remaining.passes(policy),
        })
    }
}

impl Extract {
    fn rank(&self) -> (bool, usize, bool, usize, usize, usize) {
        (
            !self.enough,
            if self.enough {
                0
            } else {
                self.remaining.cognitive
            },
            self.returns,
            self.inputs.len() + 2 * self.outputs.len(),
            self.remaining.cognitive.max(self.extracted.cognitive),
            self.line,
        )
    }
}

impl Hotspot {
    fn rank(&self) -> (Reverse<usize>, usize) {
        (Reverse(self.cognitive), self.line)
    }

    fn contains_smaller(&self, spots: &[Hotspot]) -> bool {
        for other in spots {
            let smaller = (self.line, self.end) != (other.line, other.end);
            if smaller && self.line <= other.line && other.end <= self.end {
                return true;
            }
        }
        false
    }

    fn overlaps(&self, spots: &[Hotspot]) -> bool {
        for other in spots {
            if self.line <= other.end && other.line <= self.end {
                return true;
            }
        }
        false
    }
}

fn innermost(spots: &[Hotspot]) -> Vec<Hotspot> {
    let mut ranked = Vec::new();
    for spot in spots {
        if !spot.contains_smaller(spots) {
            ranked.push(Hotspot { ..*spot });
        }
    }
    ranked.sort_by_key(Hotspot::rank);
    let mut result = Vec::new();
    for spot in ranked {
        if !spot.overlaps(&result) {
            result.push(spot);
        }
        if result.len() == 3 {
            break;
        }
    }
    result
}

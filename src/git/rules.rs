use super::{Result, safe_path};
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

/// Code points HFS+ ignores when comparing names.
fn ignorable(c: char) -> bool {
    matches!(
        c,
        '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}'
    )
}

/// Whether a volume with case-insensitive or HFS+ lookup may resolve `name` to `canonical`.
fn same_rule(name: &OsStr, canonical: &OsStr) -> bool {
    if name.eq_ignore_ascii_case(canonical) {
        return true;
    }
    name.to_str().is_some_and(|name| {
        name.chars().any(ignorable)
            && name
                .chars()
                .filter(|&c| !ignorable(c))
                .collect::<String>()
                .eq_ignore_ascii_case(&canonical.to_string_lossy())
    })
}

pub(super) fn lookup_name(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?;
    [".gitignore", ".ignore"]
        .into_iter()
        .find(|rule| same_rule(name, OsStr::new(rule)))
}

pub(super) fn check_variant(
    path: &Path,
    canonical: &str,
    canonical_lookup: Option<&OsStr>,
    variant_lookup: Option<&OsStr>,
    temporary_loads_variant: bool,
) -> Result<bool> {
    let canonical = OsStr::new(canonical);
    let variant = path.file_name().ok_or("Missing rule name")?;
    if variant == canonical {
        return Ok(true);
    }

    let source_loads_variant = match (canonical_lookup, variant_lookup) {
        (Some(a), Some(b)) if a == b && same_rule(a, canonical) => true,
        (Some(a), Some(b)) if a == canonical && b == variant => false,
        (Some(a), None) if a == canonical => false,
        (None, Some(b)) if b == variant => false,
        _ => return Err(format!("Cannot establish source rule lookup for {path:?}")),
    };
    if source_loads_variant != temporary_loads_variant {
        return Err(format!(
            "Source and temporary rule lookup differ for {path:?}"
        ));
    }
    Ok(source_loads_variant)
}

pub(super) enum Entry<T> {
    Directory,
    Link(PathBuf),
    File(T),
    Unsupported,
}

pub(super) fn resolve<T>(
    rule: &Path,
    mut lookup: impl FnMut(&Path) -> Result<Entry<T>>,
) -> Result<T> {
    let mut pending = VecDeque::new();
    prepend(rule, &mut pending)?;
    let mut path = PathBuf::new();
    let mut links = 0;
    while let Some(part) = pending.pop_front() {
        if part == "." {
            continue;
        }
        if part == ".." {
            if !path.pop() {
                break;
            }
            continue;
        }
        path.push(part);
        safe_path(&path)?;
        match lookup(&path)? {
            Entry::Directory => {}
            Entry::Link(target) if links < 40 => {
                links += 1;
                path.pop();
                prepend(&target, &mut pending)?;
            }
            Entry::File(file) if pending.is_empty() => return Ok(file),
            _ => break,
        }
    }
    Err(format!("Cannot resolve snapshot rule {rule:?} at {path:?}"))
}

fn prepend(path: &Path, pending: &mut VecDeque<std::ffi::OsString>) -> Result<()> {
    if path.as_os_str().is_empty() {
        return Err("Empty snapshot rule target".into());
    }
    let raw = path.as_os_str().as_encoded_bytes();
    if raw.ends_with(b"/")
        || raw.ends_with(b"/.")
        || (cfg!(windows) && (raw.ends_with(b"\\") || raw.ends_with(b"\\.")))
    {
        pending.push_front(".".into());
    }
    for component in path.components().rev() {
        match component {
            Component::Normal(name) => pending.push_front(name.to_owned()),
            Component::ParentDir => pending.push_front("..".into()),
            Component::CurDir => {}
            _ => return Err(format!("Non-relative snapshot rule target {path:?}")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cr005_variant_lookup_requires_matching_evidence() {
        let canonical = OsStr::new(".ignore");
        let variant = OsStr::new(".IGNORE");
        for (lower, upper, source_loads) in [
            (None, Some(variant), Some(false)),
            (Some(canonical), None, Some(false)),
            (Some(canonical), Some(variant), Some(false)),
            (Some(variant), Some(variant), Some(true)),
            (Some(canonical), Some(canonical), Some(true)),
            (None, None, None),
        ] {
            for temporary_loads in [false, true] {
                let actual =
                    check_variant(Path::new(variant), ".ignore", lower, upper, temporary_loads);
                assert_eq!(
                    actual.ok(),
                    source_loads.filter(|&active| active == temporary_loads),
                    "{lower:?} {upper:?} {temporary_loads}"
                );
            }
        }
    }

    #[test]
    fn cr005_ignorable_code_points_name_rules() {
        assert_eq!(lookup_name(Path::new("a/.ig\u{200c}nore")), Some(".ignore"));
        assert_eq!(
            lookup_name(Path::new(".Git\u{feff}Ignore")),
            Some(".gitignore")
        );
        assert_eq!(lookup_name(Path::new(".ig\u{e9}nore")), None);
        let variant = OsStr::new(".ig\u{200c}nore");
        assert!(check_variant(Path::new(variant), ".ignore", None, None, true).is_err());
        assert_eq!(
            check_variant(
                Path::new(variant),
                ".ignore",
                Some(variant),
                Some(variant),
                true
            ),
            Ok(true)
        );
    }

    #[test]
    fn cr005_canonical_rule_needs_no_case_evidence() {
        for canonical in [".ignore", ".gitignore"] {
            assert_eq!(
                check_variant(Path::new(canonical), canonical, None, None, true),
                Ok(true)
            );
        }
    }
}

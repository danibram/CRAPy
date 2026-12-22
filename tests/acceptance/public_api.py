# Purpose: Check that every public Rust type is either a documented input or able to grow in a minor release.
# Invariants: Reads the public names from src/lib.rs and its public modules, so a new type cannot be forgotten.
# Verify: python3 -I tests/acceptance/public_api.py -v
"""List the public types and require #[non_exhaustive] on every result."""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
# Consumers write these as literals. They keep their fields throughout 1.x.
INPUTS = {"ChangedHunk", "LengthWarning", "LineChange", "PathEdit", "Policy", "Scan"}
# These enums already hold every case, so a match on them needs no wildcard.
COMPLETE = {"Bound", "ComparisonSide", "Measurement"}
TYPE = re.compile(r"^((?:#\[[^\n]*\]\n)*)pub (struct|enum) (\w+)[^\n]*\n(.*?)^}", re.M | re.S)


def types(text):
    """name to (can grow, has public contents) for each public type at the top level of a file."""
    return {name: ("#[non_exhaustive]" in marks, kind == "enum" or bool(re.search(r"^    pub \w", body, re.M)))
            for marks, kind, name, body in TYPE.findall(text)}


def public():
    root = (ROOT / "src/lib.rs").read_text()
    everything = {}
    for path in (ROOT / "src").rglob("*.rs"):
        everything |= types(path.read_text())
    found = types(root)
    for names in re.findall(r"^pub use [\w:]+::(?:\{(.*?)\}|(\w+));", root, re.M | re.S):
        for name in re.findall(r"\b[A-Z]\w+", "".join(names)):
            found[name] = everything[name]
    for module in re.findall(r"^pub mod (\w+);", root, re.M):
        found |= types((ROOT / f"src/{module}.rs").read_text())
    return found


class PublicApi(unittest.TestCase):
    def test_every_public_type_is_an_input_or_can_grow(self):
        found = public()
        self.assertGreaterEqual(len(found), 30)
        self.assertEqual({name for name, (grows, visible) in found.items() if visible and not grows}, INPUTS | COMPLETE)

    def test_a_type_without_the_mark_is_noticed(self):
        text = "#[derive(Debug)]\npub struct New<'a> {\n    pub field: &'a str,\n}\n\n#[non_exhaustive]\npub enum Kind {\n    One,\n}\n"
        self.assertEqual(types(text), {"New": (False, True), "Kind": (True, True)})

    def test_the_guide_covers_the_enums(self):
        text = (ROOT / "docs/migration.md").read_text()
        section = re.search(r"^## Update Rust matches\n(.*?)(?=^## )", text, re.M | re.S)[1]
        enums = re.findall(r"^pub enum (\w+)", "\n".join(p.read_text() for p in (ROOT / "src").rglob("*.rs")), re.M)
        growing = set(enums) & set(public()) - COMPLETE
        self.assertGreaterEqual(len(growing), 4)
        for name in growing:
            self.assertIn(f"`{name}`", section)
        for name in COMPLETE:
            self.assertIn(f"`{name}`", (ROOT / "docs/reference.md").read_text())


if __name__ == "__main__":
    unittest.main()

# Purpose: Check that an imported type is measured like a plain type name and keeps its dependency.
# Invariants: Standard library, Git and the built CLI only. Every repository is temporary.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr087_imports.py -v
"""Measure each form with an imported type and with a plain name in the same place."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"
GIT = ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "core.hooksPath=/dev/null", "-c", "protocol.file.allow=always"]


class Repository(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve() / "work"
        self.root.mkdir()
        self.git("init", "-q")

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path

    def git(self, *args, cwd=None):
        subprocess.run([*GIT, *args], cwd=cwd or self.root, check=True, capture_output=True)

    def commit(self):
        self.git("add", ".")
        self.git("commit", "-qm", "base")

    def crapy(self, *args, **options):
        return subprocess.run([CRAPY, *args], cwd=self.root, capture_output=True, text=True, **options)

    def report(self, *args):
        run = self.crapy(*args, "--json")
        return run.returncode, json.loads(run.stdout)


FORMS = {
    "call": "return f<T>(x);",
    "call without semicolon": "return f<T>(x)",
    "awaited call": "await f<T>(x);",
    "awaited call without semicolon": "return await f<T>(x)",
    "assigned awaited call": "const r = await f<T>(x); return r;",
    "space before the arguments": "await f<T> (x);",
    "no arguments": "return f<T>();",
    "member call": "await a.b<T>(x);",
    "leading comment": "await f</* c */ T>(x);",
    "trailing comment": "await f<T /* c */>(x);",
    "line breaks": "await f<\n T\n >(x);",
    "chained call": "await f<T>(x).then(y);",
    "two arguments": "await f<U, T>(x);",
    "nested argument": "await f<Array<T>>(x);",
    "new": "return new F<T>(x);",
    "as": "return f(x) as T;",
    "as unknown as": "return x as unknown as T;",
    "satisfies": "return f(x) satisfies T;",
    "annotation": "let v: T = x; return v;",
    "array": "const v: T[] = []; return v;",
    "union": "const v: T | null = x; return v;",
    "parameter": "return (v: T) => v;",
    "return type": "return f((): Promise<T> => x);",
    "keyof": "return f<keyof T>(x);",
    "list": "await Promise.all([f<T>(x), f<T>(y)]);",
    "object": "return { a: await f<T>(x), b: 1 };",
    "spread": "return { ...(await f<T>(x)), b: 1 };",
    "branches": "if (x) { return await f<T>(y); } else { return await f<T>(y); }",
}
TYPES = {
    "query": "typeof import('./m')",
    "member": "import('./m').Row",
    "generic member": "import('./m').Row<C>",
    "deep member": "import('./m').a.Row",
    "double quotes": 'typeof import("./m")',
}
FIELDS = ("calls", "fan_out", "identical_branches", "cognitive", "cyclomatic", "nesting", "parameters", "verdict")


class Imports(Repository):
    def scan(self, folder, files):
        for name, text in files.items():
            self.write(f"{folder}/{name}", text)
        run = subprocess.run([CRAPY, ".", "--json"], cwd=self.root / folder, capture_output=True, text=True)
        report = json.loads(run.stdout)
        return {file["path"]: file for file in report["files"]}, report["errors"]

    def test_an_imported_type_is_measured_like_a_name(self):
        plain, imported, labels = {}, {}, {}
        for form, code in FORMS.items():
            for label, text in TYPES.items():
                for extension in ("ts", "tsx"):
                    name = f"f{len(labels)}.{extension}"
                    labels[name] = (form, label, extension)
                    body = "async function t(x, y) { %s\n}\n"
                    plain[name] = body % code.replace("T", "Row")
                    imported[name] = body % code.replace("T", text)
        expected, errors = self.scan("plain", plain)
        self.assertEqual(errors, [])
        actual, errors = self.scan("imported", imported)
        for name, label in labels.items():
            with self.subTest(label=label, code=imported[name]):
                self.assertEqual([error for error in errors if error.startswith(name + ":")], [])
                self.assertEqual(actual[name]["imports"], ["./m"])
                pairs = zip(expected[name]["functions"], actual[name]["functions"], strict=True)
                for old, new in pairs:
                    self.assertEqual({key: old[key] for key in FIELDS if key in old}, {key: new[key] for key in FIELDS if key in new})

    def test_types_outside_functions_keep_the_dependency(self):
        for code in ("type A = import('./m').Row<C>;", "interface A { run(x: import('./m').Row<C>): void }", "declare const a: typeof import('./m');", "class A { b?: import('./m').Row; }", "export const a = f<typeof import('./m')>(1);"):
            with self.subTest(code=code):
                files, errors = self.scan("outside", {"a.ts": code + "\nfunction f() {}\n"})
                self.assertEqual((errors, files["a.ts"]["imports"]), ([], ["./m"]))

    def test_an_exported_import_does_not_stop_the_others(self):
        code = "export import X = require('./x');\nasync function f(x) {\n  await one<import('./m').T>(x);\n  await two<import('./m').T>(x);\n}\n"
        files, errors = self.scan("mixed", {"a.ts": code})
        self.assertEqual((errors, files["a.ts"]["imports"]), ([], ["./m", "./x"]))
        self.assertEqual([(f["calls"], f["fan_out"]) for f in files["a.ts"]["functions"]], [(2, 2)])

    def test_a_runtime_import_is_still_a_call(self):
        cases = {"await import('./m')": (1, []), "(await import('./m')).Row": (1, []), "import('./m').then(y)": (2, []), "x < f(import('./m'))": (2, []), "[import('./m'), import('./n')]": (2, []), "{ a: import('./m') }.a": (1, []), "x ? import('./m') : y": (1, [])}
        for code, expected in cases.items():
            with self.subTest(code=code):
                files, errors = self.scan("runtime", {"a.ts": f"async function t(x, y) {{ return ({code}); }}\n"})
                self.assertEqual(errors, [])
                self.assertEqual((files["a.ts"]["functions"][0]["calls"], files["a.ts"]["imports"]), expected)

    def test_a_runtime_import_beside_an_imported_type(self):
        code = "async function t(x) { const m = await import('./r'); return m.f<typeof import('./m')>(x); }\n"
        files, errors = self.scan("both", {"a.ts": code})
        self.assertEqual((errors, files["a.ts"]["imports"]), ([], ["./m"]))
        self.assertEqual(files["a.ts"]["functions"][0]["calls"], 2)

    def test_an_import_type_needs_one_module_name(self):
        for text in ("typeof import()", "typeof import('./m', './n')", "typeof import(x)", "import<T>('./m').Row"):
            for call in ("return await f<%s>(x);", "return f<%s>(x)", "return f<%s>();"):
                with self.subTest(code=call % text):
                    _, errors = self.scan("invalid", {"a.ts": f"async function t(x) {{ {call % text}\n}}\n"})
                    self.assertTrue(any(error.startswith("a.ts:") for error in errors), errors)


if __name__ == "__main__":
    unittest.main()

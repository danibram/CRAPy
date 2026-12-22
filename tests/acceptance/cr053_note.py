import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


class Record(unittest.TestCase):
    def test_the_note_says_when_the_projects_were_reserved(self):
        note = (ROOT / "research/release-confirmation.md").read_text()
        sentence = next(line for line in note.splitlines() if "reserved ten projects" in line)
        self.assertIn("rules.md", sentence)
        self.assertIn("near-clones.md", sentence)
        self.assertNotIn("recalibration.md", sentence)

    def test_the_confirmation_still_replays(self):
        run = subprocess.run([sys.executable, "-I", ROOT / "tests/acceptance/cr053.py"], capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stderr)


if __name__ == "__main__":
    unittest.main()

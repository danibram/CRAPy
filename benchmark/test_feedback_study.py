# Purpose: Check the twelve tasks that count in E8 with the same rules as the pilot.
# Invariants: No task repeats a pilot task or another task's function name.
# Verify: python3 -m unittest discover -s benchmark -p test_feedback_study.py

import json
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from test_feedback_pilot import TaskChecks  # noqa: E402


class StudyTasks(TaskChecks, unittest.TestCase):
    folder = "study"
    languages = {"python": 6, "typescript": 6}

    def test_no_task_repeats_another(self):
        tasks = [json.loads(p.read_text()) for p in (HERE / "feedback-tasks").glob("*/*/task.json")]
        self.assertEqual(len({t["function"] for t in tasks}), len(tasks))
        self.assertEqual(len({t["request"] for t in tasks}), len(tasks))


if __name__ == "__main__":
    unittest.main()

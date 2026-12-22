# Purpose: Check headings, paragraphs and fenced code in editorial notes.
# Invariants: One newline separates adjacent HTML blocks.
# Verify: python3 -m unittest

import unittest

from markup import render


class RenderTests(unittest.TestCase):
    def test_paragraphs_and_blank_lines(self):
        self.assertEqual(render(["  a ", " b & c", " ", "", "d"]), "<p>a b &amp; c</p>\n<p>d</p>")
        self.assertEqual(render([]), "")

    def test_heading_levels_and_rule(self):
        self.assertEqual(
            render(["# A < B", "text", "---", "## C ", "### D"]),
            "<h1>A &lt; B</h1>\n<p>text</p>\n<hr>\n<h2>C</h2>\n<p>### D</p>",
        )

    def test_code_and_unclosed_fence(self):
        self.assertEqual(
            render(["a", "~~~", "  # tag", "", "<b>", "~~~", "b", "~~~", "---"]),
            "<p>a</p>\n<pre>  # tag\n\n&lt;b&gt;</pre>\n<p>b</p>\n<pre>---</pre>",
        )

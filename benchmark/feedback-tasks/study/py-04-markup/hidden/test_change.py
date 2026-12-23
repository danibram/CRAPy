# Purpose: Check quotation blocks in editorial notes.
# Invariants: Only a marker in column one starts a quotation.
# Verify: python3 -m unittest

import unittest

from markup import render


class QuoteTests(unittest.TestCase):
    def test_adjacent_paragraphs_and_final_quote(self):
        self.assertEqual(
            render(["intro", "> hello", "> world", "after", "> bye"]),
            "<p>intro</p>\n<blockquote>hello<br>world</blockquote>"
            "\n<p>after</p>\n<blockquote>bye</blockquote>",
        )

    def test_empty_lines_and_spaces(self):
        self.assertEqual(
            render([">", ">   indented  ", "> ", "", ">"]),
            "<blockquote><br>  indented  <br></blockquote>\n<blockquote></blockquote>",
        )

    def test_literal_markup_and_escaping(self):
        self.assertEqual(
            render(["> # title", "> > <a> & \"b\"", "> ~~~", "---", "> end", "## C"]),
            "<blockquote># title<br>&gt; &lt;a&gt; &amp; &quot;b&quot;<br>~~~</blockquote>"
            "\n<hr>\n<blockquote>end</blockquote>\n<h2>C</h2>",
        )

    def test_marker_lookalikes_end_a_run(self):
        self.assertEqual(
            render(["> start", ">word", " > indented", ">\ttab", "> next"]),
            "<blockquote>start</blockquote>\n<p>&gt;word &gt; indented &gt;\ttab</p>"
            "\n<blockquote>next</blockquote>",
        )

    def test_fences_end_quotes_and_protect_contents(self):
        self.assertEqual(
            render(["> before", "~~~", "> literal", "~~~", "> after", "~~~", ">"]),
            "<blockquote>before</blockquote>\n<pre>&gt; literal</pre>"
            "\n<blockquote>after</blockquote>\n<pre>&gt;</pre>",
        )

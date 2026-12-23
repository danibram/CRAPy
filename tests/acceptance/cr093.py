# Purpose: Proof that the files agents read on crapy.konae.app agree with the repository and with each other.
# Invariants: Standard library only; never opens a network connection.
# Verify: python3 -I tests/acceptance/cr093.py -v
"""Check the site's Markdown, Skill, catalogs, robots.txt and structured data."""

import hashlib
import json
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PUBLIC = ROOT / "site/public"
HOME = "https://crapy.konae.app/"
AGENTS = ("GPTBot", "ClaudeBot", "CCBot", "Google-Extended", "ChatGPT-User", "Claude-User", "PerplexityBot")


def read(name):
    return (PUBLIC / name).read_text()


class Site(unittest.TestCase):
    def test_the_published_skill_is_the_one_in_the_repository(self):
        skill = (PUBLIC / "discovery/agent-skills/crapy/SKILL.md").read_bytes()
        self.assertEqual(skill, (ROOT / "examples/agents/SKILL.md").read_bytes())
        entry, = json.loads(read("discovery/agent-skills/index.json"))["skills"]
        self.assertEqual(entry["digest"], "sha256:" + hashlib.sha256(skill).hexdigest())
        self.assertIn(f"description: {entry['description']}\n", skill.decode())

    def test_every_link_to_the_site_or_the_repository_has_a_file(self):
        for path in PUBLIC.rglob("*"):
            if path.suffix not in {".md", ".txt", ".json", ".xml"}:
                continue
            text = path.read_text()
            for name in re.findall(re.escape(HOME) + r"([\w./-]*)", text):
                self.assertTrue(not name or (PUBLIC / name).is_file(), f"{path.name}: {name}")
            for name in re.findall(r"danibram/CRAPy/(?:blob/|tree/)?main/([\w./-]+)", text):
                self.assertTrue((ROOT / name).exists(), f"{path.name}: {name}")

    def test_robots_admits_agents_and_names_the_sitemap(self):
        robots = read("robots.txt")
        self.assertNotIn("Disallow", robots)
        for agent in AGENTS:
            self.assertIn(f"User-agent: {agent}\n", robots)
        self.assertIn(f"Sitemap: {HOME}sitemap.xml", robots)

    def test_the_page_points_agents_to_its_markdown_and_describes_the_app(self):
        page = (ROOT / "site/index.html").read_text()
        self.assertIn('<link rel="alternate" type="text/markdown" href="index.md"', page)
        self.assertIn(f'<link rel="canonical" href="{HOME}">', page)
        data = json.loads(re.search(r'<script type="application/ld\+json">(.*?)</script>', page)[1])
        self.assertEqual({item["@type"] for item in data["@graph"]}, {"SoftwareApplication", "SoftwareSourceCode"})

    def test_the_markdown_home_repeats_the_figures_on_the_page(self):
        page = (ROOT / "site/index.html").read_text()
        home = read("index.md")
        for number in ("0 of 36", "12 of 12", "13 of 36", "$0.08", "$0.10", "76 and 73 of every 100"):
            self.assertIn(number, page)
            self.assertIn(number, home)
        for field in ("title", "description", "canonical_url", "last_updated"):
            self.assertRegex(home, rf"(?m)^{field}: \S")
        date = re.search(r"(?m)^last_updated: (\S+)$", home)[1]
        self.assertIn(f"<lastmod>{date}</lastmod>", read("sitemap.xml"))


if __name__ == "__main__":
    unittest.main()

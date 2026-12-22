# Purpose: Render editorial notes as HTML blocks.
# Invariants: Each input string holds one line without its line ending.
# Verify: python3 -m unittest

from html import escape
from itertools import takewhile


def _paragraph(lines: list[str]) -> str:
    return "<p>" + escape(" ".join(lines)) + "</p>"


def _pre(lines: list[str]) -> str:
    return "<pre>" + escape("\n".join(lines)) + "</pre>"


def _separator(line: str) -> str | None:
    if line == "---":
        return "<hr>"
    if line.startswith("# "):
        return f"<h1>{escape(line[2:].strip())}</h1>"
    if line.startswith("## "):
        return f"<h2>{escape(line[3:].strip())}</h2>"
    if not line.strip():
        return ""
    return None


def _prose(lines: list[str]) -> str:
    if _quoted(lines[0]):
        body = "<br>".join(escape(line[2:]) for line in lines)
        return f"<blockquote>{body}</blockquote>"
    return _paragraph([line.strip() for line in lines])


def _quoted(line: str) -> bool:
    return line == ">" or line.startswith("> ")


def render(lines: list[str]) -> str:
    blocks = []
    prose = []
    source = iter(lines)
    for line in source:
        separator = _separator(line)
        if prose and (
            separator is not None or line == "~~~" or _quoted(line) != _quoted(prose[-1])
        ):
            blocks.append(_prose(prose))
            prose = []

        if line == "~~~":
            code = takewhile(lambda text: text != "~~~", source)
            blocks.append(_pre(list(code)))
        elif separator is None:
            prose.append(line)
        elif separator:
            blocks.append(separator)

    if prose:
        blocks.append(_prose(prose))
    return "\n".join(blocks)

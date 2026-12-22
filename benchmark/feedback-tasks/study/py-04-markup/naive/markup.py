# Purpose: Render editorial notes as HTML blocks.
# Invariants: Each input string holds one line without its line ending.
# Verify: python3 -m unittest

from html import escape


def _paragraph(lines: list[str]) -> str:
    return "<p>" + escape(" ".join(lines)) + "</p>"


def _pre(lines: list[str]) -> str:
    return "<pre>" + escape("\n".join(lines)) + "</pre>"


def render(lines: list[str]) -> str:
    blocks = []
    paragraph = []
    quote = []
    code = None
    for line in lines:
        if code is None and (line == ">" or line.startswith("> ")):
            if paragraph:
                blocks.append(_paragraph(paragraph))
                paragraph = []
            quote.append(escape(line[2:]))
            continue
        if quote:
            blocks.append("<blockquote>" + "<br>".join(quote) + "</blockquote>")
            quote = []

        if line == "~~~":
            if code is None:
                if paragraph:
                    blocks.append(_paragraph(paragraph))
                    paragraph = []
                code = []
            else:
                blocks.append(_pre(code))
                code = None
            continue
        if code is not None:
            code.append(line)
            continue

        if line.startswith("# ") or line.startswith("## ") or line == "---" or not line.strip():
            if paragraph:
                blocks.append(_paragraph(paragraph))
                paragraph = []
            if line == "---":
                blocks.append("<hr>")
            elif line.startswith("# "):
                blocks.append(f"<h1>{escape(line[2:].strip())}</h1>")
            elif line.startswith("## "):
                blocks.append(f"<h2>{escape(line[3:].strip())}</h2>")
        else:
            paragraph.append(line.strip())

    if code is not None:
        blocks.append(_pre(code))
    if paragraph:
        blocks.append(_paragraph(paragraph))
    if quote:
        blocks.append("<blockquote>" + "<br>".join(quote) + "</blockquote>")
    return "\n".join(blocks)

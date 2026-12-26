"""Takes the text of a scientific article from its XML, to check the conversion of its PDF file.

Usage: ``python jats_answer.py ARTICLE.xml ANSWER.json``. The answer has the same shape as the ones
of ``pdf_set.py``. It has the title, the abstract and the body. It has no formulas and no tables.
"""

import argparse
import json
import re
import xml.etree.ElementTree as ET
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Literal

HEADINGS = {"title", "article-title"}
PARAGRAPHS = {"p"}
SKIPPED = {
    "inline-formula",
    "disp-formula",
    "disp-formula-group",
    "table-wrap",
    "table-wrap-group",
    "supplementary-material",
    "fn",
    "media",
}


@dataclass
class Block:
    """A part of the article."""

    kind: Literal["heading", "paragraph", "caption"]
    text: str
    note: str = ""


def local(element: ET.Element) -> str:
    """Return the name of an element without its namespace."""
    return element.tag.rpartition("}")[2] if isinstance(element.tag, str) else ""


def flat(element: ET.Element) -> str:
    """Return the text of an element without the parts that the answer does not have."""
    parts = [element.text or ""]
    for child in element:
        if local(child) not in SKIPPED | {"fig", "fig-group", "list"}:
            parts.append(flat(child))
        parts.append(child.tail or "")
    return "".join(parts)


def one_line(text: str) -> str:
    """Return a text with single spaces."""
    return re.sub(r"\s+", " ", text).strip()


def walk(element: ET.Element, label: str = "") -> list[Block]:
    """Return the blocks of an element in the order of the file."""
    name = local(element)
    if name in SKIPPED:
        return []
    if name in {"fig", "fig-group"}:
        captions = [one_line(flat(caption)) for caption in element.iter() if is_caption(caption)]
        return [Block("caption", text) for text in captions if text]
    if name in HEADINGS:
        text = one_line(f"{label} {flat(element)}")
        return [Block("heading", text)] if text else []
    inside: list[Block] = []
    if name in PARAGRAPHS:
        text = one_line(flat(element))
        inside = [Block("paragraph", text)] if text else []
        nested = [child for child in element if local(child) in {"fig", "fig-group", "list"}]
    else:
        nested = list(element)
    own_label = next((one_line(flat(child)) for child in element if local(child) == "label"), "")
    for child in nested:
        inside += walk(child, own_label)
    return inside


def is_caption(element: ET.Element) -> bool:
    """Tell whether an element is the text under a picture."""
    return local(element) == "caption"


def answer(path: Path) -> dict[str, object]:
    """Return the answer of an article.

    Parameters
    ----------
    path : Path
        The XML file of the article, in the JATS format.

    Returns
    -------
    dict[str, object]
        The blocks and what repeats, which is not known.
    """
    # A few articles that a person chose for the measurement, never a file of the app.
    root = ET.parse(path).getroot()  # noqa: S314
    blocks: list[Block] = []
    for place in ("front/article-meta/title-group/article-title", "front/article-meta/abstract"):
        for element in root.findall(place)[:1]:
            blocks += walk(element)
    for body in root.findall("body"):
        blocks += walk(body)
    return {"columns": 0, "repeated": "", "blocks": [asdict(block) for block in blocks]}


def main() -> None:
    """Read the arguments and write the answer."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("article", type=Path)
    parser.add_argument("output", type=Path)
    arguments = parser.parse_args()
    result = answer(arguments.article)
    arguments.output.write_text(json.dumps(result, ensure_ascii=False, indent=1), encoding="utf-8")


if __name__ == "__main__":
    main()

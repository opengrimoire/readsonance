"""Makes PDF files with a known answer from public domain EPUB files.

Usage: ``uv run --group pdf python pdf_set.py BOOKS_FOLDER OUTPUT_FOLDER``. The cases are in
``tools/lab/data/pdf-set.json``. Each case gives ``NAME.pdf`` and ``NAME.json``. The second file has
the blocks of the source in their order, and the texts that repeat on each page.
"""

import argparse
import html
import io
import json
import posixpath
import re
import xml.etree.ElementTree as ET
import zipfile
from collections.abc import Iterator
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Literal

import typst
import weasyprint
from PIL import Image, ImageDraw

CASES = Path(__file__).parents[1] / "data" / "pdf-set.json"
TEMPLATE = Path(__file__).with_name("pdf_set.typ")
XHTML = "{http://www.w3.org/1999/xhtml}"
CONTAINER = "{urn:oasis:names:tc:opendocument:xmlns:container}"
PACKAGE = "{http://www.idpf.org/2007/opf}"
HEADINGS = {"h1": 1, "h2": 2, "h3": 3, "h4": 4}
EMPHASIS = {"i", "em", "cite"}
STRONG = {"b", "strong"}
SKIPPED = {"script", "style", "sup", "table", "ul", "ol", "nav"}
# Words that a note or a paragraph needs, so that each one is a real sentence.
NOTE_WORDS = (8, 60)

Kind = Literal["heading", "paragraph", "picture", "caption"]
Style = Literal["", "italic", "bold"]


@dataclass
class Run:
    """A piece of text with one style."""

    text: str
    style: Style = ""


@dataclass
class Block:
    """A part of the page flow. A note belongs to the end of its paragraph."""

    kind: Kind
    runs: list[Run] = field(default_factory=list)
    level: int = 0
    note: str = ""
    picture: str = ""

    @property
    def text(self) -> str:
        """The text of the block without styles."""
        return "".join(run.text for run in self.runs)


@dataclass(frozen=True)
class Layout:
    """How a case looks. Lengths are in points and pages in millimetres."""

    engine: Literal["typst", "weasyprint"]
    page: tuple[float, float]
    margin: tuple[float, float]
    font: str
    size: float
    columns: int = 1
    leading: float = 0.65
    paragraphs: Literal["indent", "space"] = "indent"
    justify: bool = True
    hyphenate: bool = True
    header: Literal["none", "title", "running"] = "none"
    number: Literal["none", "bottom", "top"] = "bottom"
    heading: Literal["large", "bold", "capitals"] = "large"
    chapter_page: bool = False
    drop_capitals: bool = False
    notes_every: int = 0
    pictures_every: int = 0


@dataclass(frozen=True)
class Case:
    """One PDF file of the set."""

    name: str
    part: Literal["dev", "test"]
    book: str
    language: str
    skip: int
    words: int
    layout: Layout


def read_cases(path: Path) -> list[Case]:
    """Read the cases of the set.

    Parameters
    ----------
    path : Path
        JSON file with a list of cases.

    Returns
    -------
    list of Case
        The cases, in the order of the file.
    """
    cases = []
    for case in json.loads(path.read_text()):
        layout = case.pop("layout")
        page, margin = tuple(layout.pop("page")), tuple(layout.pop("margin"))
        cases.append(Case(**case, layout=Layout(page=page, margin=margin, **layout)))
    return cases


def _runs(element: ET.Element, style: Style = "") -> Iterator[Run]:
    name = element.tag.removeprefix(XHTML)
    if name in SKIPPED or "pageno" in element.get("class", ""):
        return
    if name == "br":
        yield Run(" ", style)
    if name in EMPHASIS:
        style = "italic"
    elif name in STRONG:
        style = "bold"
    if element.text:
        yield Run(element.text, style)
    for child in element:
        yield from _runs(child, style)
        if child.tail:
            yield Run(child.tail, style)


def _joined(element: ET.Element) -> list[Run]:
    """Join the runs with the same style, with one space between words."""
    runs: list[Run] = []
    for run in _runs(element):
        text = re.sub(r"\s+", " ", run.text)
        if runs and runs[-1].text.endswith(" "):
            text = text.removeprefix(" ")
        if not runs:
            text = text.removeprefix(" ")
        if not text:
            continue
        if runs and runs[-1].style == run.style:
            runs[-1].text += text
        else:
            runs.append(Run(text, run.style))
    if runs:
        runs[-1].text = runs[-1].text.rstrip()
    return [run for run in runs if run.text]


def _pages(book: zipfile.ZipFile) -> Iterator[ET.Element]:
    """Give the pages of an EPUB in reading order."""
    container = ET.fromstring(book.read("META-INF/container.xml"))  # noqa: S314
    package_name = next(container.iter(f"{CONTAINER}rootfile")).attrib["full-path"]
    package = ET.fromstring(book.read(package_name))  # noqa: S314
    items = {item.attrib["id"]: item.attrib["href"] for item in package.iter(f"{PACKAGE}item")}
    for reference in package.iter(f"{PACKAGE}itemref"):
        name = posixpath.join(posixpath.dirname(package_name), items[reference.attrib["idref"]])
        yield ET.fromstring(book.read(name))  # noqa: S314


def read_blocks(path: Path) -> list[Block]:
    """Read the headings and paragraphs of an EPUB from Project Gutenberg.

    Parameters
    ----------
    path : Path
        The EPUB file.

    Returns
    -------
    list of Block
        The blocks, without the parts that Project Gutenberg adds.
    """
    blocks = []
    with zipfile.ZipFile(path) as book:
        for page in _pages(book):
            added = {
                id(inner)
                for section in page.iter()
                if section.get("id", "").startswith("pg-")
                for inner in section.iter()
            }
            for element in page.iter():
                name = element.tag.removeprefix(XHTML) if isinstance(element.tag, str) else ""
                if id(element) in added or (name != "p" and name not in HEADINGS):
                    continue
                runs = _joined(element)
                if runs:
                    kind: Kind = "paragraph" if name == "p" else "heading"
                    blocks.append(Block(kind, runs, HEADINGS.get(name, 0)))
    return blocks


def _count(text: str) -> int:
    return len(re.findall(r"\w+", text))


def choose_blocks(blocks: list[Block], case: Case) -> list[Block]:
    """Take the part of a book for a case, and add its notes and pictures.

    The texts of the notes come from a later part of the same book.

    Parameters
    ----------
    blocks : list of Block
        All blocks of the book.
    case : Case
        It gives the number of headings to leave out, and the number of words.

    Returns
    -------
    list of Block
        The blocks of the PDF file, in their order.
    """
    starts = [index for index, block in enumerate(blocks) if block.kind == "heading"]
    rest = blocks[starts[case.skip] :]
    chosen: list[Block] = []
    words = 0
    while words < case.words and len(chosen) < len(rest):
        block = rest[len(chosen)]
        words += _count(block.text)
        chosen.append(block)
    later = rest[len(chosen) :] or blocks[: starts[case.skip]]
    low, high = NOTE_WORDS
    notes = iter([block.text for block in later if low <= _count(block.text) <= high])
    result = []
    paragraphs = 0
    layout = case.layout
    for block in chosen:
        result.append(block)
        if block.kind != "paragraph":
            continue
        paragraphs += 1
        if layout.notes_every and paragraphs % layout.notes_every == 0:
            block.note = next(notes, "")
        if layout.pictures_every and paragraphs % layout.pictures_every == 0:
            number = paragraphs // layout.pictures_every
            result.append(Block("picture", picture=f"picture-{number}.png"))
            result.append(Block("caption", [Run(f"Figure {number}. {next(notes, '')}")]))
    return result


def draw_picture(number: int) -> bytes:
    """Draw a simple picture that is different for each number.

    Parameters
    ----------
    number : int
        It changes the colors and the place of the shapes.

    Returns
    -------
    bytes
        A PNG file.
    """
    picture = Image.new("RGB", (480, 300), (230, 225, 210))
    draw = ImageDraw.Draw(picture)
    for step in range(12):
        left = (step * 53 + number * 31) % 420
        top = (step * 37 + number * 17) % 240
        color = ((step * 40 + number * 60) % 256, (step * 25) % 256, 120)
        draw.ellipse((left, top, left + 60, top + 60), fill=color)
    file = io.BytesIO()
    picture.save(file, "PNG")
    return file.getvalue()


def render_typst(case: Case, title: str, blocks: list[Block], folder: Path) -> bytes:
    """Render a case with Typst.

    Parameters
    ----------
    case : Case
        The case, with its layout.
    title : str
        The title of the book, for the headers.
    blocks : list of Block
        The content.
    folder : Path
        A folder with the pictures. The template and its data go there too.

    Returns
    -------
    bytes
        The PDF file.
    """
    data = {
        "title": title,
        "language": case.language,
        "layout": asdict(case.layout),
        "blocks": [asdict(block) for block in blocks],
    }
    (folder / "data.json").write_text(json.dumps(data, ensure_ascii=False))
    (folder / "main.typ").write_text(TEMPLATE.read_text())
    result = typst.compile(folder / "main.typ", root=folder)
    if not isinstance(result, bytes):
        raise TypeError("Typst did not give one PDF file")
    return result


def _markup(block: Block, has_drop_capital: bool = False) -> str:
    names = {"italic": "i", "bold": "b"}
    parts = []
    for run in block.runs:
        text = html.escape(run.text)
        parts.append(f"<{names[run.style]}>{text}</{names[run.style]}>" if run.style else text)
    if has_drop_capital:
        first = block.runs[0].text
        parts[0] = f'<span class="drop">{first[0]}</span>{html.escape(first[1:])}'
    inner = "".join(parts)
    if block.kind == "picture":
        return f'<img src="{block.picture}" alt="">'
    if block.kind == "caption":
        return f'<p class="caption">{inner}</p>'
    if block.kind == "heading":
        return f"<h{block.level}>{inner}</h{block.level}>"
    note = f'<span class="note">{html.escape(block.note)}</span>' if block.note else ""
    return f"<p>{inner}{note}</p>"


def _style(layout: Layout, title: str) -> str:
    text = json.dumps(title, ensure_ascii=False)
    width, height = layout.page
    top, side = layout.margin
    boxes = {
        "none": "",
        "title": f"@top-center {{ content: {text}; font-size: 80% }}",
        "running": "@top-center { content: string(chapter); font-size: 80%; font-style: italic }",
    }[layout.header]
    number = {
        "none": "",
        "bottom": "@bottom-center { content: counter(page); font-size: 80% }",
        "top": "@top-right { content: counter(page); font-size: 80% }",
    }[layout.number]
    align = "justify" if layout.justify else "left"
    space = "0.8em" if layout.paragraphs == "space" else "0"
    indent = "0" if layout.paragraphs == "space" else "1.4em"
    heading = {
        "large": "font-size: 150%; font-weight: normal; text-align: center",
        "bold": "font-size: 100%; font-weight: bold",
        "capitals": "font-size: 110%; font-weight: normal; text-transform: uppercase",
    }[layout.heading]
    return f"""
    @page {{ size: {width}mm {height}mm; margin: {top}mm {side}mm; {boxes} {number}
      @footnote {{ border-top: 0.5pt solid; padding-top: 3pt }} }}
    html {{ font: {layout.size}pt/{1 + layout.leading / 1.5} "{layout.font}" }}
    body {{ margin: 0; columns: {layout.columns}; column-gap: 6mm; text-align: {align};
      hyphens: {"auto" if layout.hyphenate else "manual"} }}
    p {{ margin: 0 0 {space}; text-indent: {indent}; orphans: 2; widows: 2 }}
    h1, h2, h3, h4 {{ {heading}; margin: 1.6em 0 0.8em; string-set: chapter content();
      break-after: avoid; break-before: {"page" if layout.chapter_page else "auto"} }}
    h1:first-child, h2:first-child {{ break-before: auto }}
    :is(h1, h2, h3) + p {{ text-indent: 0 }}
    .drop {{ float: left; font-size: 3em; line-height: 0.95; padding-right: 2pt }}
    img {{ display: block; width: 80%; margin: 1em auto 0.4em }}
    .caption {{ font-size: 85%; text-align: center; text-indent: 0; margin: 0 0 1em }}
    .note {{ float: footnote; font-size: 80%; text-indent: 0 }}
    """


def render_weasyprint(case: Case, title: str, blocks: list[Block], folder: Path) -> bytes:
    """Render a case with WeasyPrint. The arguments are the ones of `render_typst`."""
    before = [None, *blocks]
    body = "\n".join(
        _markup(
            block,
            case.layout.drop_capitals
            and block.kind == "paragraph"
            and last is not None
            and last.kind == "heading"
            and block.runs[0].text[0].isalpha(),
        )
        for last, block in zip(before, blocks, strict=False)
    )
    page = (
        f'<!doctype html><html lang="{case.language}"><meta charset="utf-8">'
        f"<title>{html.escape(title)}</title><style>{_style(case.layout, title)}</style>"
        f"<body>{body}</body></html>"
    )
    result = weasyprint.HTML(string=page, base_url=f"{folder}/").write_pdf()
    if not isinstance(result, bytes):
        raise TypeError("WeasyPrint did not give a PDF file")
    return result


def make_case(case: Case, books: Path, output: Path) -> None:
    """Write the PDF file of a case and its answer.

    Parameters
    ----------
    case : Case
        The case to make.
    books : Path
        Folder with the EPUB files.
    output : Path
        The files go to its folder ``dev`` or ``test``.
    """
    blocks = choose_blocks(read_blocks(books / f"{case.book}.epub"), case)
    title = case.book.replace("-", " ").title()
    work = output / "work" / case.name
    work.mkdir(parents=True, exist_ok=True)
    pictures = [block.picture for block in blocks if block.picture]
    for number, name in enumerate(pictures):
        (work / name).write_bytes(draw_picture(number))
    render = render_typst if case.layout.engine == "typst" else render_weasyprint
    folder = output / case.part
    folder.mkdir(parents=True, exist_ok=True)
    (folder / f"{case.name}.pdf").write_bytes(render(case, title, blocks, work))
    answer = {
        "columns": case.layout.columns,
        "repeated": title if case.layout.header == "title" else "",
        "blocks": [
            {"kind": block.kind, "text": block.text, "note": block.note} for block in blocks
        ],
    }
    (folder / f"{case.name}.json").write_text(json.dumps(answer, ensure_ascii=False, indent=1))


def main() -> None:
    """Make every case of the set."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("books", type=Path)
    parser.add_argument("output", type=Path)
    arguments = parser.parse_args()
    for case in read_cases(CASES):
        make_case(case, arguments.books, arguments.output)
        print(case.part, case.name)


if __name__ == "__main__":
    main()

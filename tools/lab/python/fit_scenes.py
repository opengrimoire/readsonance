"""Fits the heads that turn a passage of a book into tags, and measures them on other books."""

import argparse
import json
from collections.abc import Iterable
from dataclasses import dataclass
from pathlib import Path

import numpy as np

from heads import Head, Matrix, area, fit, held_out, rank_correlation, write

VERSION = 1
SCALES = ("mood", "energy", "tension")
LISTS = ("functions", "settings", "colors")
PENALTY = 0.3
# The penalty pulls the results to the middle. Without this, every scene looks neutral.
SPREAD = 1.5
# A tag of a place or a period needs this many examples and this area on books it never saw.
LEAST_EXAMPLES = 15
LEAST_AREA = 0.7

Line = dict[str, object]


@dataclass(frozen=True)
class Examples:
    """Labeled spans with one vector each."""

    vectors: Matrix
    books: list[str]
    tags: list[dict[str, object]]

    def scale(self, name: str) -> Matrix:
        """Return the values of one scale."""
        return np.asarray([tags.get(name, np.nan) for tags in self.tags], dtype=np.float64)

    def has(self, group: str, name: str) -> Matrix:
        """Return 1 for the spans with a tag and 0 for the others."""
        found = [name in dict(tags.get(group, {})) for tags in self.tags]  # type: ignore[call-overload]
        return np.asarray(found, dtype=np.float64)


def read_lines(path: Path) -> list[Line]:
    """Read a file with one JSON object per line."""
    return [json.loads(line) for line in path.read_text().splitlines()]


def span_vector(span: Line, passages: Iterable[Line]) -> Matrix:
    """Return the mean of the passages of a span, by the characters that they share."""
    start, end = dict(span["start"]), dict(span["end"])  # type: ignore[call-overload]
    total = np.zeros(0)
    for passage in passages:
        first = max(int(str(passage["start"])), start["offset"])
        last = min(int(str(passage["end"])), end["offset"])
        if passage["section"] == start["section"] and last > first:
            vector = np.asarray(passage["vector"], dtype=np.float64) * (last - first)
            total = vector if total.size == 0 else total + vector
    return np.asarray(total / np.linalg.norm(total))


def read_examples(passages: Path, spans: Path, labels: Path, split: str) -> Examples:
    """Join the vectors of the passages with the labels of the spans of one split."""
    by_book: dict[str, list[Line]] = {}
    for passage in read_lines(passages):
        by_book.setdefault(str(passage["book"]), []).append(passage)
    tags = {str(line["id"]): line["tags"] for line in read_lines(labels)}
    chosen = [span for span in read_lines(spans) if span["split"] == split]
    return Examples(
        vectors=np.stack([span_vector(span, by_book[str(span["book"])]) for span in chosen]),
        books=[str(span["book"]) for span in chosen],
        tags=[dict(tags[str(span["id"])]) for span in chosen],  # type: ignore[call-overload]
    )


def fit_scales(train: Examples, other: Examples) -> dict[str, Head]:
    """Fit mood, energy and tension, and print how well they follow the labels."""
    groups, heads = np.asarray(train.books), {}
    for name in SCALES:
        values, truth = train.scale(name), other.scale(name)
        head = fit(train.vectors, values, PENALTY)
        inside = held_out(train.vectors, values, groups, PENALTY)
        found, known = head.apply(other.vectors), ~np.isnan(truth)
        print(
            f"{name:28} other training books {rank_correlation(inside, values):+.2f}, "
            f"development {rank_correlation(found[known], truth[known]):+.2f}, "
            f"error {np.abs(found - truth)[known].mean():.2f} "
            f"(always the mean {np.abs(values.mean() - truth)[known].mean():.2f})"
        )
        heads[name] = head.wider(SPREAD, float(values.mean()))
    return heads


def fit_list(group: str, names: list[str], train: Examples, other: Examples) -> dict[str, Head]:
    """Fit the tags of one list. A tag that does not work on other books is left out."""
    groups, heads = np.asarray(train.books), {}
    for name in names:
        values, truth = train.has(group, name), other.has(group, name)
        count = int(values.sum())
        if count < LEAST_EXAMPLES:
            print(f"{group}.{name:18} left out, {count} examples")
            continue
        inside = area(held_out(train.vectors, values, groups, PENALTY), values > 0)
        head = fit(train.vectors, values, PENALTY)
        outside = area(head.apply(other.vectors), truth > 0)
        kept = group == "functions" or inside >= LEAST_AREA
        print(
            f"{group}.{name:18} {count:3} examples, area on other training books {inside:.2f}, "
            f"development {outside:.2f} with {int(truth.sum())}{'' if kept else ', left out'}"
        )
        if kept:
            heads[f"{group}.{name}"] = head
    return heads


def main() -> None:
    """Fit on the training books, measure on the development books and write the heads."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("training_passages", type=Path, help="output of `lab embed`")
    parser.add_argument("development_passages", type=Path, help="output of `lab embed`")
    parser.add_argument("data", type=Path, help="tools/lab/data")
    parser.add_argument("vocabulary", type=Path)
    parser.add_argument("output", type=Path)
    arguments = parser.parse_args()
    data: Path = arguments.data
    train = read_examples(
        arguments.training_passages,
        data / "training-spans.jsonl",
        data / "training-labels.jsonl",
        "training",
    )
    other = read_examples(
        arguments.development_passages, data / "spans.jsonl", data / "labels.jsonl", "development"
    )
    vocabulary = json.loads(arguments.vocabulary.read_text())
    heads = fit_scales(train, other)
    for group in LISTS:
        heads |= fit_list(group, list(vocabulary[group]), train, other)
    write(arguments.output, VERSION, heads)


if __name__ == "__main__":
    main()

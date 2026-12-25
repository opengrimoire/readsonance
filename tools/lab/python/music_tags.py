"""Compares automatic tags of open tracks with the words of their artists."""

import argparse
import json
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

import numpy as np
import numpy.typing as npt
import onnxruntime
from scipy.stats import rankdata
from transformers import AutoTokenizer

Matrix = npt.NDArray[np.float64]
Flags = npt.NDArray[np.bool_]
Order = npt.NDArray[np.intp]

SCALES = ("mood", "energy", "tension")
MEASURES = ("loudness", "dynamics", "activity", "brightness", "mode")
WINDOW_COUNTS = (1, 2, 3, 5, 8)
ALL_WINDOWS = 10_000
DRAWS = 2000
SEED = 20261224


@dataclass(frozen=True)
class Track:
    """A track with the words of its artist and what the app heard."""

    label: str
    scales: dict[str, float]
    functions: frozenset[str]
    windows: Matrix
    measures: dict[str, float]


@dataclass(frozen=True)
class Scores:
    """One number per track and tag. A higher number means that the tag fits better."""

    scales: dict[str, Matrix]
    functions: Matrix


def read_tracks(manifest: Path, heard: Path, split: str) -> list[Track]:
    """Join the list of tracks with the output of ``lab listen``."""
    sounds = {line["id"]: line for line in map(json.loads, heard.read_text().splitlines())}
    tracks = []
    for line in map(json.loads, manifest.read_text().splitlines()):
        if line["split"] != split or line["id"] not in sounds:
            continue
        sound, reference = sounds[line["id"]], line["reference"]
        tracks.append(
            Track(
                label=f"{line['title']}. {line['genre']}",
                scales={scale: reference[scale] for scale in SCALES if scale in reference},
                functions=frozenset(reference.get("functions", {})),
                windows=np.asarray(sound["windows"], dtype=np.float64),
                measures={name: float(sound["signal"][name]) for name in MEASURES},
            )
        )
    return tracks


def standard(table: Matrix) -> Matrix:
    """Give every column the mean 0 and the deviation 1."""
    return np.asarray((table - table.mean(axis=0)) / (table.std(axis=0) + 1e-9))


def spread(count: int, wanted: int) -> list[int]:
    """Return the indexes of the windows in the middle of equal parts of a track."""
    wanted = min(wanted, count)
    return [int((part + 0.5) * count / wanted) for part in range(wanted)]


def rank_correlation(one: Matrix, two: Matrix) -> float:
    """Return the Spearman correlation of two columns."""
    return float(np.corrcoef(rankdata(one), rankdata(two))[0, 1])


def area(scores: Matrix, positive: Flags) -> float:
    """Return how often a track with the tag scores above a track without it."""
    ranks = rankdata(scores)
    count, others = int(positive.sum()), int((~positive).sum())
    return float((ranks[positive].sum() - count * (count + 1) / 2) / (count * others))


def chance(measure: Callable[[Order], float], size: int) -> float:
    """Return how often a random order of the tracks does as well as the real one."""
    random = np.random.default_rng(SEED)
    real = measure(np.arange(size))
    better = sum(measure(random.permutation(size)) >= real for _ in range(DRAWS))
    return (better + 1) / (DRAWS + 1)


def text_vectors(model: Path, texts: list[str]) -> Matrix:
    """Turn texts into vectors with the small text model of the app."""
    tokenizer = AutoTokenizer.from_pretrained(model, local_files_only=True)
    session = onnxruntime.InferenceSession(model / "onnx" / "model_quantized.onnx")
    accepted = {entry.name for entry in session.get_inputs()}
    rows = []
    for text in texts:
        inputs = tokenizer([f"query: {text}"], return_tensors="np", truncation=True)
        inputs = {name: np.asarray(value, dtype=np.int64) for name, value in inputs.items()}
        inputs.setdefault("token_type_ids", np.zeros_like(inputs["input_ids"]))
        output = session.run(None, {k: v for k, v in inputs.items() if k in accepted})[0][0]
        mean = output.mean(axis=0)
        rows.append(mean / np.linalg.norm(mean))
    return np.asarray(rows, dtype=np.float64)


def tag_scores(vectors: Matrix, tags: Matrix, names: list[str]) -> Scores:
    """Compare every track with the description of every tag."""
    table = vectors @ tags.T
    columns = [index for index, name in enumerate(names) if name.startswith("functions.")]
    return Scores(
        scales={
            scale: np.asarray(
                table[:, names.index(f"scales.{scale}.high")]
                - table[:, names.index(f"scales.{scale}.low")]
            )
            for scale in SCALES
        },
        functions=standard(table[:, columns]),
    )


def report_scale(scale: str, scores: Matrix, tracks: list[Track]) -> str:
    """Describe how well one scale follows the words of the artists."""
    known = [index for index, track in enumerate(tracks) if scale in track.scales]
    truth = np.asarray([tracks[index].scales[scale] for index in known])
    found = scores[known]
    luck = chance(lambda order: rank_correlation(found[order], truth), len(known))
    return f"{scale} {rank_correlation(found, truth):+.2f} (p {luck:.3f})"


def report(title: str, scores: Scores, tracks: list[Track], names: list[str]) -> None:
    """Print each dimension, with the probability that it is only chance."""
    parts = [report_scale(scale, scores.scales[scale], tracks) for scale in SCALES]
    truth = np.asarray(
        [[name in track.functions for name in names] for track in tracks], dtype=np.bool_
    )
    used = [index for index in range(len(names)) if 2 <= truth[:, index].sum() < len(tracks) - 1]

    def mean_area(order: Order) -> float:
        table = scores.functions[order]
        return float(np.mean([area(table[:, index], truth[:, index]) for index in used]))

    parts.append(
        f"functions area {mean_area(np.arange(len(tracks))):.2f}"
        f" (p {chance(mean_area, len(tracks)):.3f})"
    )
    first = np.argsort(-scores.functions, axis=1)
    for top in (1, 3):
        hits = [bool(truth[row, first[row, :top]].any()) for row in range(len(tracks))]
        parts.append(f"top {top} {np.mean(hits):.0%}")
    print(f"{title:22} " + ", ".join(parts))


def report_functions(scores: Scores, tracks: list[Track], names: list[str]) -> None:
    """Print each function on its own."""
    for index, name in enumerate(names):
        positive = np.asarray([name in track.functions for track in tracks], dtype=np.bool_)
        if 0 < positive.sum() < len(tracks):
            value = area(scores.functions[:, index], positive)
            print(f"    {name:12} {positive.sum():3} tracks, area {value:.2f}")


def main() -> None:
    """Print one line for each signal and number of windows."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tracks", type=Path)
    parser.add_argument("heard", type=Path, help="output of `lab listen` for whole tracks")
    parser.add_argument("tags", type=Path, help="binary file of tag vectors, next to its names")
    parser.add_argument("text_model", type=Path)
    parser.add_argument("vocabulary", type=Path)
    arguments = parser.parse_args()
    tracks = read_tracks(arguments.tracks, arguments.heard, "development")
    index = json.loads(arguments.tags.with_suffix(".json").read_text())["names"]
    tags = np.fromfile(arguments.tags, dtype="<f4").reshape(len(index), -1).astype(np.float64)
    names = [name.removeprefix("functions.") for name in index if name.startswith("functions.")]
    print(f"{len(tracks)} tracks")

    sound = {}
    for count in (*WINDOW_COUNTS, ALL_WINDOWS):
        means = [track.windows[spread(len(track.windows), count)].mean(axis=0) for track in tracks]
        vectors = np.asarray([mean / np.linalg.norm(mean) for mean in means])
        sound[count] = tag_scores(vectors, tags, index)
        title = "sound, all windows" if count == ALL_WINDOWS else f"sound, {count} windows"
        report(title, sound[count], tracks, names)
    report_functions(sound[ALL_WINDOWS], tracks, names)

    for scale in SCALES:
        for measure in MEASURES:
            values = np.asarray([track.measures[measure] for track in tracks])
            print(f"  {measure}: {report_scale(scale, values, tracks)}")

    vocabulary = json.loads(arguments.vocabulary.read_text())
    ends = [(scale, end) for scale in SCALES for end in ("low", "high")]
    described = [f"scales.{scale}.{end}" for scale, end in ends]
    texts = [vocabulary["scales"][scale][end]["en"] for scale, end in ends]
    described += [f"functions.{name}" for name in names]
    texts += [vocabulary["functions"][name]["en"] for name in names]
    labels = text_vectors(arguments.text_model, [track.label for track in tracks])
    text = tag_scores(labels, text_vectors(arguments.text_model, texts), described)
    report("text only", text, tracks, names)
    report_functions(text, tracks, names)
    for weight in (0.25, 0.5, 1.0):
        both = Scores(
            scales={
                scale: standard(sound[3].scales[scale]) + weight * standard(text.scales[scale])
                for scale in SCALES
            },
            functions=sound[3].functions + weight * text.functions,
        )
        report(f"3 windows, {weight} text", both, tracks, names)


if __name__ == "__main__":
    main()

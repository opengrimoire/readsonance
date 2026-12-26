"""Fits the heads that turn a track into tags, and measures them on tracks that they never saw."""

import argparse
import json
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

import numpy as np

from heads import Groups, Head, Matrix, area, fit, held_out, rank_correlation, write
from music_tags import SCALES, chance, spread

VERSION = 1
PENALTY = 1.0
FOLDS = 10
WINDOWS = 3
# Measures without a model, after the numbers of the audio model. The factor makes them as large as
# a few of those numbers, so the penalty does not hide them and they do not win alone.
MEASURES = ("brightness", "mode")
MEASURE_SIZE = 0.1
# A tag needs this many examples, and must do better than chance on tracks that it never saw.
LEAST_EXAMPLES = 15
LEAST_AREA = 0.65
MOST_LUCK = 0.01
# Middle of the gap between 39 instrumental tracks and 23 songs and readings of the lab.
VOICE_LIMIT = 0.0175


@dataclass(frozen=True)
class Tracks:
    """Tracks with what the app heard and the words of their artists."""

    inputs: Matrix
    references: list[dict[str, object]]
    instruments: list[frozenset[str]]

    def scale(self, name: str) -> Matrix:
        """Return the values of one scale."""
        return np.asarray([tags[name] for tags in self.references], dtype=np.float64)

    def has(self, group: str, name: str) -> Matrix:
        """Return 1 for the tracks with a tag and 0 for the others."""
        if group == "instruments":
            found = [name in instruments for instruments in self.instruments]
        else:
            found = [name in dict(tags.get(group, {})) for tags in self.references]  # type: ignore[call-overload]
        return np.asarray(found, dtype=np.float64)


def read_tracks(manifest: Path, heard: Path, split: str) -> Tracks:
    """Join the tracks of one split with the output of ``lab listen``."""
    sounds = {line["id"]: line for line in map(json.loads, heard.read_text().splitlines())}
    lines = [json.loads(line) for line in manifest.read_text().splitlines()]
    chosen = [line for line in lines if line["split"] == split]
    rows = []
    for line in chosen:
        sound = sounds[line["id"]]
        windows = np.asarray(sound["windows"], dtype=np.float64)
        mean = windows[spread(len(windows), WINDOWS)].mean(axis=0)
        measures = [float(sound["signal"][name]) for name in MEASURES]
        rows.append(np.concatenate([mean / np.linalg.norm(mean), measures]))
    return Tracks(
        inputs=np.stack(rows),
        references=[line["reference"] for line in chosen],
        instruments=[frozenset(line.get("instruments", [])) for line in chosen],
    )


def folds_of(tracks: Tracks) -> Groups:
    """Return the name of the fold of each track."""
    return np.asarray([str(index % FOLDS) for index in range(len(tracks.inputs))])


def scaling(inputs: Matrix) -> Matrix:
    """Return a factor per column that gives the measures their size."""
    factors = np.ones(inputs.shape[1])
    factors[-len(MEASURES) :] = MEASURE_SIZE / inputs[:, -len(MEASURES) :].std(axis=0)
    return factors


def lucky(measure: Callable[[Matrix, Matrix], float], found: Matrix, truth: Matrix) -> float:
    """Return how often a random order does as well as the real one."""
    return chance(lambda order: measure(found[order], truth), len(truth))


def tag_area(scores: Matrix, truth: Matrix) -> float:
    """Return the area for tags written as 0 and 1."""
    return area(scores, truth > 0)


def fit_scales(train: Tracks, other: Tracks, factors: Matrix) -> dict[str, Head]:
    """Fit mood, energy and tension, and print how well they follow the artists."""
    folds, heads = folds_of(train), {}
    for name in SCALES:
        values, truth = train.scale(name), other.scale(name)
        inside = held_out(train.inputs * factors, values, folds, PENALTY)
        head = fit(train.inputs * factors, values, PENALTY)
        found = head.apply(other.inputs * factors)
        print(
            f"{name:28} other training tracks {rank_correlation(inside, values):+.2f}, "
            f"development {rank_correlation(found, truth):+.2f} "
            f"(p {lucky(rank_correlation, found, truth):.3f}), "
            f"error {np.abs(found - truth).mean():.2f} "
            f"(always the mean {np.abs(values.mean() - truth).mean():.2f})"
        )
        heads[name] = Head(head.weights * factors, head.bias)
    return heads


def fit_list(
    group: str, names: list[str], train: Tracks, other: Tracks, factors: Matrix
) -> dict[str, Head]:
    """Fit the tags of one list. A tag that is not better than chance is left out."""
    folds, heads = folds_of(train), {}
    for name in names:
        values, truth = train.has(group, name), other.has(group, name)
        count = int(values.sum())
        if count < LEAST_EXAMPLES:
            print(f"{group}.{name:18} left out, {count} examples")
            continue
        inside = held_out(train.inputs * factors, values, folds, PENALTY)
        head = fit(train.inputs * factors, values, PENALTY)
        outside = tag_area(head.apply(other.inputs * factors), truth)
        luck = lucky(tag_area, inside, values)
        kept = tag_area(inside, values) >= LEAST_AREA and luck <= MOST_LUCK
        print(
            f"{group}.{name:18} {count:3} examples, "
            f"area on other training tracks {tag_area(inside, values):.2f} (p {luck:.3f}), "
            f"development {outside:.2f} with {int(truth.sum())}{'' if kept else ', left out'}"
        )
        if kept:
            heads[f"{group}.{name}"] = Head(head.weights * factors, head.bias)
    return heads


def voice_heads(tags: Path) -> dict[str, Head]:
    """Return the detector of voices, which compares the sound with written descriptions.

    Above 0, ``vocals.voice`` means that somebody sings words or speaks, and ``vocals.speech``
    means that it is speech and not a song.
    """
    names = json.loads(tags.with_suffix(".json").read_text())["names"]
    table = np.fromfile(tags, dtype="<f4").reshape(len(names), -1).astype(np.float64)

    def described(kind: str) -> Matrix:
        vector = table[names.index(f"vocals.{kind}")]
        return np.concatenate([vector, np.zeros(len(MEASURES))])

    return {
        "vocals.voice": Head(described("lyrics") - described("none"), VOICE_LIMIT),
        "vocals.speech": Head(described("speech") - described("lyrics"), 0.0),
    }


def main() -> None:
    """Fit on the training tracks, measure on the development tracks and write the heads."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("training_heard", type=Path, help="output of `lab listen`")
    parser.add_argument("development_heard", type=Path, help="output of `lab listen`")
    parser.add_argument("data", type=Path, help="tools/lab/data")
    parser.add_argument("vocabulary", type=Path)
    parser.add_argument("output", type=Path)
    arguments = parser.parse_args()
    data: Path = arguments.data
    train = read_tracks(data / "training-tracks.jsonl", arguments.training_heard, "training")
    other = read_tracks(data / "tracks.jsonl", arguments.development_heard, "development")
    vocabulary = json.loads(arguments.vocabulary.read_text())
    factors = scaling(train.inputs)
    heads = fit_scales(train, other, factors)
    for group in ("functions", "instruments"):
        heads |= fit_list(group, list(vocabulary[group]), train, other, factors)
    write(arguments.output, VERSION, heads | voice_heads(data / "clap-tags-v1.bin"))


if __name__ == "__main__":
    main()

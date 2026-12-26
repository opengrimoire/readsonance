"""Fits one linear head per tag on top of the vectors of a model, and writes them for the app."""

import json
from dataclasses import dataclass
from pathlib import Path

import numpy as np
import numpy.typing as npt
from scipy.stats import rankdata

Matrix = npt.NDArray[np.float64]
Flags = npt.NDArray[np.bool_]
Groups = npt.NDArray[np.str_]


@dataclass(frozen=True)
class Head:
    """A linear function of a vector: the weights and a constant."""

    weights: Matrix
    bias: float

    def apply(self, vectors: Matrix) -> Matrix:
        """Return one number per row."""
        return np.asarray(vectors @ self.weights + self.bias)

    def wider(self, spread: float, center: float) -> "Head":
        """Return a head whose results are farther from a center.

        Parameters
        ----------
        spread : float
            How many times farther. 1 changes nothing.
        center : float
            The result that stays the same.

        Returns
        -------
        Head
            The new head.
        """
        return Head(self.weights * spread, center + (self.bias - center) * spread)


def fit(vectors: Matrix, values: Matrix, penalty: float) -> Head:
    """Fit a ridge regression with a constant that has no penalty.

    Parameters
    ----------
    vectors : Matrix
        One row per example.
    values : Matrix
        The value to learn for each row.
    penalty : float
        Strength of the ridge penalty.

    Returns
    -------
    Head
        The fitted function.
    """
    center = vectors.mean(axis=0)
    table = vectors - center
    normal = table.T @ table + penalty * np.eye(vectors.shape[1])
    weights = np.linalg.solve(normal, table.T @ (values - values.mean()))
    return Head(weights, float(values.mean() - center @ weights))


def held_out(vectors: Matrix, values: Matrix, groups: Groups, penalty: float) -> Matrix:
    """Predict every group with a head that never saw it."""
    predicted = np.zeros(len(values))
    for group in np.unique(groups):
        out = groups == group
        predicted[out] = fit(vectors[~out], values[~out], penalty).apply(vectors[out])
    return predicted


def rank_correlation(one: Matrix, two: Matrix) -> float:
    """Return the Spearman correlation of two columns."""
    return float(np.corrcoef(rankdata(one), rankdata(two))[0, 1])


def area(scores: Matrix, positive: Flags) -> float:
    """Return how often an example with the tag scores above one without it."""
    ranks = rankdata(scores)
    count, others = int(positive.sum()), int((~positive).sum())
    if count == 0 or others == 0:
        return float("nan")
    return float((ranks[positive].sum() - count * (count + 1) / 2) / (count * others))


def write(output: Path, version: int, heads: dict[str, Head]) -> None:
    """Write the weights as a binary file, and the names and constants next to it.

    Parameters
    ----------
    output : Path
        The binary file: one row of little-endian 32-bit numbers per head.
    version : int
        Version of the method. The app stores it with each result.
    heads : dict
        The heads by name, such as ``functions.combat``.
    """
    rows = np.stack([head.weights for head in heads.values()])
    output.write_bytes(rows.astype("<f4").tobytes())
    index = {
        "version": version,
        "heads": [{"name": name, "bias": round(head.bias, 6)} for name, head in heads.items()],
    }
    output.with_suffix(".json").write_text(json.dumps(index, indent=2) + "\n")
    print(f"{len(heads)} heads, {output.stat().st_size} bytes")

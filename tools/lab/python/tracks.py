"""Hears whole tracks without code of the app, and compares the result with the app.

The decoder, the resampler, the measures and the heads are other implementations. The model is the
small one that the app uses.
"""

import argparse
import json
from pathlib import Path
from typing import Any

import numpy as np
import numpy.typing as npt
import onnxruntime
import soundfile
from scipy.signal import resample_poly
from transformers.models.clap.feature_extraction_clap import ClapFeatureExtractor

from reference import encode

Sound = npt.NDArray[np.float32]
Numbers = npt.NDArray[np.float64]

RATE = 48_000
WINDOW_SECONDS = 10.0
# Samples in a frame at the usual rate. Other rates have frames of the same length in time.
FRAME, USUAL_RATE = 4096, 44_100
SILENCE = -80.0
KEYS = {
    "major": [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88],
    "minor": [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17],
}
SCALES = ("mood", "energy", "tension")

# The limits, written before the first run.
MOST_SECONDS, MOST_DECIBELS, LEAST_COSINE = 0.1, 0.5, 0.99
USUAL_SCALE, MOST_SCALE, USUAL_SHARE = 0.05, 0.1, 0.95


def measure(sound: Sound, rate: int) -> dict[str, float]:
    """Return the measures of a mono track that do not need a model.

    Parameters
    ----------
    sound : Sound
        The whole track.
    rate : int
        Samples in one second.

    Returns
    -------
    dict
        Loudness, dynamics, brightness and mode, as the app defines them.
    """
    size = 2 * round(FRAME // 2 * rate / USUAL_RATE)
    bins = min(size, FRAME) // 2
    frames = np.lib.stride_tricks.sliding_window_view(sound, size)[:: size // 2]
    levels, centers = [], []
    notes = np.zeros(12)
    hertz = np.fft.rfftfreq(size, 1 / rate)[1:bins]
    clear = (hertz >= 110) & (hertz < 2000)
    pitch = np.mod(np.rint(12 * np.log2(hertz[clear] / 440)), 12).astype(int)
    shape = np.hanning(size + 1)[:-1]
    # In parts, because a long track would need a lot of memory.
    for start in range(0, len(frames), 512):
        part = frames[start : start + 512].astype(np.float64)
        power = np.maximum(np.mean(part**2, axis=1), 1e-12)
        levels.append(np.maximum(10 * np.log10(power), SILENCE))
        spectrum = np.abs(np.fft.rfft(part * shape, axis=1))[:, 1:bins]
        total = spectrum.sum(axis=1)
        center = np.divide(spectrum @ hertz, total, out=np.zeros_like(total), where=total > 0)
        centers.append(np.log2(np.maximum(center / 100, 1)))
        notes += np.bincount(pitch, spectrum[:, clear].sum(axis=0), minlength=12)
    level, center = np.concatenate(levels), np.concatenate(centers)
    heard = level > SILENCE

    def part_of(values: Numbers, share: float) -> float:
        return float(np.quantile(values[heard], share, method="nearest"))

    def fit(profile: list[float]) -> float:
        return max(float(np.corrcoef(notes, np.roll(profile, key))[0, 1]) for key in range(12))

    return {
        "loudness": part_of(level, 0.5),
        "dynamics": part_of(level, 0.95) - part_of(level, 0.1),
        "brightness": part_of(center, 0.5),
        "mode": fit(KEYS["major"]) - fit(KEYS["minor"]),
    }


def windows(sound: Sound, rate: int, count: int) -> list[Sound]:
    """Return parts of 10 seconds from the middle of equal parts of the track."""
    seconds = len(sound) / rate
    count = min(count, max(1, int(seconds // WINDOW_SECONDS)))
    found = []
    for index in range(count):
        middle = seconds * (index + 0.5) / count
        start = min(max(middle - WINDOW_SECONDS / 2, 0), max(seconds - WINDOW_SECONDS, 0))
        first = int(start * rate)
        part = sound[first : first + int(np.ceil(WINDOW_SECONDS * rate))]
        # The usual filter of SciPy leaves echoes near -60 dB, and the model hears them.
        sharp = resample_poly(part.astype(np.float64), RATE, rate, window=("kaiser", 14.0))
        found.append(sharp.astype(np.float32))
    return found


def apply_heads(path: Path, vector: Numbers) -> dict[str, float]:
    """Return the result of each head in a file of weights of the app."""
    entries = json.loads(path.with_suffix(".json").read_text())["heads"]
    rows = np.fromfile(path, dtype="<f4").reshape(len(entries), -1).astype(np.float64)
    results = rows @ vector + [entry["bias"] for entry in entries]
    return {entry["name"]: float(value) for entry, value in zip(entries, results, strict=True)}


def compare(app: dict[str, Any], tags: dict[str, Any], own: dict[str, Any]) -> dict[str, float]:
    """Return the differences between the app and this script for one track."""
    cosines = [
        float(np.dot(one, two) / np.linalg.norm(one) / np.linalg.norm(two))
        for one, two in zip(app["windows"], own["windows"], strict=True)
    ]
    voice = tags["vocals"] != "none"
    return {
        "seconds": abs(app["seconds"] - own["seconds"]),
        "loudness": abs(app["signal"]["loudness"] - own["loudness"]),
        "dynamics": abs(app["signal"]["dynamics"] - own["dynamics"]),
        "cosine": min(cosines),
        **{
            name: abs(tags["tags"][name] - np.clip(own["heads"][name], low, 1))
            for name, low in zip(SCALES, (-1, 0, 0), strict=True)
        },
        "voice": float(voice != (own["heads"]["vocals.voice"] > 0)),
    }


def main() -> None:
    """Print the largest differences, and fail when one is over its limit."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("model", type=Path, help="folder of the audio model")
    parser.add_argument("heads", type=Path, help="weights of the heads of the app")
    parser.add_argument("files", type=Path, help="lines with id and path of audio files")
    parser.add_argument("heard", type=Path, help="output of `lab listen` for the same files")
    parser.add_argument("tags", type=Path, help="output of `lab describe` for the same files")
    arguments = parser.parse_args()

    def lines(path: Path) -> dict[str, dict[str, Any]]:
        return {line["id"]: line for line in map(json.loads, path.read_text().splitlines())}

    extractor = ClapFeatureExtractor.from_pretrained(arguments.model, local_files_only=True)
    options = onnxruntime.SessionOptions()
    options.intra_op_num_threads = 2
    session = onnxruntime.InferenceSession(
        arguments.model / "onnx" / "audio_model_quantized.onnx", options
    )
    heard, tags = lines(arguments.heard), lines(arguments.tags)
    results = {}
    for name, line in lines(arguments.files).items():
        channels, rate = soundfile.read(line["path"], dtype="float32", always_2d=True)
        sound = channels.mean(axis=1)
        del channels
        own: dict[str, Any] = {"seconds": len(sound) / rate, **measure(sound, rate)}
        own["windows"] = [
            encode(
                session, extractor(part, sampling_rate=RATE, return_tensors="np")["input_features"]
            )
            for part in windows(sound, rate, len(heard[name]["windows"]))
        ]
        total = np.sum(own["windows"], axis=0, dtype=np.float64)
        vector = np.append(total / np.linalg.norm(total), [own["brightness"], own["mode"]])
        own["heads"] = apply_heads(arguments.heads, vector)
        results[name] = compare(heard[name], tags[name], own)
    table = {
        key: np.array([row[key] for row in results.values()])
        for key in next(iter(results.values()))
    }
    scales = np.stack([table[name] for name in SCALES])
    checks = {
        "seconds": table["seconds"].max() <= MOST_SECONDS,
        "loudness": table["loudness"].max() <= MOST_DECIBELS,
        "dynamics": table["dynamics"].max() <= MOST_DECIBELS,
        "cosine": table["cosine"].min() >= LEAST_COSINE,
        "usual scales": bool(((scales <= USUAL_SCALE).mean(axis=1) >= USUAL_SHARE).all()),
        "all scales": scales.max() <= MOST_SCALE,
        "voice": table["voice"].sum() == 0,
    }
    for name, column in table.items():
        worst = min if name == "cosine" else max
        print(f"{name}: mean {column.mean():.4f}, worst {worst(column):.4f}")
    for name, passed in checks.items():
        print(f"{'passed' if passed else 'FAILED'}: {name}")
    if not all(checks.values()):
        for name, row in results.items():
            print(name, {key: round(value, 4) for key, value in row.items()})
        raise SystemExit(1)


if __name__ == "__main__":
    main()

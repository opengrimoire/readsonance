"""Compares the audio path of the app with the original feature extractor and weights."""

import argparse
import json
from pathlib import Path

import numpy as np
import numpy.typing as npt
import onnxruntime
import soundfile

# The public name asks for PyTorch, but this path of the code does not use it.
from transformers.models.clap.feature_extraction_clap import ClapFeatureExtractor

Vector = npt.NDArray[np.float32]


def encode(session: onnxruntime.InferenceSession, features: Vector) -> Vector:
    """Return the vector of one window, with length 1.

    Parameters
    ----------
    session : onnxruntime.InferenceSession
        Audio part of the model.
    features : Vector
        Output of the feature extractor, with shape (1, 1, 1001, 64).

    Returns
    -------
    Vector
        The normalized vector.
    """
    output = np.asarray(session.run(["audio_embeds"], {"input_features": features})[0][0])
    return np.asarray(output / np.linalg.norm(output), dtype=np.float32)


def main() -> None:
    """Print how close the vectors of the app are to the reference for each file."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("model", type=Path, help="folder of the audio model")
    parser.add_argument("files", type=Path, help="lines with id and path of 10-second WAV files")
    parser.add_argument("heard", type=Path, help="output of `lab listen` for the same files")
    arguments = parser.parse_args()
    extractor = ClapFeatureExtractor.from_pretrained(arguments.model, local_files_only=True)
    options = onnxruntime.SessionOptions()
    options.intra_op_num_threads = 2
    sessions = {
        name: onnxruntime.InferenceSession(arguments.model / "onnx" / name, options)
        for name in ("audio_model.onnx", "audio_model_quantized.onnx")
    }
    heard = {
        line["id"]: np.asarray(line["windows"][0], dtype=np.float32)
        for line in map(json.loads, arguments.heard.read_text().splitlines())
    }
    results = []
    for line in map(json.loads, arguments.files.read_text().splitlines()):
        sound, rate = soundfile.read(line["path"], dtype="float32")
        features = extractor(sound, sampling_rate=rate, return_tensors="np")["input_features"]
        original, small = (encode(session, features) for session in sessions.values())
        app = heard[line["id"]]
        results.append((float(app @ small), float(app @ original), float(small @ original)))
    table = np.asarray(results)
    for name, column in zip(
        ("app and small model", "app and original", "small model and original"),
        table.T,
        strict=True,
    ):
        print(f"{name}: mean {column.mean():.4f}, lowest {column.min():.4f}")


if __name__ == "__main__":
    main()

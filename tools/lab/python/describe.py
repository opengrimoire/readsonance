"""Turns the descriptions of the tags into vectors, so the app does not need the text model."""

import argparse
import json
from pathlib import Path

import numpy as np
import numpy.typing as npt
import onnxruntime
from transformers import AutoTokenizer

Vector = npt.NDArray[np.float32]


def normalized(vector: Vector) -> Vector:
    """Return a vector with length 1.

    Parameters
    ----------
    vector : Vector
        Any vector that is not zero.

    Returns
    -------
    Vector
        The same direction with length 1.
    """
    return np.asarray(vector / np.linalg.norm(vector), dtype=np.float32)


def flatten(prompts: dict[str, dict[str, object]]) -> dict[str, list[str]]:
    """Join every group into one list with names such as ``functions.combat``.

    Parameters
    ----------
    prompts : dict
        Groups of the prompt file.

    Returns
    -------
    dict
        Phrases by name, in the order of the file.
    """
    flat: dict[str, list[str]] = {}
    for group, tags in prompts.items():
        for tag, phrases in tags.items():
            if isinstance(phrases, dict):
                for end, words in phrases.items():
                    flat[f"{group}.{tag}.{end}"] = words
            elif isinstance(phrases, list):
                flat[f"{group}.{tag}"] = phrases
    return flat


def main() -> None:
    """Write the names of the tags and one vector for each."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("model", type=Path, help="folder of the audio model, with its text part")
    parser.add_argument("prompts", type=Path)
    parser.add_argument("output", type=Path, help="binary file; the names go next to it")
    arguments = parser.parse_args()
    source = json.loads(arguments.prompts.read_text())
    templates = source.pop("templates")
    version = source.pop("version")
    tokenizer = AutoTokenizer.from_pretrained(arguments.model, local_files_only=True)
    session = onnxruntime.InferenceSession(arguments.model / "onnx" / "text_model.onnx")
    accepted = {entry.name for entry in session.get_inputs()}
    names, vectors = [], []
    for name, phrases in flatten(source).items():
        texts = [template.format(phrase) for phrase in phrases for template in templates]
        inputs = tokenizer(texts, padding=True, return_tensors="np")
        output = session.run(["text_embeds"], {k: v for k, v in inputs.items() if k in accepted})
        names.append(name)
        vectors.append(normalized(np.mean([normalized(row) for row in output[0]], axis=0)))
    arguments.output.write_bytes(np.stack(vectors).astype("<f4").tobytes())
    index = {"version": version, "names": names}
    arguments.output.with_suffix(".json").write_text(json.dumps(index, indent=2) + "\n")
    print(f"{len(names)} tags, {arguments.output.stat().st_size} bytes")


if __name__ == "__main__":
    main()

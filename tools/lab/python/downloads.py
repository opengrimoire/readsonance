"""Checks files that the lab downloads, before anything reads them."""

import hashlib
from pathlib import Path

CHUNK_BYTES = 1 << 20


class HashMismatchError(ValueError):
    """A file does not have the content that the manifest promises."""


def sha256_of(path: Path) -> str:
    """Return the SHA-256 of a file as lowercase hexadecimal.

    Parameters
    ----------
    path : Path
        File to read.

    Returns
    -------
    str
        The digest, with 64 characters.
    """
    digest = hashlib.sha256()
    with path.open("rb") as file:
        while chunk := file.read(CHUNK_BYTES):
            digest.update(chunk)
    return digest.hexdigest()


def verify(path: Path, expected: str) -> Path:
    """Return the path only if the file has the expected hash.

    Parameters
    ----------
    path : Path
        File to check.
    expected : str
        SHA-256 from a manifest in the repository.

    Returns
    -------
    Path
        The same path.

    Raises
    ------
    HashMismatchError
        If the content is different.
    """
    actual = sha256_of(path)
    if actual != expected.lower():
        raise HashMismatchError(f"{path.name} has the hash {actual}, not {expected}.")
    return path

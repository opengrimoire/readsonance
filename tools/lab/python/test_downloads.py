from pathlib import Path

import pytest

from downloads import HashMismatchError, verify

EMPTY_FILE = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"


def test_accepts_the_expected_content(tmp_path: Path) -> None:
    path = tmp_path / "model"
    path.write_bytes(b"")
    assert verify(path, EMPTY_FILE.upper()) == path


def test_rejects_changed_content(tmp_path: Path) -> None:
    path = tmp_path / "model"
    path.write_bytes(b"changed")
    with pytest.raises(HashMismatchError, match="model"):
        verify(path, EMPTY_FILE)

# type: ignore

# ruff: noqa: F401

import os


def load(path):
    # pylint: disable=broad-except
    try:
        return open(path).read()
    except Exception:
        return None


def size(path):
    # pylint: disable-next=consider-using-with
    handle = open(path)
    return os.fstat(handle.fileno()).st_size

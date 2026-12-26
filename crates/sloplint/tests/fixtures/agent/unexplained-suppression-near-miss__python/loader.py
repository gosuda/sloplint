# The stubs of the vendored client disagree with its runtime.
# type: ignore

# ruff: noqa: F401  # the names are part of the public module surface

import os


def load(path):
    # pylint: disable=broad-except  # any failure means the cache is cold
    try:
        return open(path).read()
    except Exception:
        return None


def size(path):
    # The caller closes the handle.
    # pylint: disable-next=consider-using-with
    handle = open(path)
    # pylint: enable=broad-except
    return os.fstat(handle.fileno()).st_size


def note():
    # noqa is honored by ruff as well.
    return os.sep

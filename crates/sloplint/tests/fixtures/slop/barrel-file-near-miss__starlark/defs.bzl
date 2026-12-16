"""Public entry point for the build macros."""

load("//lib:rules.bzl", _build = "build")

def build_all(names):
    for name in names:
        _build(name = name)

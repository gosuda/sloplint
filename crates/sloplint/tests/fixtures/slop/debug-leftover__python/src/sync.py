import pdb
import sys

def total(items):
    breakpoint()
    pdb.set_trace()
    print("DEBUG:", items)
    print(f"[DEBUG] {len(items)} items")
    print("DEBUG: default output", file=None)
    print(
        # temporary
        "DEBUG:",
        items,
    )
    return len(items)


class Layout:
    def breakpoint(self, width):
        return width > 600


def inspect_before_nested():
    breakpoint()


def outer():
    def breakpoint(value):
        return value
    breakpoint("kept")


class Nested:
    def run(self, value):
        def breakpoint(inner):
            return inner
        return breakpoint(value)


def standard_streams():
    print("DEBUG: stdout", file=sys.stdout)
    print("DEBUG: stderr", file=sys.stderr)

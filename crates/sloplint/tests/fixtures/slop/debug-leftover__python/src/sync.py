import pdb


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

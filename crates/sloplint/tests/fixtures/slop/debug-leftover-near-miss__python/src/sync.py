import os


def total(items):
    print("total", len(items))
    print("Debug mode is on")
    return len(items)


def debug(message):
    print(f"[DEBUG] {message}")


def level():
    return os.environ.get("LEVEL", "DEBUG")


class Layout:
    def breakpoint(self, width):
        return width > 600

    def wide(self, width):
        return self.breakpoint(width)


def collapsed_width():
    return get_layout().breakpoint(700)

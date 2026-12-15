def build(paths):
    # 1. Collect sources
    sources = [p for p in paths if p.endswith(".py")]
    # 2) Sort them
    sources.sort()
    return sources

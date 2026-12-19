counts = {}

def record():
    counts["seen"] = 1
    return 1

def submit(limit = record()):
    return limit

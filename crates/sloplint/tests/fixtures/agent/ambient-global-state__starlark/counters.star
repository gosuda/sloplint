counters = {}

def bump(name):
    counters[name] = counters.get(name, 0) + 1

bump("a")
